use std::cmp::Reverse;

use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::room_info::MemberQuery;
use crate::domain::user_info::{RoomMembership, UserId, UserProfile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutsiderKind {
    Asking,
    Banned,
}

impl OutsiderKind {
    pub const fn membership(self) -> RoomMembership {
        match self {
            Self::Asking => RoomMembership::Knocking,
            Self::Banned => RoomMembership::Banned,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outsider {
    pub user_id: UserId,
    pub name: MemberName,
    pub avatar_mxc: Option<String>,
    pub event_id: String,
    pub since_ms: u64,
    pub by: NamedUser,
    pub reason: Option<String>,
}

impl Outsider {
    pub fn shown(&self) -> String {
        self.name.shown(&self.user_id)
    }

    pub fn matches(&self, query: &MemberQuery) -> bool {
        query.finds(&self.user_id, &self.name)
    }

    pub fn complete(&self, kind: OutsiderKind, profile: &mut UserProfile) {
        profile.membership = kind.membership();
        if profile.name == MemberName::Unset {
            profile.name = self.name.clone();
        }
        if profile.avatar_mxc.is_none() {
            profile.avatar_mxc.clone_from(&self.avatar_mxc);
        }
    }
}

pub fn put_in_order(kind: OutsiderKind, outsiders: &mut [Outsider]) {
    match kind {
        OutsiderKind::Asking => {
            outsiders.sort_by_cached_key(|person| (person.since_ms, person.user_id.to_string()));
        }
        OutsiderKind::Banned => {
            outsiders.sort_by_cached_key(|person| {
                (Reverse(person.since_ms), person.user_id.to_string())
            });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Accept,
    Decline,
    Unban,
}

impl Decision {
    pub const ALL: [Self; 3] = [Self::Accept, Self::Decline, Self::Unban];

    pub const fn about(self) -> OutsiderKind {
        match self {
            Self::Accept | Self::Decline => OutsiderKind::Asking,
            Self::Unban => OutsiderKind::Banned,
        }
    }
}
