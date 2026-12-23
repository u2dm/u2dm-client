pub mod sheets;

use serde::{Deserialize, Serialize};

use self::sheets::BannerDto;
use crate::view::calls::RoomCallDto;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PollPermissionsDto {
    pub vote: bool,
    pub end: bool,
    pub start: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct MessagePermissionsDto {
    pub send_messages: bool,
    pub react: bool,
    pub send_stickers: bool,
    pub delete_own: bool,
    pub delete_others: bool,
    pub pin: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RoomDto {
    pub id: String,
    pub name: String,
    pub is_direct: bool,
    pub direct_partner: Option<String>,
    pub is_encrypted: bool,
    pub history_visibility: String,
    pub poll_permissions: PollPermissionsDto,
    pub message_permissions: MessagePermissionsDto,
    pub may_invite: bool,
    pub may_join_calls: bool,
    pub call: Option<RoomCallDto>,
    pub member_count: u64,
    pub notifies_besides_mentions: bool,
    pub unread_mentions: u64,
    pub seen_mentions: u64,
    pub has_activity: bool,
    pub muted: bool,
    pub alert: bool,
    pub mention: bool,
    pub hint: bool,
    pub last_activity_ts: u64,
    pub last_message_sender: Option<String>,
    pub last_message_profile: Option<String>,
    pub last_message_body: String,
    pub last_message_is_own: bool,
    pub last_message_edited: bool,
    pub successor: Option<String>,
    pub predecessor: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct SpaceDto {
    pub id: String,
    pub name: String,
    pub member_count: u64,
    pub child_room_ids: Vec<String>,
    pub child_space_ids: Vec<String>,
    pub order: Option<String>,
    pub may_invite: bool,
    pub may_add_children: bool,
    pub may_change_banner: bool,
    pub alert: bool,
    pub mention: bool,
    pub hint: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SpaceHeadingDto {
    pub id: String,
    pub name: String,
    pub member_count: u64,
    pub may_invite: bool,
    pub may_add_children: bool,
    pub may_change_banner: bool,
    pub parent: Option<String>,
    pub depth: usize,
    pub banner: BannerDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SpaceRowDto {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub rooms: usize,
    pub subspaces: usize,
    pub alert: bool,
    pub mention: bool,
    pub hint: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OtherLevelsDto {
    pub behind_alert: bool,
    pub behind_mention: bool,
    pub behind_hint: bool,
    pub unread_room_id: Option<String>,
    pub unread_room_name: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct InviteDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub inviter: Option<String>,
    pub inviter_name: Option<String>,
    pub topic: Option<String>,
    pub has_avatar_mxc: bool,
    pub received_ts: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RemovalDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub is_space: bool,
    pub is_direct: bool,
    pub by: String,
    pub by_name: String,
    pub reason: Option<String>,
    pub has_avatar_mxc: bool,
    pub removed_ts: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct DirectoryDto {
    pub scope: String,
    pub space_id: String,
    pub listed_space: SpaceHeadingDto,
    pub other_levels: OtherLevelsDto,
    pub direct_alert: bool,
    pub direct_mention: bool,
    pub direct_hint: bool,
    pub invites_pending: bool,
    pub attention: usize,
    pub invites: Vec<InviteDto>,
    pub invites_section: String,
    pub removals: Vec<RemovalDto>,
    pub rooms: Vec<RoomDto>,
    pub space_rows: Vec<SpaceRowDto>,
    pub spaces: Vec<SpaceDto>,
}
