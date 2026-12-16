use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SettingsDto {
    pub values: SettingsValuesDto,
    pub unsaved: bool,
    pub dialog: Option<SettingsDialogDto>,
    pub media_cleared: u64,
    pub rules: RulesDto,
    pub ignored: IgnoredDto,
    pub profiles: ProfilesDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ProfilesDto {
    pub known: bool,
    pub failed: String,
    pub picked: Option<String>,
    pub picking: bool,
    pub rows: Vec<ProfileRowDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ProfileRowDto {
    pub id: String,
    pub name: Option<String>,
    pub avatar: String,
    pub triggers: Vec<TriggerDto>,
    pub by_default: bool,
    pub busy: bool,
    pub room_only: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SendingProfilesDto {
    pub room_id: Option<String>,
    pub known: bool,
    pub default: Option<String>,
    pub overrides: bool,
    pub rows: Vec<ProfileRowDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TriggerDto {
    pub prefix: String,
    pub suffix: String,
    pub keep: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StandbyDto {
    pub without_window: String,
    pub offered: bool,
    pub denied: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IgnoredDto {
    pub known: bool,
    pub failed: Option<String>,
    pub people: Vec<IgnoredPersonDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IgnoredPersonDto {
    pub user_id: String,
    pub name: Option<String>,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RulesDto {
    pub known: bool,
    pub failed: bool,
    pub account: String,
    pub direct: String,
    pub group: String,
    pub keywords: Vec<KeywordDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KeywordDto {
    pub keyword: String,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct SettingsValuesDto {
    pub theme: String,
    pub motion: String,
    pub clock: String,
    pub send_key: String,
    pub receipts: String,
    pub typing_notices: bool,
    pub share_presence: bool,
    pub joins_and_leaves: bool,
    pub profile_changes: bool,
    pub quick_reactions: Vec<String>,
    pub one_click: usize,
    pub skin_tone: u8,
    pub desktop_notifications: bool,
    pub hide_message_text: bool,
    pub notification_sound: bool,
    pub ringtone: bool,
    pub join_leave_sounds: bool,
    pub remember_devices: bool,
    pub camera_on_join: bool,
    pub call_layout: String,
    pub follow_speaker: bool,
    pub remembered_devices: RememberedDevicesDto,
    pub auto_load_media: bool,
    pub play_animations: bool,
    pub voice_in_a_row: bool,
    pub keep_running: bool,
    pub start_at_login: bool,
    pub shortcuts: Vec<ShortcutDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ShortcutDto {
    pub command: String,
    pub keys: String,
    pub on: bool,
    pub custom: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RememberedDevicesDto {
    pub microphone: Option<String>,
    pub speaker: Option<String>,
    pub camera: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SettingsDialogDto {
    pub page: String,
    pub listing: bool,
    pub layout: String,
    pub storage: StorageDto,
    pub clear_failed: bool,
    pub start_problem: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StorageDto {
    pub state: String,
    pub clearable_bytes: Option<u64>,
    pub kept_bytes: Option<u64>,
}
