pub mod sheet;

use serde::{Deserialize, Serialize};

use crate::view::calls::sheet::{CallOfferDto, CallSheetDto};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallDto {
    pub ring: Option<RingDto>,
    pub here: Option<CallHereDto>,
    pub offer: Option<CallOfferDto>,
    pub sheet: Option<CallSheetDto>,
    pub active: Option<ActiveCallDto>,
    pub voice: Option<u8>,
    pub failed: Option<FailedCallDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FailedCallDto {
    pub room_id: String,
    pub room_name: String,
    pub failure: String,
    pub retry: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallNoticeDto {
    pub kind: String,
    pub who: Option<String>,
    pub others: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ActiveCallDto {
    pub call: u64,
    pub room_id: String,
    pub room_alert: bool,
    pub room_mention: bool,
    pub room_hint: bool,
    pub phase: String,
    pub live: bool,
    pub encrypted: bool,
    pub video: bool,
    pub microphone: String,
    pub microphone_level: Option<u8>,
    pub camera: String,
    pub screen: String,
    pub screen_refusal: Option<String>,
    pub hand: String,
    pub hands_raised: usize,
    pub hand_news: Option<ShareNewsDto>,
    pub reaction: String,
    pub reaction_news: Option<ReactionNewsDto>,
    pub share_preview: bool,
    pub share_change_cancelled: u64,
    pub notice: Option<CallNoticeDto>,
    pub stage: Option<CallTileDto>,
    pub stage_chosen: bool,
    pub view_chosen: bool,
    pub tiles: Vec<CallTileDto>,
    pub compact_self: Option<CallTileDto>,
    pub self_view: bool,
    pub follows_speaker: bool,
    pub faces_ready: u64,
    pub shares: Vec<String>,
    pub offered_share: Option<String>,
    pub started_share: Option<ShareNewsDto>,
    pub ended_share: Option<ShareNewsDto>,
    pub people: Vec<CallPersonDto>,
    pub people_news: Option<PeopleNewsDto>,
    pub devices: CallDevicesDto,
    pub connection: Option<Vec<ServerDetailsDto>>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ServerDetailsDto {
    pub host: String,
    pub publishing: bool,
    pub state: String,
    pub sent_kbps: Option<u32>,
    pub received_kbps: Option<u32>,
    pub loss_permille: Option<u16>,
    pub round_trip_ms: Option<u32>,
    pub sent_video: Vec<String>,
    pub received_video: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallPersonDto {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub you: bool,
    pub devices: usize,
    pub muted: bool,
    pub muted_for_you: bool,
    pub hand: Option<usize>,
    pub reaction: Option<ReactionDto>,
    pub sharing: bool,
    pub sees_no_video: bool,
    pub exposes_e2ee: bool,
    pub state: String,
    pub tile: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallDevicesDto {
    pub microphones: Vec<DeviceOptionDto>,
    pub speakers: Vec<DeviceOptionDto>,
    pub cameras: Vec<DeviceOptionDto>,
    pub news: Option<DeviceNewsDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DeviceOptionDto {
    pub key: Option<String>,
    pub name: String,
    pub status: String,
    pub chosen: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DeviceNewsDto {
    pub serial: u64,
    pub kind: String,
    pub name: String,
    pub trouble: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ShareNewsDto {
    pub serial: u64,
    pub who: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PeopleNewsDto {
    pub serial: u64,
    pub change: String,
    pub joined: Vec<String>,
    pub left: Vec<String>,
    pub sounds: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReactionDto {
    pub emoji: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReactionNewsDto {
    pub serial: u64,
    pub who: String,
    pub emoji: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallTileDto {
    pub key: String,
    pub member: String,
    pub name: String,
    pub device: u8,
    pub avatar: Option<String>,
    pub own: bool,
    pub kind: String,
    pub state: String,
    pub muted: bool,
    pub muted_for_you: bool,
    pub speaking: bool,
    pub hand: Option<usize>,
    pub reaction: Option<ReactionDto>,
    pub video: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RingDto {
    pub serial: u64,
    pub room_id: String,
    pub room_name: String,
    pub direct: bool,
    pub caller: String,
    pub caller_id: String,
    pub video: bool,
    pub quiet: bool,
    pub sounds: bool,
    pub desktop: bool,
    pub answerable: bool,
    pub refusal: Option<String>,
    pub devices: Option<CallDevicesDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallHereDto {
    pub room_id: String,
    pub people: usize,
    pub faces: Vec<CallFaceDto>,
    pub faces_ready: u64,
    pub video: bool,
    pub joined_by_you: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallFaceDto {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub you: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomCallDto {
    pub participants: Vec<CallParticipantDto>,
    pub intent: Option<String>,
    pub expires_in_s: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallParticipantDto {
    pub user_id: String,
    pub device_id: String,
    pub name: String,
}
