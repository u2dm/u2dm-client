use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallDump {
    pub card: bool,
    pub card_room_id: String,
    pub card_caller: String,
    pub card_video: bool,
    pub card_quiet: bool,
    #[serde(flatten)]
    pub sounds: SoundsDump,
    pub pill: bool,
    pub pill_people: i32,
    pub pill_video: bool,
    pub pill_faces: Vec<CallPersonDump>,
    pub band: bool,
    pub dock: bool,
    pub speaking: bool,
    pub voice_level: i32,
    pub elapsed: String,
    pub notice: String,
    pub failure: String,
    pub failure_room_id: String,
    pub failure_retry: bool,
    pub card_answerable: bool,
    pub card_refusal: String,
    pub sheet: bool,
    pub sheet_room_id: String,
    pub sheet_offer: String,
    pub sheet_microphone: bool,
    pub sheet_camera: bool,
    pub sheet_leaving: String,
    pub sheet_preview: String,
    pub sheet_preview_feed: String,
    pub sheet_preview_call: String,
    pub sheet_preview_frames: u64,
    pub sheet_tests: bool,
    pub sheet_test_kind: String,
    pub sheet_test_phase: String,
    pub sheet_test_level: i32,
    pub stage: Vec<CallTileDump>,
    pub stage_chosen: bool,
    pub view_chosen: bool,
    pub follows_speaker: bool,
    pub tiles: Vec<CallTileDump>,
    pub compact_self: Vec<CallTileDump>,
    pub media_shown: bool,
    pub window: bool,
    pub window_media_shown: bool,
    pub attached: Vec<String>,
    pub self_view: bool,
    pub share_preview: bool,
    pub share_change_cancelled: i32,
    pub share_count: i32,
    pub first_sharer: String,
    pub offered_share: String,
    pub started_share: String,
    pub started_share_serial: i32,
    pub ended_share: String,
    pub ended_share_serial: i32,
    pub room_news: Vec<String>,
    pub people: Vec<CallPersonDump>,
    pub sheet_people: String,
    pub bridges: String,
    pub sheet_bridges: String,
    pub microphones: Vec<CallDeviceDump>,
    pub speakers: Vec<CallDeviceDump>,
    pub cameras: Vec<CallDeviceDump>,
    pub device_news: String,
    pub device_news_name: String,
    pub device_news_serial: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallPersonDump {
    pub key: String,
    pub name: String,
    pub has_avatar: bool,
    pub you: bool,
    pub devices: i32,
    pub muted: bool,
    pub sharing: bool,
    pub sees_no_video: bool,
    pub exposes_e2ee: bool,
    pub state: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CallDeviceDump {
    pub key: String,
    pub name: String,
    pub status: String,
    pub chosen: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SoundsDump {
    pub ringtone: Option<String>,
    pub chime: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct CallTileDump {
    pub key: String,
    pub member: String,
    pub feed: String,
    pub has_frame: bool,
    pub frame_serial: u64,
    pub frame_width: u32,
    pub frame_height: u32,
    pub source_width: i32,
    pub source_height: i32,
    pub wanted_width: u32,
    pub wanted_height: u32,
    pub own: bool,
    pub has_avatar: bool,
    pub mirrored: bool,
    pub screen: bool,
}
