use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoomSetting {
    Name,
    Topic,
    Avatar,
    Banner,
}

impl RoomSetting {
    const ALL: [Self; 4] = [Self::Name, Self::Topic, Self::Avatar, Self::Banner];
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
