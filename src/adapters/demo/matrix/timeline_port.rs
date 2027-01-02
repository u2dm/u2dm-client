mod deletions;
mod edits;
mod poll_ops;
mod refusals;
mod sends;
mod window;

use std::pin::pin;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use self::deletions::spawn_deletion_refusal;
use self::edits::{RevisedText, spawn_edit_refusal};
use self::sends::{OwnText, Settle};
pub(super) use self::sends::{send_patch, send_update};
pub(super) use self::window::opening_patch;
use self::window::{OpenedWindow, Paging};
use super::timeline_tasks::{spawn_poll_activity, spawn_scenario_tasks, spawn_upload_progress};
use super::{ActiveRoom, DemoAuthed, unavailable, unavailable_if};
use crate::adapters::demo::pace::sleep;
use crate::adapters::demo::{
    attachments, data, media, message_menu, powers, reactions, receipts, settings, source, threads,
    timeline,
};
use crate::adapters::draft_size::{self, EditedProfile, MediaDraft};
use crate::domain::emote::Emote;
use crate::domain::media::{ContentKey, OutgoingAttachment, ThumbnailOutcome};
use crate::domain::message::{MessageEdit, SendState, TimelineMessage};
use crate::domain::poll::PollDraft;
use crate::domain::profile_book::SavedProfile;
use crate::domain::room::RoomId;
use crate::domain::settings::RowFilter;
use crate::domain::thread::Conversation;
use crate::domain::timeline::{
    AudioLookup, AudioTrack, EnrichmentDelta, EventSource, Freshness, MediaLookup, MediaPlace,
    MessageReaders, PaginationDirection, PaginationOutcome, TimelineCommand, TimelineFocus,
    TimelinePatch, TimelineUpdate, locate_audio, locate_media,
};
use crate::error::{AppError, Result};
use crate::ports::matrix::{AttachmentHandoff, TimelinePort};
use crate::ports::media::MediaCache;

impl DemoAuthed {
    fn with_active<T>(
        &self,
        room_id: &RoomId,
        work: impl FnOnce(&mut ActiveRoom) -> Option<T>,
    ) -> Option<T> {
        let mut guard = self.active.lock().ok()?;
        guard
            .as_mut()
            .filter(|active| active.room_id() == room_id)
            .and_then(work)
    }

    async fn toggle_reaction(&self, event_id: &str, key: &str) {
        if reactions::scenario().toggle_has_no_echo {
            tracing::debug!(event_id, "demo: swallowing a reaction toggle");
            return;
        }
        let prepared = {
            let Ok(mut guard) = self.active.lock() else {
                return;
            };
            let Some(active) = guard.as_mut() else {
                return;
            };
            let Some(offset) = active
                .messages
                .iter()
                .position(|message| message.event_id.as_deref() == Some(event_id))
            else {
                return;
            };
            let row = active.prepended.saturating_add(offset);
            let Some(message) = active.messages.get_mut(offset) else {
                return;
            };
            let own = reactions::own_send(message, key);
            if !powers::messages().allows_toggle(own) {
                tracing::info!(
                    event_id,
                    ?own,
                    "demo: the power levels refuse this reaction toggle"
                );
                return;
            }
            reactions::toggle(message, key, data::own_user());
            (active.timeline_tx.clone(), row, message.clone())
        };
        let (timeline_tx, index, message) = prepared;

        send_patch(&timeline_tx, TimelinePatch::Set { index, message }).await;
    }

    async fn run_command(
        &self,
        command: TimelineCommand,
        timeline_tx: &mpsc::Sender<TimelineUpdate>,
    ) -> Option<PaginationDirection> {
        match command {
            TimelineCommand::PaginateBackwards => return Some(PaginationDirection::Backwards),
            TimelineCommand::PaginateForwards => return Some(PaginationDirection::Forwards),
            TimelineCommand::MarkRead(visibility) => {
                tracing::debug!(?visibility, "demo: a read receipt goes out");
            }
            TimelineCommand::JumpTo(event_id) => {
                let target = self.loaded_row_of(&event_id);
                drop(
                    timeline_tx
                        .send(TimelineUpdate::JumpOutcome { event_id, target })
                        .await,
                );
            }
            TimelineCommand::ToggleReaction { event_id, key, .. } => {
                self.toggle_reaction(&event_id, &key).await;
            }
            TimelineCommand::VotePoll {
                event_id,
                answer_id,
            } => self.vote_poll(&event_id, &answer_id, timeline_tx).await,
            TimelineCommand::EndPoll { event_id } => self.end_poll(&event_id, timeline_tx).await,
            TimelineCommand::EditPoll { event_id, draft } => {
                self.edit_poll(&event_id, &draft, timeline_tx).await;
            }
            TimelineCommand::LocateAudio { request, lookup } => {
                let track = self.locate_audio(&lookup);
                drop(
                    timeline_tx
                        .send(TimelineUpdate::AudioLocated {
                            request,
                            track: track.map(Box::new),
                        })
                        .await,
                );
            }
            TimelineCommand::LocateMedia { request, lookup } => {
                let place = self.locate_media(&lookup);
                drop(
                    timeline_tx
                        .send(TimelineUpdate::MediaLocated {
                            request,
                            place: place.map(Box::new),
                        })
                        .await,
                );
            }
            TimelineCommand::LocateSource { request, event_id } => {
                let source = self.locate_source(&event_id);
                drop(
                    timeline_tx
                        .send(TimelineUpdate::SourceLocated {
                            request,
                            source: source.map(Box::new),
                        })
                        .await,
                );
            }
            TimelineCommand::LocateReaders { request, event_id } => {
                let readers = self.locate_readers(&event_id);
                drop(
                    timeline_tx
                        .send(TimelineUpdate::ReadersLocated {
                            request,
                            readers: readers.map(Box::new),
                        })
                        .await,
                );
            }
            TimelineCommand::LoadMedia { event_id } => {
                self.load_media(&event_id, timeline_tx).await;
            }
            TimelineCommand::ShowRefused { event_id } => {
                self.show_refused(&event_id, timeline_tx).await;
            }
            TimelineCommand::RecheckMedia => self.recheck_media(timeline_tx).await,
            TimelineCommand::Reclassify(rows) => self.reclassify(rows).await,
        }
        None
    }

    fn media_rows(&self) -> Vec<(usize, TimelineMessage)> {
        let Ok(guard) = self.active.lock() else {
            return Vec::new();
        };
        guard.iter().fold(Vec::new(), |mut rows, active| {
            rows.extend(
                active
                    .messages
                    .iter()
                    .enumerate()
                    .filter(|(_, message)| {
                        message.body.media().is_some() || message.body.audio().is_some()
                    })
                    .map(|(offset, message)| {
                        (active.prepended.saturating_add(offset), message.clone())
                    }),
            );
            rows
        })
    }

    async fn load_media(&self, event_id: &str, timeline_tx: &mpsc::Sender<TimelineUpdate>) {
        let Some((index, message)) = self
            .media_rows()
            .into_iter()
            .find(|(_, message)| message.event_id.as_deref() == Some(event_id))
        else {
            tracing::debug!(event_id, "demo: no media to load in that row");
            return;
        };
        let Some(content) = thumbnail_content(&message) else {
            return;
        };
        tracing::info!(event_id, "demo: the media you asked for downloads");
        media::remember_downloaded(&content);
        send_patch(
            timeline_tx,
            TimelinePatch::Set {
                index,
                message: message.clone(),
            },
        )
        .await;
        settings::pause_media_load().await;
        send_patch(
            timeline_tx,
            TimelinePatch::Enrich(thumbnail_ready(&message)),
        )
        .await;
    }

    async fn recheck_media(&self, timeline_tx: &mpsc::Sender<TimelineUpdate>) {
        let rows = self.media_rows();
        let cleared = media::take_cleared();
        if cleared {
            for content in rows.iter().filter_map(|(_, row)| thumbnail_content(row)) {
                media::take_off_disk(&content);
            }
        }
        let mut fetched = Vec::new();
        for (index, message) in rows {
            let content = thumbnail_content(&message);
            let withheld = !message.is_own
                && content
                    .as_ref()
                    .is_some_and(|content| media::DemoMediaCache.withholds(content));
            send_patch(
                timeline_tx,
                TimelinePatch::Set {
                    index,
                    message: message.clone(),
                },
            )
            .await;
            if let Some(content) = content
                && !withheld
            {
                fetched.push((content, message));
            }
        }
        if cleared {
            settings::pause_media_load().await;
        }
        for (content, message) in fetched {
            if cleared {
                media::remember_downloaded(&content);
            }
            send_patch(
                timeline_tx,
                TimelinePatch::Enrich(thumbnail_ready(&message)),
            )
            .await;
        }
    }

    fn locate_readers(&self, event_id: &str) -> Option<MessageReaders> {
        let guard = self.active.lock().ok()?;
        let active = guard.as_ref()?;
        receipts::readers_of(&active.messages, &active.receipts, event_id)
    }

    fn locate_source(&self, event_id: &str) -> Option<EventSource> {
        if message_menu::scenario().source_unavailable {
            return None;
        }
        let guard = self.active.lock().ok()?;
        let active = guard.as_ref()?;
        let message = active
            .messages
            .iter()
            .find(|message| message.event_id.as_deref() == Some(event_id))?;
        source::event_source(active.room_id(), message)
    }

    fn active_conversation(&self) -> Option<Conversation> {
        self.active
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|active| active.conversation.clone()))
    }

    fn locate_audio(&self, lookup: &AudioLookup) -> Option<AudioTrack> {
        let guard = self.active.lock().ok()?;
        let active = guard.as_ref()?;
        locate_audio(lookup, active.messages.iter().cloned())
    }

    fn locate_media(&self, lookup: &MediaLookup) -> Option<MediaPlace> {
        let guard = self.active.lock().ok()?;
        let active = guard.as_ref()?;
        locate_media(lookup, &active.messages)
    }

    async fn run_timeline(
        &self,
        room_id: &RoomId,
        focus: TimelineFocus,
        rows: RowFilter,
        timeline_tx: mpsc::Sender<TimelineUpdate>,
        mut cmd_rx: mpsc::UnboundedReceiver<TimelineCommand>,
        close: &CancellationToken,
    ) -> Result<()> {
        let scenario = timeline::scenario();
        if focus == TimelineFocus::ReadPosition {
            self.look_back(room_id, rows, scenario, &timeline_tx)
                .await?;
        }
        self.reopen_in_its_thread(room_id, &focus)?;
        let freshness = thread_answer(&focus).await?;
        if scenario.reset_is_slow {
            sleep(timeline::SLOW_RESET_DELAY).await;
        }
        let Some(OpenedWindow {
            all,
            newer,
            older_replies,
            messages,
            reset_messages,
        }) = self
            .open_window(room_id, &focus, freshness, rows, &timeline_tx, close)
            .await?
        else {
            return Ok(());
        };
        let returns_history = scenario.pagination_returns_history && focus.thread_root().is_none();
        let hit_end = older_replies.is_empty() && !returns_history;
        self.announce_opening(&focus, freshness, hit_end, &timeline_tx)
            .await;

        spawn_scenario_tasks(
            &self.active,
            scenario,
            &focus,
            &timeline_tx,
            &messages,
            reset_messages,
        );
        spawn_poll_activity(&self.active, &timeline_tx);
        self.spawn_poll_revocation();
        self.spawn_power_change();

        let mut paging = Paging {
            returns_history,
            history: 0,
            messages,
            all,
            newer,
            older_replies,
        };
        let mut arrival = pin!(threads::next_arrival());
        let mut reply_arrived = false;
        loop {
            let command = tokio::select! {
                command = cmd_rx.recv() => command,
                () = &mut arrival, if !reply_arrived => {
                    reply_arrived = true;
                    self.let_a_reply_arrive().await;
                    continue;
                }
            };
            let Some(command) = command else { break };
            let Some(direction) = self.run_command(command, &timeline_tx).await else {
                continue;
            };
            let hit_end = self.page_in(direction, &mut paging, &timeline_tx).await;
            let update = TimelineUpdate::Pagination {
                direction,
                outcome: PaginationOutcome::Completed { hit_end },
            };
            if timeline_tx.send(update).await.is_err() {
                break;
            }
        }

        Ok(())
    }
}

async fn thread_answer(focus: &TimelineFocus) -> Result<Freshness> {
    let Some(first_message) = focus.thread_root() else {
        return Ok(Freshness::UpToDate);
    };
    threads::pause().await;
    let scenario = threads::scenario();
    let first_time = threads::opens_for_the_first_time(first_message);
    unavailable_if(first_time && scenario.first_opening_fails, "the thread")?;
    Ok(if first_time && scenario.first_opening_is_outdated {
        Freshness::Outdated
    } else {
        Freshness::UpToDate
    })
}

fn thumbnail_content(message: &TimelineMessage) -> Option<ContentKey> {
    message.body.media()?.1.thumbnail.clone()
}

fn thumbnail_ready(message: &TimelineMessage) -> EnrichmentDelta {
    EnrichmentDelta {
        unique_id: message.unique_id.clone(),
        thumbnail_content: thumbnail_content(message),
        fingerprint: message.enrichment_fingerprint(),
        thumbnail: ThumbnailOutcome::Ready,
        avatar: None,
        pronouns: None,
    }
}

#[async_trait]
impl TimelinePort for DemoAuthed {
    async fn subscribe_timeline(
        &self,
        room_id: &RoomId,
        focus: TimelineFocus,
        rows: RowFilter,
        timeline_tx: mpsc::Sender<TimelineUpdate>,
        cmd_rx: mpsc::UnboundedReceiver<TimelineCommand>,
        close: CancellationToken,
    ) -> Result<()> {
        let subscription = self.run_timeline(room_id, focus, rows, timeline_tx, cmd_rx, &close);
        close
            .run_until_cancelled(subscription)
            .await
            .unwrap_or(Ok(()))
    }

    async fn send_text(
        &self,
        conversation: &Conversation,
        body: &str,
        emotes: &[Emote],
        in_reply_to: Option<&str>,
        profile: Option<&SavedProfile>,
    ) -> Result<()> {
        powers::refuse_unless(powers::messages().send_messages, "sending messages")?;
        self.refuse_held(&conversation.room_id)?;
        unavailable_if(timeline::scenario().sends_are_refused, "sending messages")?;
        self.with_room_facts(conversation, |facts| match in_reply_to {
            Some(answered) => draft_size::reply(body, emotes, answered, profile, facts),
            None => draft_size::message(body, emotes, profile, facts),
        })
        .checked()?;
        self.append_own_message(
            conversation,
            OwnText {
                body,
                emotes,
                profile,
            },
            in_reply_to,
        )
        .await;
        Ok(())
    }

    async fn edit_message(&self, room_id: &RoomId, edit: &MessageEdit) -> Result<()> {
        powers::refuse_unless(powers::messages().send_messages, "editing messages")?;
        self.refuse_held(room_id)?;
        unavailable_if(timeline::scenario().edits_are_refused, "editing messages")?;
        let profile = self.edited_profile(room_id, &edit.target);
        let kept = profile.as_ref().map(|profile| EditedProfile {
            id: &profile.id,
            fallback: profile.fallback_name(),
        });
        self.with_room_facts(&Conversation::of_room(room_id.clone()), |facts| {
            draft_size::edit(edit, kept, facts)
        })
        .checked()?;
        let RevisedText {
            timeline_tx,
            row,
            previous,
            message,
        } = self.revise_own_text(room_id, edit).ok_or_else(|| {
            AppError::Other(
                "demo mode edits only an own text or caption in the open window".to_owned(),
            )
        })?;
        send_patch(
            &timeline_tx,
            TimelinePatch::Set {
                index: row,
                message,
            },
        )
        .await;
        if timeline::scenario().edits_fail && edit.target.event_id().is_some() {
            spawn_edit_refusal(
                Arc::clone(&self.active),
                timeline_tx,
                edit.clone(),
                previous,
            );
        }
        Ok(())
    }

    async fn send_poll(&self, conversation: &Conversation, draft: &PollDraft) -> Result<()> {
        powers::refuse_unless(powers::polls().start, "starting polls")?;
        self.refuse_held(&conversation.room_id)?;
        unavailable_if(timeline::scenario().sends_are_refused, "sending polls")?;
        self.with_room_facts(conversation, |facts| draft_size::poll_start(draft, facts))
            .checked()?;
        self.append_own_poll(conversation, draft).await;
        Ok(())
    }

    async fn resend(&self, room_id: &RoomId, local_id: &str) -> Result<()> {
        self.refuse_held(room_id)?;
        self.patch_queued_send(room_id, local_id, Settle::Resend)
            .await
    }

    async fn discard_send(&self, room_id: &RoomId, local_id: &str) -> Result<()> {
        self.patch_queued_send(room_id, local_id, Settle::Discard)
            .await
    }

    async fn delete_message(&self, room_id: &RoomId, event_id: &str) -> Result<()> {
        message_menu::pause().await;
        if self
            .deleted
            .lock()
            .is_ok_and(|deleted| deleted.contains(event_id))
        {
            tracing::debug!(event_id, "demo: the message is already deleted");
            return Ok(());
        }
        let own = self
            .room_history(room_id)
            .iter()
            .find(|message| message.event_id.as_deref() == Some(event_id))
            .map(|message| message.is_own)
            .ok_or_else(|| AppError::Other(format!("{event_id} is not in {room_id}")))?;
        let permissions = powers::messages();
        let allowed = if own {
            permissions.delete_own
        } else {
            permissions.delete_others
        };
        unavailable_if(!allowed, "deleting this message")?;
        unavailable_if(message_menu::scenario().delete_refused, "deleting messages")?;
        tracing::debug!(%room_id, event_id, "demo: deleting a message");
        let fails = message_menu::scenario().delete_fails;
        if !fails && let Ok(mut deleted) = self.deleted.lock() {
            deleted.insert(event_id.to_owned());
        }
        let Some(removed) = self.remove_from_window(room_id, event_id, !fails) else {
            return Ok(());
        };
        let timeline_tx = removed.timeline_tx.clone();
        send_patch(&timeline_tx, TimelinePatch::Remove { index: removed.row }).await;
        for (index, message) in removed.replies.clone() {
            send_patch(&timeline_tx, TimelinePatch::Set { index, message }).await;
        }
        if fails {
            spawn_deletion_refusal(Arc::clone(&self.active), removed);
        } else {
            self.change_board(room_id, |_| {});
            self.tell_thread_news();
        }
        Ok(())
    }

    async fn send_attachment(
        &self,
        conversation: &Conversation,
        attachment: &OutgoingAttachment,
        abandon: CancellationToken,
    ) -> Result<AttachmentHandoff> {
        powers::refuse_unless(powers::messages().send_messages, "sending attachments")?;
        self.refuse_held(&conversation.room_id)?;
        if attachments::scenario().refuses_size {
            return Err(AppError::AttachmentTooLarge {
                limit: attachments::PRETEND_UPLOAD_LIMIT,
            });
        }
        let content_type = if attachment.as_document {
            mime::APPLICATION_OCTET_STREAM.as_ref()
        } else {
            attachment.picked.mimetype.as_str()
        };
        let media = MediaDraft {
            attachment,
            content_type,
            thumbnail: false,
        };
        self.with_room_facts(conversation, |facts| draft_size::media(&media, facts))
            .checked()?;
        if attachments::scenario().send_fails {
            tokio::select! {
                biased;
                () = abandon.cancelled() => return Ok(AttachmentHandoff::Abandoned),
                () = attachments::pause_upload() => {}
            }
            return Err(unavailable("sending attachments"));
        }

        let total = attachment.picked.size;
        let uploads_slowly = attachments::scenario().upload_is_slow;
        let opening = if uploads_slowly {
            SendState::Uploading { sent: 0, total }
        } else {
            SendState::Sent
        };
        let Some((index, settled)) = self
            .append_own_attachment(conversation, attachment, opening)
            .await
        else {
            return Ok(AttachmentHandoff::Queued);
        };
        if uploads_slowly && let Some(timeline_tx) = self.timeline_sender(&conversation.room_id) {
            spawn_upload_progress(timeline_tx, index, settled, total);
        }
        Ok(AttachmentHandoff::Queued)
    }
}
