use std::collections::BTreeMap;

use crate::domain::room_creation::RoomKind;
use crate::domain::room_info::MemberRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    SendMessages,
    React,
    NotifyEveryone,
    DeleteMessages,
    PinMessages,
    JoinCalls,
    Invite,
    Remove,
    Ban,
    AddRooms,
    ChangeDetails,
    ChangeAddresses,
    ChangeAccess,
    ChangeHistory,
    TurnOnEncryption,
    ChangeRoles,
    Upgrade,
}

impl Permission {
    const ALL: [Self; 17] = [
        Self::SendMessages,
        Self::React,
        Self::NotifyEveryone,
        Self::DeleteMessages,
        Self::PinMessages,
        Self::JoinCalls,
        Self::Invite,
        Self::Remove,
        Self::Ban,
        Self::AddRooms,
        Self::ChangeDetails,
        Self::ChangeAddresses,
        Self::ChangeAccess,
        Self::ChangeHistory,
        Self::TurnOnEncryption,
        Self::ChangeRoles,
        Self::Upgrade,
    ];
}

#[derive(Debug, Clone, Copy)]
pub struct PermissionGroups {
    pub messages: &'static [Permission],
    pub members: &'static [Permission],
    pub room: &'static [Permission],
}

impl PermissionGroups {
    const MEMBERS: &'static [Permission] =
        &[Permission::Invite, Permission::Remove, Permission::Ban];
    const OF_ROOMS: Self = Self {
        messages: &[
            Permission::SendMessages,
            Permission::React,
            Permission::NotifyEveryone,
            Permission::DeleteMessages,
            Permission::PinMessages,
            Permission::JoinCalls,
        ],
        members: Self::MEMBERS,
        room: &[
            Permission::ChangeDetails,
            Permission::ChangeAddresses,
            Permission::ChangeAccess,
            Permission::ChangeHistory,
            Permission::TurnOnEncryption,
            Permission::ChangeRoles,
            Permission::Upgrade,
        ],
    };
    const OF_SPACES: Self = Self {
        messages: &[],
        members: Self::MEMBERS,
        room: &[
            Permission::AddRooms,
            Permission::ChangeDetails,
            Permission::ChangeAddresses,
            Permission::ChangeAccess,
            Permission::ChangeRoles,
        ],
    };

    pub const fn of(kind: RoomKind) -> Self {
        match kind {
            RoomKind::Room => Self::OF_ROOMS,
            RoomKind::Space => Self::OF_SPACES,
        }
    }

    pub fn all(self) -> impl Iterator<Item = Permission> {
        let Self {
            messages,
            members,
            room,
        } = self;
        messages.iter().chain(members).chain(room).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionLevel {
    pub least: i64,
    pub most: i64,
}

impl PermissionLevel {
    const OUT_OF_REACH: Self = Self::at(i64::MAX);

    pub const fn at(level: i64) -> Self {
        Self {
            least: level,
            most: level,
        }
    }

    pub fn spanning(levels: impl IntoIterator<Item = i64>) -> Self {
        levels
            .into_iter()
            .map(Self::at)
            .reduce(|all, next| Self {
                least: all.least.min(next.least),
                most: all.most.max(next.most),
            })
            .unwrap_or(Self::OUT_OF_REACH)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permissions(BTreeMap<Permission, PermissionLevel>);

impl Permissions {
    pub fn of(level: impl Fn(Permission) -> PermissionLevel) -> Self {
        Self(
            Permission::ALL
                .into_iter()
                .map(|permission| (permission, level(permission)))
                .collect(),
        )
    }

    pub fn level(&self, permission: Permission) -> PermissionLevel {
        self.0
            .get(&permission)
            .copied()
            .unwrap_or(PermissionLevel::OUT_OF_REACH)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredRole {
    Role(MemberRole),
    Mixed,
    Custom(i64),
}
