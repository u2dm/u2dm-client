use std::collections::{HashMap, HashSet};

use crate::domain::room_info::{ADMIN_LEVEL, MODERATOR_LEVEL, MemberRole};
use crate::domain::user_info::{ModerationPowers, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PowerLevel {
    Number(i64),
    Unlimited,
}

impl PowerLevel {
    pub fn role(self) -> MemberRole {
        match self {
            Self::Unlimited => MemberRole::Owner,
            Self::Number(level) => MemberRole::for_level(level),
        }
    }

    pub fn custom(self) -> Option<i64> {
        match self {
            Self::Number(level) if GivenRole::ALL.iter().all(|role| role.level() != level) => {
                Some(level)
            }
            Self::Number(_) | Self::Unlimited => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GivenRole {
    Member,
    Moderator,
    Admin,
}

impl GivenRole {
    pub const ALL: [Self; 3] = [Self::Member, Self::Moderator, Self::Admin];

    pub const fn level(self) -> i64 {
        match self {
            Self::Member => 0,
            Self::Moderator => MODERATOR_LEVEL,
            Self::Admin => ADMIN_LEVEL,
        }
    }
}

impl From<GivenRole> for PowerLevel {
    fn from(role: GivenRole) -> Self {
        Self::Number(role.level())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomRoles {
    pub own: UserId,
    pub owners: HashSet<UserId>,
    pub levels: HashMap<UserId, i64>,
    pub everyone_else: i64,
    pub change_roles: i64,
    pub kick: i64,
    pub ban: i64,
}

impl RoomRoles {
    pub fn level_of(&self, user: &str) -> PowerLevel {
        if self.owners.contains(user) {
            return PowerLevel::Unlimited;
        }
        PowerLevel::Number(self.levels.get(user).copied().unwrap_or(self.everyone_else))
    }

    pub fn stands_out(&self, user: &str) -> bool {
        self.level_of(user) != PowerLevel::Number(self.everyone_else)
    }

    pub fn offers(&self, user: &str, role: GivenRole) -> bool {
        self.may_change_role_of(user)
            && self.may_give(role)
            && self.level_of(user) != PowerLevel::from(role)
    }

    pub fn offers_any(&self, user: &str) -> bool {
        GivenRole::ALL.iter().any(|role| self.offers(user, *role))
    }

    pub fn may_change_roles(&self) -> bool {
        self.you_reach(self.change_roles)
    }

    pub fn may_give(&self, role: GivenRole) -> bool {
        self.you_reach(role.level())
    }

    pub fn may_take_back(&self, role: GivenRole) -> bool {
        self.own_level() > PowerLevel::from(role)
    }

    pub fn holders(&self) -> impl Iterator<Item = &UserId> {
        let named = self
            .levels
            .iter()
            .filter(|(_, level)| **level >= MODERATOR_LEVEL)
            .map(|(user, _)| user);
        self.owners.iter().chain(named)
    }

    pub fn moderation_of(&self, user: &str) -> ModerationPowers {
        let outranked = self.own_level() > self.level_of(user);
        let kick = outranked && self.you_reach(self.kick);
        let ban = outranked && self.you_reach(self.ban);
        ModerationPowers {
            kick,
            ban,
            unban: kick && ban,
        }
    }

    fn own_level(&self) -> PowerLevel {
        self.level_of(&self.own)
    }

    fn you_reach(&self, level: i64) -> bool {
        self.own_level() >= PowerLevel::Number(level)
    }

    fn may_change_role_of(&self, user: &str) -> bool {
        let outranked = match self.levels.get(user) {
            Some(level) => self.own_level() > PowerLevel::Number(*level),
            None => true,
        };
        self.may_change_roles() && !self.owners.contains(user) && (*user == *self.own || outranked)
    }
}
