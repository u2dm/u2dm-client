use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::sync::mpsc;

use crate::adapters::demo::matrix::timeline_tasks::spawn_seen;
use crate::adapters::demo::matrix::{ActiveRoom, DemoAuthed, unavailable, unavailable_if};
use crate::adapters::demo::{attachments, data, profiles, receipts, timeline};
use crate::domain::emote::Emote;
use crate::domain::image_pack::PackImage;
use crate::domain::media::OutgoingAttachment;
use crate::domain::message::{ReplyInfo, SendState, TimelineMessage};
use crate::domain::profile_book::SavedProfile;
use crate::domain::room::RoomId;
use crate::domain::thread::Conversation;
use crate::domain::timeline::{TimelinePatch, TimelineUpdate};
use crate::error::{AppError, Result};

pub(super) struct OwnText<'a> {
    pub(super) body: &'a str,
    pub(super) emotes: &'a [Emote],
    pub(super) profile: Option<&'a SavedProfile>,
}

#[derive(Clone, Copy)]
pub(super) enum Settle {
    Resend,
    Discard,
}

impl DemoAuthed {
    pub(in crate::adapters::demo::matrix) fn refuse_held(&self, room_id: &RoomId) -> Result<()> {
        let alert_stands =
            self.encryption.holds_encrypted_sends() || self.identity.holds_sends(room_id);
        if alert_stands && self.room_is_encrypted(room_id) {
            tracing::debug!(%room_id, "demo: an identity alert holds the encrypted send");
            return Err(AppError::SendHeld);
        }
        Ok(())
    }

    fn keep_own_send(&self, room_id: &RoomId, message: &TimelineMessage) {
        if let Ok(mut own_sends) = self.own_sends.lock() {
            own_sends
                .entry(room_id.clone())
                .or_default()
                .push(message.clone());
        }
        self.tell_thread_news();
    }

    fn settle_own_send(&self, room_id: &RoomId, local_id: &str, settle: Settle) {
        let Ok(mut own_sends) = self.own_sends.lock() else {
            return;
        };
        let Some(sent) = own_sends.get_mut(room_id) else {
            return;
        };
        match settle {
            Settle::Resend => {
                if let Some(message) = sent
                    .iter_mut()
                    .find(|m| m.local_id.as_deref() == Some(local_id))
                {
                    mark_sent(message);
                }
            }
            Settle::Discard => sent.retain(|m| m.local_id.as_deref() != Some(local_id)),
        }
        drop(own_sends);
        self.tell_thread_news();
    }

    pub(super) fn append_own(
        &self,
        conversation: &Conversation,
        in_reply_to: Option<&str>,
        build: impl FnOnce(Option<ReplyInfo>) -> TimelineMessage,
    ) -> Option<(mpsc::Sender<TimelineUpdate>, usize, TimelineMessage)> {
        let thread_root = self.thread_written_in(conversation, in_reply_to);
        self.with_active(&conversation.room_id, |active| {
            let reply = in_reply_to.and_then(|event_id| self.reply_in_room(active, event_id));
            let message = TimelineMessage {
                thread_root,
                ..build(reply)
            };
            self.keep_own_send(&conversation.room_id, &message);
            if !active.goes_on_with(&message) {
                return None;
            }
            active.messages.push(message.clone());
            let index = active.messages.len() - 1;
            Some((active.timeline_tx.clone(), index, message))
        })
    }

    fn thread_written_in(
        &self,
        conversation: &Conversation,
        in_reply_to: Option<&str>,
    ) -> Option<String> {
        let Conversation { room_id, thread } = conversation;
        thread
            .clone()
            .or_else(|| self.thread_holding(room_id, in_reply_to?))
    }

    fn reply_in_room(&self, active: &ActiveRoom, event_id: &str) -> Option<ReplyInfo> {
        reply_info(&active.messages, event_id)
            .or_else(|| reply_info(&self.room_history(active.room_id()), event_id))
    }

    pub(super) async fn patch_queued_send(
        &self,
        room_id: &RoomId,
        local_id: &str,
        settle: Settle,
    ) -> Result<()> {
        let prepared = {
            let Ok(mut guard) = self.active.lock() else {
                return Err(unavailable("the demo timeline"));
            };
            let Some(active) = guard.as_mut() else {
                return Err(unavailable("the demo timeline"));
            };
            unavailable_if(active.room_id() != room_id, "the demo timeline")?;
            let index = active
                .messages
                .iter()
                .position(|m| m.local_id.as_deref() == Some(local_id))
                .ok_or_else(|| AppError::Other(format!("no queued send for {local_id}")))?;
            let patch = match settle {
                Settle::Resend => {
                    let Some(message) = active.messages.get_mut(index) else {
                        return Err(unavailable("the demo timeline"));
                    };
                    mark_sent(message);
                    TimelinePatch::Set {
                        index,
                        message: message.clone(),
                    }
                }
                Settle::Discard => {
                    active.messages.remove(index);
                    TimelinePatch::Remove { index }
                }
            };
            self.settle_own_send(room_id, local_id, settle);
            (active.timeline_tx.clone(), patch)
        };
        let (timeline_tx, patch) = prepared;
        send_patch(&timeline_tx, patch).await;
        Ok(())
    }

    pub(super) async fn append_own_message(
        &self,
        conversation: &Conversation,
        text: OwnText<'_>,
        in_reply_to: Option<&str>,
    ) {
        if self.timeline_sender(&conversation.room_id).is_none() {
            self.send_to_closed_room(conversation, &text);
            return;
        }
        let own = |reply| TimelineMessage {
            profile: text.profile.map(profiles::sent_as),
            ..data::own_message(
                self.sent.fetch_add(1, Ordering::Relaxed),
                text.body,
                text.emotes,
                reply,
                outgoing_send_state(),
            )
        };
        let Some((timeline_tx, _, message)) = self.append_own(conversation, in_reply_to, own)
        else {
            return;
        };

        let seen = receipts::scenario().member_sees_sends && message.event_id.is_some();
        let unique_id = message.unique_id.clone();
        send_patch(&timeline_tx, TimelinePatch::PushBack(message)).await;
        if seen {
            spawn_seen(Arc::clone(&self.active), unique_id);
        }
    }

    fn send_to_closed_room(&self, conversation: &Conversation, text: &OwnText<'_>) {
        let Conversation { room_id, thread } = conversation;
        let message = TimelineMessage {
            profile: text.profile.map(profiles::sent_as),
            thread_root: thread.clone(),
            ..data::own_message(
                self.sent.fetch_add(1, Ordering::Relaxed),
                text.body,
                text.emotes,
                None,
                SendState::Sent,
            )
        };
        self.keep_own_send(room_id, &message);
        let arrived = data::Arrived::yours_now(
            message.body.preview_kind(),
            data::body_preview(&message.body),
        );
        self.change_lists(|lists| {
            lists.overrides.read.insert(room_id.to_string());
            lists
                .overrides
                .arrivals
                .insert(room_id.to_string(), arrived);
        });
        self.echo_rooms();
        tracing::debug!(%room_id, "demo: a message went to a room that is not open");
    }

    pub(in crate::adapters::demo::matrix) async fn append_own_sticker(
        &self,
        conversation: &Conversation,
        image: &PackImage,
        in_reply_to: Option<&str>,
        profile: Option<&SavedProfile>,
    ) {
        let own = |reply| TimelineMessage {
            profile: profile.map(profiles::sent_as),
            ..data::own_sticker(self.sent.fetch_add(1, Ordering::Relaxed), image, reply)
        };
        let Some((timeline_tx, _, message)) = self.append_own(conversation, in_reply_to, own)
        else {
            return;
        };

        send_patch(&timeline_tx, TimelinePatch::PushBack(message)).await;
    }

    pub(in crate::adapters::demo::matrix) async fn post_own_row(
        &self,
        room_id: &RoomId,
        message: TimelineMessage,
    ) {
        self.keep_own_send(room_id, &message);
        let timeline_tx = {
            let Ok(mut guard) = self.active.lock() else {
                return;
            };
            let Some(active) = guard
                .as_mut()
                .filter(|active| active.room_id() == room_id && active.goes_on_with(&message))
            else {
                return;
            };
            active.messages.push(message.clone());
            active.timeline_tx.clone()
        };
        send_patch(&timeline_tx, TimelinePatch::PushBack(message)).await;
    }

    pub(super) fn timeline_sender(&self, room_id: &RoomId) -> Option<mpsc::Sender<TimelineUpdate>> {
        let guard = self.active.lock().ok()?;
        let active = guard.as_ref()?;
        (active.room_id() == room_id).then(|| active.timeline_tx.clone())
    }

    pub(super) async fn append_own_attachment(
        &self,
        conversation: &Conversation,
        attachment: &OutgoingAttachment,
        opening: SendState,
    ) -> Option<(usize, TimelineMessage)> {
        let in_reply_to = attachment.reply_to.as_deref();
        let (timeline_tx, index, settled) =
            self.append_own(conversation, in_reply_to, |reply| {
                let settled = data::own_attachment(
                    self.sent.fetch_add(1, Ordering::Relaxed),
                    attachment,
                    reply,
                );
                remember_sent_media(&settled, attachment);
                settled
            })?;

        let mut opening_echo = settled.clone();
        opening_echo.send_state = opening;
        send_patch(&timeline_tx, TimelinePatch::PushBack(opening_echo)).await;
        Some((index, settled))
    }
}

pub(super) fn outgoing_send_state() -> SendState {
    if timeline::scenario().sends_fail {
        SendState::Failed
    } else if receipts::scenario().sends_stay_pending {
        SendState::Sending
    } else {
        SendState::Sent
    }
}

fn mark_sent(message: &mut TimelineMessage) {
    message.send_state = SendState::Sent;
    message.event_id = Some(message.unique_id.clone());
    message.local_id = None;
}

fn remember_sent_media(settled: &TimelineMessage, attachment: &OutgoingAttachment) {
    let Some(event_id) = settled.event_id.as_deref() else {
        return;
    };
    attachments::remember_sent_file(event_id, &attachment.picked.path);
    if !attachment.as_document
        && let Some(preview) = attachment.picked.preview_path()
    {
        attachments::remember_preview(event_id, preview);
    }
}

fn reply_info(messages: &[TimelineMessage], event_id: &str) -> Option<ReplyInfo> {
    messages
        .iter()
        .find(|message| message.event_id.as_deref() == Some(event_id))
        .map(|message| data::quote_of(event_id.to_owned(), message))
}

pub(in crate::adapters::demo::matrix) async fn send_patch(
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
    patch: TimelinePatch,
) {
    send_update(timeline_tx, TimelineUpdate::patch(patch)).await;
}

pub(in crate::adapters::demo::matrix) async fn send_update(
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
    update: TimelineUpdate,
) {
    if let Err(e) = timeline_tx.send(update).await {
        tracing::debug!("demo timeline receiver closed: {e}");
    }
}
