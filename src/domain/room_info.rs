use std::cmp::Reverse;
use std::sync::Arc;

use crate::domain::member_name::MemberName;
use crate::domain::message::RichText;
use crate::domain::user_info::localpart;

pub const ADMIN_LEVEL: i64 = 100;
pub const MODERATOR_LEVEL: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemberRole {
    Member,
    Moderator,
    Admin,
    Owner,
}

impl MemberRole {
    pub fn for_level(level: i64) -> Self {
        if level >= ADMIN_LEVEL {
            Self::Admin
        } else if level >= MODERATOR_LEVEL {
            Self::Moderator
        } else {
            Self::Member
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RosterSection {
    Joined,
    Absent,
    Invited,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterMember {
    pub user_id: String,
    pub name: MemberName,
    pub avatar_mxc: Option<String>,
    pub role: MemberRole,
    pub section: RosterSection,
}

fn sort_name<'a>(name: &'a MemberName, user_id: &'a str) -> &'a str {
    name.set().unwrap_or_else(|| localpart(user_id))
}

impl RosterMember {
    pub fn sort_name(&self) -> &str {
        sort_name(&self.name, &self.user_id)
    }

    pub fn matches(&self, query: &MemberQuery) -> bool {
        query.finds(&self.user_id, &self.name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemberQuery(String);

impl MemberQuery {
    pub fn new(raw: &str) -> Self {
        Self(raw.trim().to_lowercase())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn finds(&self, user_id: &str, name: &MemberName) -> bool {
        self.is_empty()
            || user_id.to_lowercase().contains(&self.0)
            || name
                .set()
                .is_some_and(|name| name.to_lowercase().contains(&self.0))
    }
}

type RosterPlace = (bool, Reverse<MemberRole>, String, String);

fn place_among(member: &RosterMember, role: MemberRole) -> RosterPlace {
    (
        member.section == RosterSection::Invited,
        Reverse(role),
        member.sort_name().to_lowercase(),
        member.user_id.clone(),
    )
}

pub fn sort_roster(members: &mut [RosterMember]) {
    members.sort_by_cached_key(|member| place_among(member, member.role));
}

pub fn sort_roster_by_role(
    members: &mut [Arc<RosterMember>],
    role_of: impl Fn(&RosterMember) -> MemberRole,
) {
    members.sort_by_cached_key(|member| place_among(member, role_of(member)));
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub user_id: String,
    pub name: MemberName,
    pub avatar_mxc: Option<String>,
    pub role: MemberRole,
}

impl Reader {
    pub fn unknown(user_id: String) -> Self {
        Self {
            user_id,
            name: MemberName::Unset,
            avatar_mxc: None,
            role: MemberRole::Member,
        }
    }
}

pub fn sort_readers(readers: &mut [Reader]) {
    readers.sort_by_cached_key(|reader| {
        (
            sort_name(&reader.name, &reader.user_id).to_lowercase(),
            reader.user_id.clone(),
        )
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomAbout {
    pub joined_at: Option<u64>,
    pub link: String,
    pub topic: Option<RichText>,
}
