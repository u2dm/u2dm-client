use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NotificationDto {
    pub serial: u64,
    pub room_id: String,
    pub room_name: String,
    pub kind: String,
    pub sender: Option<String>,
    pub profile: Option<String>,
    pub highlight: bool,
    pub sound: bool,
    pub buttons: Vec<String>,
    pub reply: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SourceDto {
    pub status: String,
    pub event_id: Option<String>,
    pub encryption: Option<String>,
    pub json: Option<String>,
    pub edit_json: Option<String>,
    pub encryption_json: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LinkDto {
    pub serial: i32,
    pub url: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PaginationDto {
    pub generation: i32,
    pub backwards_loading: bool,
    pub older_history: String,
    pub forwards_loading: bool,
    pub new_messages: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PinnedMessageDto {
    pub event_id: String,
    pub kind: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PinnedDto {
    pub room_id: Option<String>,
    pub shown: usize,
    pub messages: Vec<PinnedMessageDto>,
    pub pinned_ids: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LatestReplyDto {
    pub event_id: String,
    pub sender: String,
    pub is_own: bool,
    pub kind: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ThreadDto {
    pub root: String,
    pub replies: u32,
    pub latest: Option<LatestReplyDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ThreadsDto {
    pub room_id: Option<String>,
    pub threads: Vec<ThreadDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UnseenMentionsDto {
    pub room_id: Option<String>,
    pub event_ids: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PackDto {
    pub id: String,
    pub title: String,
    pub untitled: bool,
    pub origin: String,
    pub shortcodes: Vec<String>,
    pub stickers: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PacksDto {
    pub generation: i32,
    pub ready_images: usize,
    pub room_encrypted: bool,
    pub loading: bool,
    pub packs: Vec<PackDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AttachmentDto {
    pub visible: bool,
    pub filename: String,
    pub mimetype: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub kind: String,
    pub duration_ms: Option<u128>,
    pub has_preview: bool,
    pub sending: bool,
    pub error: String,
    pub error_detail: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ViewerDto {
    pub event_id: String,
    pub mxc: String,
    pub kind: String,
    pub title: String,
    pub caption: String,
    pub file: String,
    pub earlier: bool,
    pub later: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageCopyDto {
    pub under_way: bool,
    pub copied: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UnsentDto {
    pub submission: i32,
    pub room_id: String,
    pub thread: Option<String>,
    pub body: String,
    pub reply_to: Option<String>,
    pub edits: Option<String>,
    pub caption: bool,
    pub emotes: Vec<String>,
    pub shorten_by: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NowPlayingDto {
    pub request: u64,
    pub room_id: String,
    pub event_id: String,
    pub sender: String,
    pub profile: String,
    pub kind: String,
    pub title: String,
    pub duration_ms: Option<u128>,
    pub has_waveform: bool,
    pub downloaded: bool,
}
