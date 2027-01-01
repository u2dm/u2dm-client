use std::collections::BTreeSet;

use crate::domain::room_access::{HistoryReaders, JoinRule, RoomVersion};
use crate::domain::room_addresses::RoomAddresses;
use crate::domain::room_creation::RoomKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoomSetting {
    Name,
    Topic,
    Avatar,
    Banner,
    Access,
    Addresses,
    History,
    Encryption,
    Roles,
}

impl RoomSetting {
    const OF_ROOMS_AND_SPACES: [Self; 7] = [
        Self::Name,
        Self::Topic,
        Self::Avatar,
        Self::Banner,
        Self::Access,
        Self::Addresses,
        Self::Roles,
    ];
    const OF_ROOMS: [Self; 2] = [Self::History, Self::Encryption];

    fn offered_in(kind: RoomKind) -> impl Iterator<Item = Self> {
        let of_rooms = match kind {
            RoomKind::Room => Self::OF_ROOMS.as_slice(),
            RoomKind::Space => &[],
        };
        Self::OF_ROOMS_AND_SPACES
            .into_iter()
            .chain(of_rooms.iter().copied())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditPowers(BTreeSet<RoomSetting>);

impl EditPowers {
    pub fn of(kind: RoomKind, allowed: impl Fn(RoomSetting) -> bool) -> Self {
        Self(
            RoomSetting::offered_in(kind)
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
    pub history: HistoryReaders,
    pub encrypted: bool,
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
