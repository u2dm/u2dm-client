use std::sync::Arc;

use super::messages::UserMessage;
use super::view::AppViewState;
use crate::domain::event_size::EventIds;
use crate::domain::message::MessagePermissions;
use crate::domain::poll::PollPermissions;
use crate::domain::room::RoomId;
use crate::domain::timeline::{TimelinePatch, TimelineStatus};
use crate::domain::verification::VerificationEvent;

pub enum Effect {
    Snapshot(Arc<AppViewState>),
    SelectedRoom {
        id: RoomId,
        name: String,
        avatar_mxc: Option<String>,
        member_count: u64,
        encrypted: bool,
        event_ids: EventIds,
        readable_by_anyone: bool,
        polls: PollPermissions,
        messages: MessagePermissions,
        thread: Option<String>,
        place: Option<String>,
        generation: i32,
        live: bool,
    },
    Timeline {
        room_id: RoomId,
        generation: i32,
        patch: Box<TimelinePatch>,
    },
    TimelineStatus {
        room_id: RoomId,
        generation: i32,
        status: TimelineStatus,
    },
    TimelineFocus {
        room_id: RoomId,
        generation: i32,
        event_id: String,
        row: usize,
    },
    Verification(VerificationUpdate),
    SessionReset(Box<AppViewState>),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum VerificationActivity {
    #[default]
    None,
    Accepting,
    Declining,
    Confirming,
}

pub enum VerificationUpdate {
    Flow(VerificationEvent),
    Busy(VerificationActivity),
    Failed(UserMessage),
    Dismissed,
}
