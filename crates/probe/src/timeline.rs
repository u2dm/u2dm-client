pub mod call;
pub mod row;

use serde::{Deserialize, Serialize};

use crate::timeline::call::CallDump;
use crate::timeline::row::TimelineRowDump;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AudioDump {
    pub state: String,
    pub output: String,
    pub event_id: String,
    pub room_id: String,
    pub kind: String,
    pub sender: String,
    pub title: String,
    pub position_ms: i32,
    pub duration_ms: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ViewerDump {
    pub visible: bool,
    pub event_id: String,
    pub kind: String,
    pub title: String,
    pub sent_at: String,
    pub caption: String,
    pub failure: String,
    pub shows: String,
    pub source_width: i32,
    pub source_height: i32,
    pub full_screen: bool,
    pub earlier: bool,
    pub later: bool,
    pub playing: bool,
    pub muted: bool,
    pub position_ms: i32,
    pub duration_ms: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PinnedDump {
    pub count: i32,
    pub index: i32,
    pub event_id: String,
    pub kind: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PlaceDump {
    pub event_id: String,
    pub offset: i32,
    pub at_end: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PollPermissionsDump {
    pub vote: bool,
    pub end: bool,
    pub start: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct MessagePermissionsDump {
    pub send_messages: bool,
    pub react: bool,
    pub send_stickers: bool,
    pub delete_own: bool,
    pub delete_others: bool,
    pub pin: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomMenuDump {
    pub key: String,
    pub room_id: String,
    pub shown: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomLogDump {
    pub visible: bool,
    pub room_id: String,
    pub name: String,
    pub rows: usize,
    pub dropped: i32,
    pub lines_landed: i32,
    pub newest: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct WindowDump {
    pub visible: bool,
    pub focused: bool,
    pub active: bool,
    pub tray: TrayDump,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TrayDump {
    pub shown: bool,
    pub needs_attention: bool,
    pub tooltip: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TimelineDump {
    pub window: WindowDump,
    pub selected_room_id: String,
    pub selected_room_name: String,
    pub selected_room_encrypted: bool,
    pub selected_room_readable_by_anyone: bool,
    pub poll_permissions: PollPermissionsDump,
    pub message_permissions: MessagePermissionsDump,
    pub conversation: String,
    pub thread_root: String,
    pub status: String,
    pub generation: i32,
    pub timeline_token: i32,
    pub prepend_token: i32,
    pub anchor_index: i32,
    pub anchor_offset: i32,
    pub place: PlaceDump,
    pub focus_event_id: String,
    pub unseen_mentions: i32,
    pub pinned: PinnedDump,
    pub rows: Vec<TimelineRowDump>,
    pub playing_animations: usize,
    pub audio: AudioDump,
    pub viewer: ViewerDump,
    pub room_menu: RoomMenuDump,
    pub room_log: RoomLogDump,
    pub call: CallDump,
    pub title: String,
}
