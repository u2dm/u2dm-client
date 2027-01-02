use std::sync::Arc;

use super::send_lanes::SendLanes;
use super::show_toast;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::Toast;
use crate::domain::poll::PollDraft;
use crate::domain::thread::Conversation;
use crate::error::AppError;
use crate::ports::matrix::TimelinePort;
use crate::ports::output::AppOutputPort;

pub(super) fn send(
    lanes: &mut SendLanes,
    output: Arc<dyn AppOutputPort>,
    timeline: Arc<dyn TimelinePort>,
    conversation: Conversation,
    draft: PollDraft,
) {
    lanes.spawn(conversation.room_id.clone(), async move {
        if let Err(e) = timeline.send_poll(&conversation, &draft).await {
            tracing::warn!("failed to queue a poll: {e}");
            let message = match e {
                AppError::EventTooLarge(oversize) => {
                    UserMessage::about(UserMessageKind::PollTooLong, &oversize.shorten_by())
                }
                AppError::SendNotAllowed => UserMessage::new(UserMessageKind::SendNotAllowed),
                AppError::SendHeld => UserMessage::new(UserMessageKind::SendHeld),
                _ => UserMessage::new(UserMessageKind::SendMessageFailed),
            };
            show_toast(output.as_ref(), Toast::Error(message));
        }
    });
}
