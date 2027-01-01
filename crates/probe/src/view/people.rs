use serde::{Deserialize, Serialize};

use crate::view::MessageDto;
use crate::view::rooms::sheets::BannerDto;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TypingDto {
    pub room_id: Option<String>,
    pub typists: Vec<TypistDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TypistDto {
    pub user_id: String,
    pub shown: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PresenceDto {
    pub partner: Option<PartnerPresenceDto>,
    pub person: Option<PersonPresenceDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PartnerPresenceDto {
    pub room_id: String,
    pub user_id: String,
    pub line: String,
    pub minutes: Option<u32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PersonPresenceDto {
    pub user_id: String,
    pub line: String,
    pub minutes: Option<u32>,
    pub status: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MentionsDto {
    pub room_id: Option<String>,
    pub offers_room: bool,
    pub avatars_ready: usize,
    pub rows: Vec<MentionDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MentionDto {
    pub user_id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReadersDto {
    pub status: String,
    pub event_id: Option<String>,
    pub sender: Option<String>,
    pub kind: Option<String>,
    pub total: usize,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
    pub rows: Vec<ReaderDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReaderDto {
    pub user_id: String,
    pub name: String,
    pub role: String,
    pub has_avatar_mxc: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct UserInfoDto {
    pub open: bool,
    pub status: Option<String>,
    pub room_id: Option<String>,
    pub user_id: Option<String>,
    pub name: Option<String>,
    pub has_avatar_mxc: bool,
    pub pronouns: Option<Vec<String>>,
    pub role: Option<String>,
    pub custom_role: Option<i64>,
    pub role_standing: Option<String>,
    pub membership: Option<String>,
    pub identity: String,
    pub is_self: bool,
    pub link: Option<String>,
    pub direct_room: Option<String>,
    pub direct: String,
    pub verify: String,
    pub sessions: Option<Vec<UserDeviceDto>>,
    pub ignored: bool,
    pub ignore_busy: bool,
    pub may_kick: bool,
    pub may_ban: bool,
    pub may_unban: bool,
    pub moderating: String,
    pub avatars_ready: usize,
    pub banner: BannerDto,
    pub banner_busy: bool,
    pub may_change_banner: bool,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UserDeviceDto {
    pub device_id: String,
    pub name: Option<String>,
    pub trust: String,
}
