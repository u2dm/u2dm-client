use std::future::Future;
use std::sync::Arc;

use super::event::{AppEvent, Enqueue};
use super::input::EventSender;
use super::send_lanes::SendLanes;
use super::sending_profiles::ProfileSource;
use crate::commands::ui::{Draft, MessageDraft};
use crate::commands::view::UnsentMessage;
use crate::domain::message::MessageEdit;
use crate::domain::room::RoomId;
use crate::domain::thread::Conversation;
use crate::error::{AppError, Result};
use crate::ports::matrix::TimelinePort;
use crate::ports::output::AppOutputPort;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Enqueueing,
    Refused,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Composer,
    Notification,
}

pub(super) struct Submitted {
    pub(super) conversation: Conversation,
    pub(super) draft: MessageDraft,
    pub(super) origin: Origin,
}

pub(super) enum NotifiedReply {
    Queued(RoomId),
    Refused(RoomId),
}

struct Submission {
    message: UnsentMessage,
    stage: Stage,
    origin: Origin,
}

impl Submission {
    fn is(&self, submission: i32, stage: Stage) -> bool {
        self.message.submission == submission && self.stage == stage
    }
}

pub(super) struct Submissions {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    issued: i32,
    held: Vec<Submission>,
}

impl Submissions {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            issued: 0,
            held: Vec::new(),
        }
    }

    pub(super) fn send(
        &mut self,
        lanes: &mut SendLanes,
        timeline: Arc<dyn TimelinePort>,
        message: Submitted,
        profiles: ProfileSource,
    ) {
        let Submitted {
            conversation,
            draft,
            origin,
        } = message;
        let body = draft.body.clone();
        let emotes = draft.emotes.clone();
        let reply_to = draft.reply.as_ref().map(|reply| reply.event_id.clone());
        let submission = self.hold(
            &conversation,
            Draft::Message(draft),
            Stage::Enqueueing,
            origin,
        );
        self.settle_on_lane(
            lanes,
            conversation.room_id.clone(),
            submission,
            async move {
                let chosen = profiles.chosen(&conversation.room_id, &body).await;
                timeline
                    .send_text(
                        &conversation,
                        &chosen.text,
                        &emotes,
                        reply_to.as_deref(),
                        chosen.profile.as_ref(),
                    )
                    .await
            },
        );
    }

    pub(super) fn edit(
        &mut self,
        lanes: &mut SendLanes,
        timeline: Arc<dyn TimelinePort>,
        conversation: &Conversation,
        edit: MessageEdit,
    ) {
        let queued = edit.clone();
        let submission = self.hold(
            conversation,
            Draft::Edit(edit),
            Stage::Enqueueing,
            Origin::Composer,
        );
        let room_id = conversation.room_id.clone();
        self.settle_on_lane(lanes, room_id.clone(), submission, async move {
            timeline.edit_message(&room_id, &queued).await
        });
    }

    pub(super) fn unsaved(
        &mut self,
        conversation: &Conversation,
        edit: MessageEdit,
        selected: Option<&Conversation>,
    ) {
        self.hold(
            conversation,
            Draft::Edit(edit),
            Stage::Refused,
            Origin::Composer,
        );
        self.offer(selected);
    }

    fn hold(
        &mut self,
        conversation: &Conversation,
        draft: Draft,
        stage: Stage,
        origin: Origin,
    ) -> i32 {
        self.issued = self.issued.wrapping_add(1);
        self.held.push(Submission {
            message: UnsentMessage {
                submission: self.issued,
                conversation: conversation.clone(),
                draft,
                oversize: None,
            },
            stage,
            origin,
        });
        self.issued
    }

    fn settle_on_lane(
        &self,
        lanes: &mut SendLanes,
        room_id: RoomId,
        submission: i32,
        enqueue: impl Future<Output = Result<()>> + Send + 'static,
    ) {
        let events = self.events.clone();
        lanes.spawn(room_id, async move {
            let enqueue = match enqueue.await {
                Ok(()) => Enqueue::Accepted,
                Err(AppError::EventTooLarge(oversize)) => {
                    tracing::info!(%oversize, "refused a submission over the size limit");
                    Enqueue::Oversized(oversize)
                }
                Err(AppError::SendNotAllowed) => {
                    tracing::info!("refused a submission the power levels do not allow");
                    Enqueue::Refused
                }
                Err(AppError::SendHeld) => {
                    tracing::info!("held a submission until the room's identity alert is resolved");
                    Enqueue::Refused
                }
                Err(e) => {
                    tracing::warn!("failed to enqueue a submission: {e}");
                    Enqueue::Refused
                }
            };
            drop(events.send(AppEvent::SubmissionSettled {
                submission,
                enqueue,
            }));
        });
    }

    pub(super) fn settled(
        &mut self,
        submission: i32,
        enqueue: Enqueue,
        selected: Option<&Conversation>,
    ) -> Option<NotifiedReply> {
        let Some(held) = self
            .held
            .iter_mut()
            .find(|held| held.is(submission, Stage::Enqueueing))
        else {
            tracing::debug!(submission, "dropping the outcome of a forgotten submission");
            return None;
        };
        let origin = held.origin;
        let room_id = held.message.conversation.room_id.clone();
        let outcome = match enqueue {
            Enqueue::Accepted => {
                self.held
                    .retain(|held| held.message.submission != submission);
                NotifiedReply::Queued(room_id)
            }
            Enqueue::Refused => {
                held.stage = Stage::Refused;
                self.offer(selected);
                NotifiedReply::Refused(room_id)
            }
            Enqueue::Oversized(oversize) => {
                held.stage = Stage::Refused;
                held.message.oversize = Some(oversize);
                self.offer(selected);
                NotifiedReply::Refused(room_id)
            }
        };
        (origin == Origin::Notification).then_some(outcome)
    }

    pub(super) fn dismiss(&mut self, submission: i32, selected: Option<&Conversation>) {
        self.held
            .retain(|held| !held.is(submission, Stage::Refused));
        self.offer(selected);
    }

    pub(super) fn offer(&self, selected: Option<&Conversation>) {
        let unsent = self
            .held
            .iter()
            .find(|held| {
                held.stage == Stage::Refused && Some(&held.message.conversation) == selected
            })
            .map(|held| held.message.clone());
        self.output
            .publish(Box::new(move |state| state.unsent = unsent));
    }

    pub(super) fn forget_all(&mut self) {
        self.held.clear();
    }
}
