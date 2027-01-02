use std::collections::BTreeMap;
use std::fmt;

use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessagePreviewKind, RichText};
use crate::domain::room::RoomId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub room_id: RoomId,
    pub thread: Option<String>,
}

impl Conversation {
    pub const fn of_room(room_id: RoomId) -> Self {
        Self {
            room_id,
            thread: None,
        }
    }
}

impl fmt::Display for Conversation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.thread {
            None => write!(f, "{}", self.room_id),
            Some(root) => write!(f, "{}, thread {root}", self.room_id),
        }
    }
}

pub type ThreadSummaries = BTreeMap<String, ThreadSummary>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSummary {
    pub replies: u32,
    pub latest: Option<LatestReply>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestReply {
    pub event_id: String,
    pub sender: NamedUser,
    pub profile: Option<String>,
    pub is_own: bool,
    pub kind: MessagePreviewKind,
    pub body: RichText,
}
