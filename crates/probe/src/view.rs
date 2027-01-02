pub mod account;
pub mod calls;
pub mod people;
pub mod rooms;
pub mod settings;
pub mod timeline;

use serde::{Deserialize, Serialize};

use crate::view::account::{
    AccountDto, ConnectionDto, EncryptionDto, IdentityAlertDto, KeyringDto, LifecycleDto, LogoutDto,
};
use crate::view::calls::CallDto;
use crate::view::people::{MentionsDto, PresenceDto, ReadersDto, TypingDto, UserInfoDto};
use crate::view::rooms::DirectoryDto;
use crate::view::rooms::sheets::{
    CreateRoomDto, InvitePeopleDto, InviteSheetDto, LeaveSpaceDto, OutsidersDto, RemovalSheetDto,
    RoleMenuDto, RoomEditDto, RoomInfoDto, RoomLogDto, RoomMenuDto, RoomPreviewDto, SpaceIndexDto,
    UpgradeDto, UpgradeInvitesDto,
};
use crate::view::settings::{SendingProfilesDto, SettingsDto, StandbyDto};
use crate::view::timeline::{
    AttachmentDto, ImageCopyDto, LinkDto, NotificationDto, NowPlayingDto, PacksDto, PaginationDto,
    PinnedDto, SourceDto, ThreadsDto, UnseenMentionsDto, UnsentDto, ViewerDto,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ViewDto {
    pub lifecycle: LifecycleDto,
    pub keyring: KeyringDto,
    pub connection: ConnectionDto,
    pub directory: DirectoryDto,
    pub space_index: SpaceIndexDto,
    pub invite: InviteSheetDto,
    pub removal: RemovalSheetDto,
    pub leave_space: LeaveSpaceDto,
    pub room_preview: RoomPreviewDto,
    pub create_room: CreateRoomDto,
    pub invite_people: InvitePeopleDto,
    pub room_info: RoomInfoDto,
    pub room_edit: Option<RoomEditDto>,
    pub outsiders: OutsidersDto,
    pub room_menu: Option<RoomMenuDto>,
    pub user_info: UserInfoDto,
    pub role_menu: Option<RoleMenuDto>,
    pub pagination: PaginationDto,
    pub pinned: PinnedDto,
    pub threads: ThreadsDto,
    pub unseen_mentions: UnseenMentionsDto,
    pub image_packs: PacksDto,
    pub attachment: AttachmentDto,
    pub viewer: Option<ViewerDto>,
    pub image_copy: ImageCopyDto,
    pub audio: Option<NowPlayingDto>,
    pub unsent: Option<UnsentDto>,
    pub identity_alert: IdentityAlertDto,
    pub upgrade: UpgradeDto,
    pub upgrade_invites: UpgradeInvitesDto,
    pub typing: TypingDto,
    pub sending_profiles: SendingProfilesDto,
    pub presence: PresenceDto,
    pub call: CallDto,
    pub notifications: Vec<NotificationDto>,
    pub encryption: EncryptionDto,
    pub account: Option<AccountDto>,
    pub settings: SettingsDto,
    pub standby: StandbyDto,
    pub logout: Option<LogoutDto>,
    pub toast: ToastDto,
    pub message_link: LinkDto,
    pub room_link: LinkDto,
    pub source: SourceDto,
    pub readers: ReadersDto,
    pub mentions: MentionsDto,
    pub room_log: Option<RoomLogDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MessageDto {
    pub kind: String,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ToastDto {
    pub kind: String,
    pub detail: Option<String>,
}
