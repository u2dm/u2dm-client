use serde::{Deserialize, Serialize};

use crate::view::MessageDto;
use crate::view::rooms::{InviteDto, RemovalDto};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CreateRoomDto {
    pub status: String,
    pub kind: String,
    pub parent: Option<String>,
    pub server: String,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct InvitePeopleDto {
    pub open: bool,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub is_space: bool,
    pub search: String,
    pub limited: bool,
    pub sending: bool,
    pub error: MessageDto,
    pub avatars_ready: usize,
    pub results: Vec<InviteeDto>,
    pub picked: Vec<InviteeDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct InviteeDto {
    pub user_id: String,
    pub shown: String,
    pub has_avatar_mxc: bool,
    pub membership: String,
    pub state: String,
    pub failure: Option<MessageDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UpgradeDto {
    pub room_id: Option<String>,
    pub successor: String,
    pub successor_id: Option<String>,
    pub predecessor: String,
    pub predecessor_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct UpgradeInvitesDto {
    pub room_id: Option<String>,
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub uninvited: usize,
    pub names: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomLogDto {
    pub room_id: String,
    pub name: String,
    pub lines: usize,
    pub dropped: u64,
    pub lines_landed: i32,
    pub newest: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RoomMenuDto {
    pub room_id: String,
    pub name: String,
    pub is_space: bool,
    pub unread: bool,
    pub notify: String,
    pub notify_busy: bool,
    pub leaving: bool,
    pub may_invite: bool,
    pub may_edit: bool,
    pub may_add_children: bool,
    pub has_call: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomPreviewDto {
    pub status: String,
    pub address: Option<String>,
    pub entry: bool,
    pub access: String,
    pub room: Option<PreviewedRoomDto>,
    pub opens_event: bool,
    pub error: MessageDto,
    pub avatars_ready: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PreviewedRoomDto {
    pub room_id: String,
    pub name: String,
    pub alias: Option<String>,
    pub topic: Option<String>,
    pub members: u64,
    pub is_space: bool,
    pub join_rule: Option<String>,
    pub membership: String,
    pub has_avatar_mxc: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct InviteSheetDto {
    pub open: bool,
    pub invite: Option<InviteDto>,
    pub answer: String,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RemovalSheetDto {
    pub open: bool,
    pub removal: Option<RemovalDto>,
    pub forgetting: bool,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LeaveSpaceDto {
    pub open: bool,
    pub space_id: Option<String>,
    pub name: Option<String>,
    pub rooms: usize,
    pub spaces: usize,
    pub standing: Option<String>,
    pub leaving: bool,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SpaceIndexDto {
    pub status: String,
    pub space_name: String,
    pub parent: Option<String>,
    pub avatars_ready: usize,
    pub pages_landed: i32,
    pub rows: Vec<SpaceChildDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SpaceChildDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub children: Option<u64>,
    pub members: u64,
    pub join_rule: String,
    pub via: Vec<String>,
    pub has_avatar_mxc: bool,
    pub access: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BannerDto {
    pub state: String,
    pub mxc: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RoomInfoDto {
    pub open: bool,
    pub placement: String,
    pub room_id: Option<String>,
    pub name: Option<String>,
    pub member_count: Option<u64>,
    pub is_direct: bool,
    pub topic: Option<String>,
    pub topic_html: Option<String>,
    pub alias: Option<String>,
    pub joined_at: Option<u64>,
    pub link: Option<String>,
    pub notify: String,
    pub notify_busy: bool,
    pub leaving: bool,
    pub may_invite: bool,
    pub may_edit: bool,
    pub readable_by_anyone: bool,
    pub banner: BannerDto,
    pub roster: String,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
    pub error: MessageDto,
    pub rows: Vec<MemberRowDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomEditDto {
    pub room_id: String,
    pub is_space: bool,
    pub shown_name: String,
    pub name: String,
    pub topic: String,
    pub may_change: Vec<String>,
    pub avatar: EditedPictureDto,
    pub banner: EditedPictureDto,
    pub picking: Option<String>,
    pub saving: bool,
    pub errors: Vec<MessageDto>,
    pub page: String,
    pub page_error: MessageDto,
    pub access: AccessFormDto,
    pub addresses: AddressFormDto,
    pub history: HistoryFormDto,
    pub encryption: String,
    pub version: VersionFormDto,
    pub roles: RolesFormDto,
    pub permissions: PermissionsFormDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VersionFormDto {
    pub present: String,
    pub default: Option<String>,
    pub upgrade: String,
    pub makes_you_the_only_owner: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RolesFormDto {
    pub may_change: bool,
    pub holders: usize,
    pub status: String,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
    pub rows: Vec<RoleRowDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoleRowDto {
    pub section: String,
    pub user_id: Option<String>,
    pub name: Option<String>,
    pub role: Option<String>,
    pub custom_role: Option<i64>,
    pub standing: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PermissionsFormDto {
    pub offers: Vec<String>,
    pub rows: Vec<PermissionRowDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PermissionRowDto {
    pub permission: String,
    pub role: Option<String>,
    pub custom: Option<i64>,
    pub standing: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OutsidersDto {
    pub room: OutsiderListDto,
    pub asking: Vec<String>,
    pub room_error: MessageDto,
    pub space: OutsiderListDto,
    pub banned: OutsiderListDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OutsiderListDto {
    pub status: String,
    pub total: usize,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
    pub may_decide: bool,
    pub rows: Vec<OutsiderDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OutsiderDto {
    pub user_id: String,
    pub name: String,
    pub reason: Option<String>,
    pub by: String,
    pub by_you: bool,
    pub offers: Vec<String>,
    pub pending: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoleMenuDto {
    pub room_id: String,
    pub is_space: bool,
    pub user_id: String,
    pub name: String,
    pub offers: Vec<String>,
    pub only_admin: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct HistoryFormDto {
    pub readers: String,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct AccessFormDto {
    pub policy: String,
    pub version: String,
    pub admits_spaces: bool,
    pub admits_requests: bool,
    pub admits_requests_beside_spaces: bool,
    pub others_ask: Option<bool>,
    pub busy: bool,
    pub spaces: Vec<AdmittedSpaceDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AdmittedSpaceDto {
    pub id: String,
    pub name: Option<String>,
    pub admitted: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AddressFormDto {
    pub published: usize,
    pub status: String,
    pub rows: Vec<AddressRowDto>,
    pub busy: bool,
    pub adding: bool,
    pub added: i32,
    pub listing: ListingDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ListingDto {
    pub listed: bool,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AddressRowDto {
    pub alias: String,
    pub standing: String,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EditedPictureDto {
    pub state: String,
    pub mxc: Option<String>,
    pub file: Option<String>,
    pub removable: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MemberRowDto {
    pub kind: String,
    pub user_id: Option<String>,
    pub name: Option<String>,
    pub role: Option<String>,
    pub invited: bool,
    pub has_avatar_mxc: bool,
}
