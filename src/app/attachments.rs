use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::event::{AppEvent, AttachmentPicked};
use super::input::EventSender;
use super::send_lanes::SendLanes;
use super::sending_profiles::ProfileSource;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{AttachmentKind, AttachmentView, Toast};
use crate::domain::emote::ComposerText;
use crate::domain::media::{AttachmentPick, OutgoingAttachment, PickedAttachment};
use crate::domain::thread::Conversation;
use crate::error::AppError;
use crate::ports::matrix::{AttachmentHandoff, TimelinePort};
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;
use crate::util::format_bytes;

pub(super) struct AttachmentSend {
    pub(super) conversation: Conversation,
    pub(super) caption: ComposerText,
    pub(super) as_document: bool,
    pub(super) reply_to: Option<String>,
}

struct InFlight {
    submission: u64,
    abandon: CancellationToken,
}

struct Draft {
    pick: u64,
    conversation: Conversation,
    attachment: PickedAttachment,
    send: Option<InFlight>,
}

impl Draft {
    fn is_sending(&self) -> bool {
        self.send.is_some()
    }

    fn accepts_send(&self, conversation: &Conversation) -> bool {
        !self.is_sending() && &self.conversation == conversation
    }

    fn awaits(&self, submission: u64) -> bool {
        self.send
            .as_ref()
            .is_some_and(|send| send.submission == submission)
    }

    fn into_unused_attachment(self) -> Option<PickedAttachment> {
        (!self.is_sending()).then_some(self.attachment)
    }

    fn into_abandoned_attachment(self) -> PickedAttachment {
        if let Some(send) = self.send {
            send.abandon.cancel();
        }
        self.attachment
    }
}

pub(super) struct Attachments {
    media_files: Arc<dyn MediaFilePort>,
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    draft: Option<Draft>,
    picks: u64,
    submissions: u64,
    releases: TaskGroup,
}

impl Attachments {
    pub(super) fn new(
        media_files: Arc<dyn MediaFilePort>,
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
    ) -> Self {
        Self {
            media_files,
            output,
            events,
            draft: None,
            picks: 0,
            submissions: 0,
            releases: TaskGroup::new("attachment-releases"),
        }
    }

    pub(super) fn pick(
        &mut self,
        group: &mut TaskGroup,
        conversation: Conversation,
        source: AttachmentPick,
    ) {
        self.clear();
        self.picks = self.picks.saturating_add(1);
        let pick = self.picks;
        let media_files = Arc::clone(&self.media_files);
        let events = self.events.clone();
        group.spawn(async move {
            let outcome = match media_files.pick_attachment(source).await {
                Ok(None) => return,
                Ok(Some(picked)) => Ok(picked),
                Err(e) => {
                    tracing::warn!("failed to read the chosen attachment: {e}");
                    Err(UserMessage::new(UserMessageKind::AttachmentUnreadable))
                }
            };
            if events
                .send(AppEvent::AttachmentPicked(Box::new(AttachmentPicked {
                    pick,
                    conversation,
                    outcome,
                })))
                .is_err()
            {
                tracing::debug!("app event channel closed; dropping the picked attachment");
            }
        });
    }

    pub(super) fn adopt(&mut self, picked: AttachmentPicked, selected: Option<&Conversation>) {
        if picked.pick != self.picks {
            tracing::debug!("dropping an attachment picked for a draft that was replaced");
            self.release_unadopted(picked.outcome);
            return;
        }
        if selected != Some(&picked.conversation) {
            tracing::debug!(
                "dropping an attachment picked for a conversation that is no longer open"
            );
            self.release_unadopted(picked.outcome);
            return;
        }
        match picked.outcome {
            Ok(attachment) => {
                let draft = Draft {
                    pick: picked.pick,
                    conversation: picked.conversation,
                    attachment,
                    send: None,
                };
                self.publish(describe(&draft, UserMessage::default()));
                self.draft = Some(draft);
            }
            Err(failure) => show_toast(self.output.as_ref(), Toast::Error(failure)),
        }
    }

    pub(super) fn send(
        &mut self,
        lanes: &mut SendLanes,
        timeline: Arc<dyn TimelinePort>,
        send: AttachmentSend,
        profiles: ProfileSource,
    ) -> bool {
        let AttachmentSend {
            conversation,
            caption,
            as_document,
            reply_to,
        } = send;
        self.submissions = self.submissions.saturating_add(1);
        let submission = self.submissions;
        let Some(draft) = self
            .draft
            .as_mut()
            .filter(|draft| draft.accepts_send(&conversation))
        else {
            return false;
        };
        let abandon = CancellationToken::new();
        draft.send = Some(InFlight {
            submission,
            abandon: abandon.clone(),
        });
        let picked = draft.attachment.clone();
        let sending = describe(draft, UserMessage::default());
        self.publish(sending);

        let events = self.events.clone();
        lanes.spawn(conversation.room_id.clone(), async move {
            let chosen = profiles.chosen(&conversation.room_id, &caption.text).await;
            let attachment = OutgoingAttachment {
                picked,
                caption: (!chosen.text.is_empty()).then_some(chosen.text),
                caption_emotes: caption.emotes,
                as_document,
                reply_to,
                profile: chosen.profile,
            };
            let outcome = timeline
                .send_attachment(&conversation, &attachment, abandon)
                .await;
            let failure = match outcome {
                Ok(AttachmentHandoff::Queued) => None,
                Ok(AttachmentHandoff::Abandoned) => {
                    tracing::debug!("the attachment was abandoned before it reached the queue");
                    return;
                }
                Err(e) => {
                    tracing::warn!("failed to queue the attachment: {e}");
                    Some(failure_message(&e))
                }
            };
            if events
                .send(AppEvent::AttachmentSettled {
                    submission,
                    failure,
                })
                .is_err()
            {
                tracing::debug!("app event channel closed; dropping the attachment outcome");
            }
        });
        true
    }

    pub(super) fn settle(&mut self, submission: u64, failure: Option<UserMessage>) {
        let Some(draft) = self.draft.as_mut().filter(|draft| draft.awaits(submission)) else {
            tracing::debug!("dropping the outcome of an abandoned attachment send");
            return;
        };
        draft.send = None;
        match failure {
            Some(failure) => {
                let failed = describe(draft, failure);
                self.publish(failed);
            }
            None => self.clear(),
        }
    }

    pub(super) fn follow(&mut self, selected: Option<&Conversation>) {
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| Some(&draft.conversation) != selected)
        {
            self.clear();
        }
    }

    pub(super) fn clear(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        if let Some(attachment) = draft.into_unused_attachment() {
            self.release(attachment);
        }
        self.publish(AttachmentView::default());
    }

    pub(super) fn cancel(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        self.release(draft.into_abandoned_attachment());
        self.publish(AttachmentView::default());
    }

    fn release_unadopted(&mut self, outcome: Result<PickedAttachment, UserMessage>) {
        if let Ok(attachment) = outcome {
            self.release(attachment);
        }
    }

    fn release(&mut self, attachment: PickedAttachment) {
        let media_files = Arc::clone(&self.media_files);
        self.releases
            .spawn(async move { media_files.release_attachment(attachment).await });
    }

    fn publish(&self, view: AttachmentView) {
        self.output
            .publish(Box::new(move |state| state.attachment = view));
    }
}

fn describe(draft: &Draft, error: UserMessage) -> AttachmentView {
    let picked = &draft.attachment;
    let (width, height) = picked.dimensions.unwrap_or((0, 0));
    AttachmentView {
        pick: draft.pick,
        visible: true,
        filename: picked.filename.clone(),
        mimetype: picked.mimetype.clone(),
        size: picked.size,
        width,
        height,
        kind: attachment_kind(picked),
        duration: picked.duration,
        preview_path: picked.preview_path().cloned(),
        sending: draft.is_sending(),
        error: error.kind,
        error_detail: error.detail,
    }
}

fn attachment_kind(picked: &PickedAttachment) -> AttachmentKind {
    if picked.is_video() {
        AttachmentKind::Video
    } else if picked.is_audio() {
        AttachmentKind::Audio
    } else if picked.is_image() {
        AttachmentKind::Image
    } else {
        AttachmentKind::File
    }
}

pub(super) fn upload_failure(error: &AppError) -> Option<UserMessage> {
    match error {
        AppError::AttachmentTooLarge { limit } => Some(UserMessage::about(
            UserMessageKind::AttachmentTooLarge,
            &format_bytes(*limit),
        )),
        AppError::Io(_) => Some(UserMessage::new(UserMessageKind::AttachmentUnreadable)),
        _ => None,
    }
}

fn failure_message(error: &AppError) -> UserMessage {
    upload_failure(error).unwrap_or_else(|| match error {
        AppError::EventTooLarge(oversize) => {
            UserMessage::about(UserMessageKind::CaptionTooLong, &oversize.shorten_by())
        }
        AppError::SendNotAllowed => UserMessage::new(UserMessageKind::SendNotAllowed),
        AppError::SendHeld => UserMessage::new(UserMessageKind::SendHeld),
        _ => UserMessage::new(UserMessageKind::SendAttachmentFailed),
    })
}
