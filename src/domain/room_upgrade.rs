use crate::domain::room::RoomId;

const FIRST_VERSION_WITH_OWNERS: u32 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionUpgrade {
    pub version: String,
    pub makes_you_the_only_owner: bool,
}

impl VersionUpgrade {
    pub fn between(present: &str, default: &str) -> Option<Self> {
        let from = numbered(present)?;
        let to = numbered(default)?;
        (to > from).then(|| Self {
            version: default.to_owned(),
            makes_you_the_only_owner: from < FIRST_VERSION_WITH_OWNERS
                && to >= FIRST_VERSION_WITH_OWNERS,
        })
    }
}

fn numbered(version: &str) -> Option<u32> {
    version.parse().ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradedRoom {
    pub room_id: RoomId,
    pub added_to: Vec<RoomId>,
    pub not_added_to: Vec<RoomId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeFailure {
    Refused,
    RateLimited,
    Failed,
}

pub type UpgradeResult = Result<UpgradedRoom, UpgradeFailure>;
