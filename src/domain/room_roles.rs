use std::collections::{HashMap, HashSet};

use crate::domain::outsiders::Decision;
use crate::domain::room_info::{ADMIN_LEVEL, MODERATOR_LEVEL, MemberRole};
use crate::domain::room_permissions::{Permission, PermissionLevel, Permissions, RequiredRole};
use crate::domain::user_info::{ModerationPowers, UserId};

pub const OWNERS_ONLY_LEVEL: i64 = 150;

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
    pub permissions: Permissions,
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
        self.you_have(Permission::ChangeRoles)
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

    pub fn lets_manage(&self, level: PowerLevel) -> bool {
        level >= PowerLevel::Number(self.permissions.level(Permission::ChangeRoles).most)
    }

    pub fn everyone_manages(&self) -> bool {
        self.lets_manage(PowerLevel::Number(self.everyone_else))
    }

    pub fn you_are_an_admin(&self) -> bool {
        self.own_level().role() >= MemberRole::Admin
    }

    pub fn others_who_manage(&self) -> impl Iterator<Item = &UserId> {
        self.owners
            .iter()
            .chain(self.levels.keys())
            .filter(|user| **user != self.own)
            .filter(|user| {
                let level = self.level_of(user);
                level.role() >= MemberRole::Admin || self.lets_manage(level)
            })
    }

    pub fn moderation_of(&self, user: &str) -> ModerationPowers {
        let outranked = self.own_level() > self.level_of(user);
        let kick = outranked && self.you_have(Permission::Remove);
        let ban = outranked && self.you_have(Permission::Ban);
        ModerationPowers {
            kick,
            ban,
            unban: kick && ban,
        }
    }

    pub fn may_answer_requests(&self) -> bool {
        self.you_have(Permission::Invite) || self.you_have(Permission::Remove)
    }

    pub fn may_upgrade(&self) -> bool {
        self.you_have(Permission::Upgrade)
    }

    pub fn may_unban(&self) -> bool {
        self.you_have(Permission::Remove) && self.you_have(Permission::Ban)
    }

    pub fn may_decide(&self, user: &str, decision: Decision) -> bool {
        match decision {
            Decision::Accept => self.you_have(Permission::Invite),
            Decision::Decline => self.moderation_of(user).kick,
            Decision::Unban => self.moderation_of(user).unban,
        }
    }

    pub fn ranks_everyone_like(&self, other: &Self) -> bool {
        self.owners == other.owners
            && self.levels == other.levels
            && self.everyone_else == other.everyone_else
    }

    pub fn required(&self, permission: Permission) -> RequiredRole {
        let PermissionLevel { least, most } = self.permissions.level(permission);
        let required = self.lowest_role_reaching(most);
        if self.lowest_role_reaching(least) == required {
            required
        } else {
            RequiredRole::Mixed
        }
    }

    pub fn level_requiring(&self, role: MemberRole) -> i64 {
        match role {
            MemberRole::Member => GivenRole::Member.level().min(self.everyone_else),
            MemberRole::Moderator => MODERATOR_LEVEL,
            MemberRole::Admin => ADMIN_LEVEL,
            MemberRole::Owner => OWNERS_ONLY_LEVEL,
        }
    }

    pub fn roles_to_require(&self) -> impl Iterator<Item = MemberRole> {
        let owner = (!self.owners.is_empty()).then_some(MemberRole::Owner);
        [MemberRole::Member, MemberRole::Moderator, MemberRole::Admin]
            .into_iter()
            .chain(owner)
            .take_while(|role| self.you_reach(self.level_requiring(*role)))
    }

    pub fn may_require(&self, permission: Permission, role: MemberRole) -> bool {
        self.may_change_roles()
            && self.you_have(permission)
            && self.roles_to_require().any(|offered| offered == role)
    }

    pub fn offers_to_require(&self, permission: Permission, role: MemberRole) -> bool {
        self.may_require(permission, role) && self.required(permission) != RequiredRole::Role(role)
    }

    pub fn offers_another_role_for(&self, permission: Permission) -> bool {
        self.roles_to_require()
            .any(|role| self.offers_to_require(permission, role))
    }

    fn lowest_role_reaching(&self, level: i64) -> RequiredRole {
        if level <= self.everyone_else {
            RequiredRole::Role(MemberRole::Member)
        } else if level <= MODERATOR_LEVEL {
            RequiredRole::Role(MemberRole::Moderator)
        } else if level <= ADMIN_LEVEL {
            RequiredRole::Role(MemberRole::Admin)
        } else if self.owners.is_empty() {
            RequiredRole::Custom(level)
        } else {
            RequiredRole::Role(MemberRole::Owner)
        }
    }

    fn own_level(&self) -> PowerLevel {
        self.level_of(&self.own)
    }

    fn you_have(&self, permission: Permission) -> bool {
        self.you_reach(self.permissions.level(permission).most)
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
