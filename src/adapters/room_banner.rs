use ruma::MxcUri;
use serde_json::Value;

use crate::domain::room_banner::RoomBanner;

pub const UNSTABLE_BANNER_TYPE: &str = "page.codeberg.everypizza.room.banner";
pub const STABLE_BANNER_TYPE: &str = "m.room.banner";
pub const BANNER_STATE_KEY: &str = "";
pub const URL_FIELD: &str = "url";
pub const INFO_FIELD: &str = "info";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerType {
    Unstable,
    Stable,
}

impl BannerType {
    pub fn of(event_type: &str) -> Option<Self> {
        match event_type {
            UNSTABLE_BANNER_TYPE => Some(Self::Unstable),
            STABLE_BANNER_TYPE => Some(Self::Stable),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Unstable => UNSTABLE_BANNER_TYPE,
            Self::Stable => STABLE_BANNER_TYPE,
        }
    }
}

pub fn banner_in(content: Option<&Value>) -> Option<RoomBanner> {
    let url = content?.get(URL_FIELD)?.as_str()?;
    <&MxcUri>::from(url).is_valid().then(|| RoomBanner {
        mxc: url.to_owned(),
    })
}
