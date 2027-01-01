use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::domain::call::RoomCall;
use crate::domain::event_size::EventIds;
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessagePermissions, MessagePreviewKind, RichText, ServiceEvent};
use crate::domain::poll::PollPermissions;
use crate::domain::room_roles::RoomRoles;
use crate::domain::room_state::HistoryVisibility;
use crate::domain::user_info::UserId;

string_id! {
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub struct RoomId(String);
}

derefs_to_str!(RoomId);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NotifyMode {
    #[default]
    AllMessages,
    MentionsOnly,
    Muted,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Room {
    pub id: RoomId,
    pub display_name: String,
    pub avatar_mxc: Option<String>,
    pub topic: Option<String>,
    pub canonical_alias: Option<String>,
    pub is_direct: bool,
    pub direct_partner: Option<UserId>,
    pub is_encrypted: bool,
    pub event_ids: EventIds,
    pub history_visibility: HistoryVisibility,
    pub poll_permissions: PollPermissions,
    pub message_permissions: MessagePermissions,
    pub may_invite: bool,
    pub may_edit: bool,
    pub may_join_calls: bool,
    pub roles: Arc<RoomRoles>,
    pub call: Option<Arc<RoomCall>>,
    pub member_count: u64,
    pub notifies_besides_mentions: bool,
    pub mentions: UnreadMentions,
    pub has_activity: bool,
    pub notify: NotifyMode,
    pub last_activity_ts: u64,
    pub last_message_sender: Option<NamedUser>,
    pub last_message_profile: Option<String>,
    pub last_message_kind: MessagePreviewKind,
    pub last_message_body: RichText,
    pub last_message_service: Option<ServiceEvent>,
    pub last_message_is_own: bool,
    pub last_message_edited: bool,
    pub successor: Option<RoomId>,
    pub predecessor: Option<RoomId>,
}

impl Room {
    pub fn muted(&self) -> bool {
        matches!(self.notify, NotifyMode::Muted)
    }

    pub fn alert(&self) -> bool {
        !self.muted() && (self.notifies_besides_mentions || self.mentions.any_unseen())
    }

    pub fn mention(&self) -> bool {
        self.mentions.any_unseen() && !self.muted()
    }

    pub fn hint(&self) -> bool {
        self.has_activity && !self.alert()
    }

    pub fn shows_unread(&self) -> bool {
        self.alert() || self.mention() || self.hint()
    }

    pub fn wants_reading(&self) -> bool {
        wants_reading(self.alert(), self.hint(), self.muted())
    }

    pub fn readable_by_anyone(&self) -> bool {
        self.history_visibility == HistoryVisibility::WorldReadable && !self.is_encrypted
    }
}

pub const fn wants_reading(alert: bool, hint: bool, muted: bool) -> bool {
    alert || (hint && !muted)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnreadMentions {
    pub counted: u64,
    pub seen: u64,
}

impl UnreadMentions {
    pub const fn new(counted: u64) -> Self {
        Self { counted, seen: 0 }
    }

    pub const fn any_unseen(self) -> bool {
        self.counted > self.seen
    }

    pub const fn seen_except(self, unseen: u64) -> Self {
        Self {
            counted: self.counted,
            seen: self.counted.saturating_sub(unseen),
        }
    }

    pub const fn recounted(self, counted: u64) -> Self {
        let passed = self.counted.saturating_sub(counted);
        Self {
            counted,
            seen: self.seen.saturating_sub(passed),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnreadFlags {
    pub alert: bool,
    pub mention: bool,
    pub hint: bool,
}

impl UnreadFlags {
    pub fn absorb(&mut self, room: &Room) {
        self.alert |= room.alert();
        self.mention |= room.mention();
        self.hint |= room.hint();
    }

    pub fn absorb_invite(&mut self) {
        self.alert = true;
    }
}

pub type RoomList = Arc<[Arc<Room>]>;

pub fn without_replaced(rooms: &RoomList) -> RoomList {
    let successors: HashMap<&str, &str> = rooms
        .iter()
        .filter_map(|room| Some((room.id.as_ref(), room.successor.as_deref()?)))
        .collect();
    if successors.is_empty() {
        return Arc::clone(rooms);
    }
    let joined: HashSet<&str> = rooms.iter().map(|room| room.id.as_ref()).collect();
    rooms
        .iter()
        .filter(|room| !is_replaced(room.id.as_ref(), &successors, &joined))
        .map(Arc::clone)
        .collect::<Vec<Arc<Room>>>()
        .into()
}

fn is_replaced<'a>(
    id: &'a str,
    successors: &HashMap<&'a str, &'a str>,
    joined: &HashSet<&str>,
) -> bool {
    newest_joined_version(id, successors, joined).is_some_and(|newest| newest != id)
}

fn newest_joined_version<'a>(
    id: &'a str,
    successors: &HashMap<&'a str, &'a str>,
    joined: &HashSet<&str>,
) -> Option<&'a str> {
    let mut newest = id;
    let mut seen = HashSet::from([id]);
    while let Some(&next) = successors
        .get(newest)
        .filter(|next| joined.contains(**next))
    {
        if !seen.insert(next) {
            return None;
        }
        newest = next;
    }
    Some(newest)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpacePowers {
    pub invite: bool,
    pub add_children: bool,
    pub edit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub avatar_mxc: Option<String>,
    pub member_count: u64,
    pub child_room_ids: Vec<String>,
    pub child_space_ids: Vec<String>,
    pub order: Option<String>,
    pub powers: SpacePowers,
    pub roles: Arc<RoomRoles>,
    pub alert: bool,
    pub mention: bool,
    pub hint: bool,
}
