use std::collections::BTreeSet;

use crate::domain::room_access::{JoinRule, RoomVersion};
use crate::domain::room_addresses::RoomAddresses;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoomSetting {
    Name,
    Topic,
    Avatar,
    Banner,
    Access,
    Addresses,
}

impl RoomSetting {
    const ALL: [Self; 6] = [
        Self::Name,
        Self::Topic,
        Self::Avatar,
        Self::Banner,
        Self::Access,
        Self::Addresses,
    ];
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditPowers(BTreeSet<RoomSetting>);

impl EditPowers {
    pub fn of(allowed: impl Fn(RoomSetting) -> bool) -> Self {
        Self(
            RoomSetting::ALL
                .into_iter()
                .filter(|setting| allowed(*setting))
                .collect(),
        )
    }

    pub fn allow(&self, setting: RoomSetting) -> bool {
        self.0.contains(&setting)
    }

    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomSettings {
    pub name: String,
    pub topic: String,
    pub avatar_mxc: Option<String>,
    pub join_rule: JoinRule,
    pub addresses: RoomAddresses,
    pub version: RoomVersion,
    pub powers: EditPowers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomPicture {
    Avatar,
    Banner,
}

impl RoomPicture {
    pub const fn setting(self) -> RoomSetting {
        match self {
            Self::Avatar => RoomSetting::Avatar,
            Self::Banner => RoomSetting::Banner,
        }
    }
}
