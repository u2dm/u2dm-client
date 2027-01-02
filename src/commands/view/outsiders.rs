use std::sync::Arc;

use super::RosterStatus;
use crate::commands::messages::UserMessage;
use crate::domain::outsiders::{Decision, Outsider};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutsiderList {
    RoomRequests,
    SpaceRequests,
    Banned,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PendingDecision {
    #[default]
    None,
    Accept,
    Decline,
    Unban,
}

impl From<Decision> for PendingDecision {
    fn from(decision: Decision) -> Self {
        match decision {
            Decision::Accept => Self::Accept,
            Decision::Decline => Self::Decline,
            Decision::Unban => Self::Unban,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct OutsiderRow {
    pub person: Arc<Outsider>,
    pub by_you: bool,
    pub offers: Vec<Decision>,
    pub pending: PendingDecision,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct OutsiderListView {
    pub status: RosterStatus,
    pub total: usize,
    pub rows: Arc<[OutsiderRow]>,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
    pub may_decide: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct OutsidersView {
    pub room: OutsiderListView,
    pub asking: Arc<[String]>,
    pub room_error: UserMessage,
    pub space: OutsiderListView,
    pub banned: OutsiderListView,
}
