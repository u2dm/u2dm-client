use std::path::PathBuf;
use std::sync::Arc;

use crate::commands::messages::UserMessage;
use crate::domain::banner::Banner;
use crate::domain::departure::{AdminStanding, Removal, RemovalList};
use crate::domain::invite::{Invite, InviteList};
use crate::domain::invite_people::Person;
use crate::domain::room::{NotifyMode, RoomId, RoomList, Space, UnreadFlags};
use crate::domain::room_access::{HistoryReaders, JoinPolicy};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{RoomPicture, RoomSettings};
use crate::domain::room_info::{MemberRole, RoomAbout, RosterMember};
use crate::domain::room_permissions::{Permission, PermissionGroups, RequiredRole};
use crate::domain::room_preview::RoomPreview;
use crate::domain::room_roles::{GivenRole, PowerLevel, RoomRoles};
use crate::domain::room_upgrade::VersionUpgrade;
use crate::domain::space_index::SpaceChild;
use crate::domain::user_info::{Moderation, UserDevice, UserId, UserProfile};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RoomScope {
    #[default]
    All,
    Direct,
    Space,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum InvitesSection {
    #[default]
    Folded,
    Unfolded,
    Matches,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SpaceHeading {
    pub id: String,
    pub name: String,
    pub member_count: u64,
    pub may_invite: bool,
    pub may_add_children: bool,
    pub parent: Option<String>,
    pub depth: usize,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SpaceRow {
    pub id: String,
    pub name: String,
    pub avatar_mxc: Option<String>,
    pub parent: Option<String>,
    pub rooms: usize,
    pub subspaces: usize,
    pub flags: UnreadFlags,
}

#[derive(Clone, PartialEq, Eq)]
pub struct UnreadRoom {
    pub id: RoomId,
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct OtherLevels {
    pub behind: UnreadFlags,
    pub unread_room: Option<UnreadRoom>,
}

#[derive(Clone, Default)]
pub struct DirectoryView {
    pub rooms: RoomList,
    pub invites: InviteList,
    pub invites_section: InvitesSection,
    pub removals: RemovalList,
    pub space_rows: Arc<[SpaceRow]>,
    pub spaces: Arc<[Space]>,
    pub scope: RoomScope,
    pub space_id: String,
    pub listed_space: SpaceHeading,
    pub other_levels: OtherLevels,
    pub direct_flags: UnreadFlags,
    pub invites_pending: bool,
    pub attention: usize,
}

impl DirectoryView {
    pub fn lists_level_of(&self, other: &Self) -> bool {
        self.scope == other.scope && self.listed_space.id == other.listed_space.id
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum CreateRoomStatus {
    #[default]
    Closed,
    Editing,
    Creating,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct CreateRoomView {
    pub status: CreateRoomStatus,
    pub kind: RoomKind,
    pub parent_name: String,
    pub server_name: String,
    pub error: UserMessage,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum PeopleSearchStatus {
    #[default]
    Idle,
    Searching,
    Ready,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InviteeState {
    Available,
    Picked,
    Joined,
    Invited,
    Banned,
    Sending,
    Failed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct InviteeRow {
    pub person: Arc<Person>,
    pub state: InviteeState,
    pub failure: UserMessage,
}

#[derive(Clone, PartialEq, Eq)]
pub struct InviteTarget {
    pub room_id: RoomId,
    pub name: String,
    pub space: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct InvitePeopleView {
    pub target: Option<InviteTarget>,
    pub search: PeopleSearchStatus,
    pub results: Arc<[InviteeRow]>,
    pub picked: Arc<[InviteeRow]>,
    pub limited: bool,
    pub sending: bool,
    pub error: UserMessage,
    pub avatars_ready: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum PendingAnswer {
    #[default]
    None,
    Accept,
    Decline,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct InviteView {
    pub invite: Option<Arc<Invite>>,
    pub answer: PendingAnswer,
    pub error: UserMessage,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct RemovalView {
    pub removal: Option<Arc<Removal>>,
    pub forgetting: bool,
    pub error: UserMessage,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SpaceToLeave {
    pub id: RoomId,
    pub name: String,
    pub rooms: usize,
    pub spaces: usize,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct LeaveSpaceView {
    pub space: Option<SpaceToLeave>,
    pub standing: Option<AdminStanding>,
    pub leaving: bool,
    pub error: UserMessage,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub enum RoomPreviewSheet {
    #[default]
    Closed,
    Idle,
    Loading,
    Loaded(ShownPreview),
    Missing,
    Unavailable,
    Failed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ShownPreview {
    pub room: Arc<RoomPreview>,
    pub opens_event: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RoomPreviewView {
    pub sheet: RoomPreviewSheet,
    pub address: String,
    pub entry: bool,
    pub access: ChildAccess,
    pub error: UserMessage,
    pub avatars_ready: usize,
}

impl Default for RoomPreviewView {
    fn default() -> Self {
        Self {
            sheet: RoomPreviewSheet::default(),
            address: String::new(),
            entry: false,
            access: ChildAccess::Join,
            error: UserMessage::default(),
            avatars_ready: 0,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum SpaceIndexStatus {
    #[default]
    Closed,
    Loading,
    Partial,
    Complete,
    LoadingMore,
    Failed,
    MoreFailed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChildAccess {
    Open,
    OpenSubspace,
    Joining,
    Join,
    InviteOnly,
    Knock,
    MembersOnly,
    Unavailable,
}

#[derive(Clone, PartialEq)]
pub struct SpaceIndexRow {
    pub child: Arc<SpaceChild>,
    pub access: ChildAccess,
}

#[derive(Clone, Default)]
pub struct SpaceIndexView {
    pub status: SpaceIndexStatus,
    pub space_id: String,
    pub space_name: String,
    pub parent: Option<String>,
    pub rows: Arc<[SpaceIndexRow]>,
    pub avatars_ready: usize,
    pub pages_landed: i32,
}

#[derive(Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RoomCard {
    pub id: RoomId,
    pub name: String,
    pub avatar_mxc: Option<String>,
    pub member_count: u64,
    pub is_direct: bool,
    pub topic: Option<String>,
    pub alias: Option<String>,
    pub notify: NotifyMode,
    pub may_invite: bool,
    pub may_edit: bool,
    pub readable_by_anyone: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RosterStatus {
    #[default]
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RoomInfoPlacement {
    #[default]
    Closed,
    Dialog,
    Pane,
}

#[derive(Clone, PartialEq, Eq)]
pub enum RosterRow {
    Member(Arc<RosterMember>),
    InvitedHeading,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct MemberListView {
    pub status: RosterStatus,
    pub rows: Arc<[RosterRow]>,
    pub has_more: bool,
    pub pages_landed: i32,
    pub avatars_ready: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoleStanding {
    #[default]
    Fixed,
    Changeable,
    Changing,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ShownRoles {
    pub present: Arc<RoomRoles>,
    pub changing: Vec<(UserId, GivenRole)>,
    pub requiring: Vec<(Permission, MemberRole)>,
}

impl ShownRoles {
    pub fn level_of(&self, user: &str) -> PowerLevel {
        self.changing_to(user)
            .map_or_else(|| self.present.level_of(user), PowerLevel::from)
    }

    pub fn standing_of(&self, user: &str) -> RoleStanding {
        if self.changing_to(user).is_some() {
            RoleStanding::Changing
        } else if self.present.offers_any(user) {
            RoleStanding::Changeable
        } else {
            RoleStanding::Fixed
        }
    }

    pub fn permissions(&self, kind: RoomKind) -> Vec<PermissionRow> {
        PermissionGroups::of(kind)
            .all()
            .map(|permission| self.permission(permission))
            .collect()
    }

    fn permission(&self, permission: Permission) -> PermissionRow {
        let changing = self
            .requiring
            .iter()
            .find(|(changed, _)| *changed == permission);
        let (required, standing) = match changing {
            Some((_, role)) => (RequiredRole::Role(*role), RoleStanding::Changing),
            None if self.present.offers_another_role_for(permission) => {
                (self.present.required(permission), RoleStanding::Changeable)
            }
            None => (self.present.required(permission), RoleStanding::Fixed),
        };
        PermissionRow {
            permission,
            required,
            standing,
        }
    }

    fn changing_to(&self, user: &str) -> Option<GivenRole> {
        self.changing
            .iter()
            .find(|(changed, _)| **changed == *user)
            .map(|(_, role)| *role)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PermissionRow {
    pub permission: Permission,
    pub required: RequiredRole,
    pub standing: RoleStanding,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RoleMenuTarget {
    pub room_id: RoomId,
    pub kind: RoomKind,
    pub user_id: UserId,
    pub name: String,
    pub roles: Arc<RoomRoles>,
    pub only_admin: OnlyAdminCheck,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnlyAdminCheck {
    #[default]
    NotOnlyAdmin,
    Checking,
    OnlyAdmin,
}

#[derive(Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct RoomMenuTarget {
    pub room_id: RoomId,
    pub name: String,
    pub is_space: bool,
    pub unread: bool,
    pub notify: NotifyMode,
    pub notify_busy: bool,
    pub leaving: bool,
    pub may_invite: bool,
    pub may_edit: bool,
    pub may_add_children: bool,
    pub has_call: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardStatus {
    Loaded,
    ReadFailed,
    Retrying,
}

#[derive(Clone, PartialEq, Eq)]
pub struct UserCard {
    pub room_id: Option<RoomId>,
    pub kind: RoomKind,
    pub roles: Option<ShownRoles>,
    pub profile: UserProfile,
    pub status: CardStatus,
}

impl UserCard {
    pub fn level(&self) -> Option<PowerLevel> {
        let roles = self.roles.as_ref()?;
        Some(roles.level_of(&self.profile.user_id))
    }

    pub fn role_standing(&self) -> RoleStanding {
        let Some(roles) = self.roles.as_ref() else {
            return RoleStanding::Fixed;
        };
        let user_id = &self.profile.user_id;
        let standing = roles.standing_of(user_id);
        if standing == RoleStanding::Changeable
            && !self.profile.membership.is_member()
            && !roles.present.stands_out(user_id)
        {
            return RoleStanding::Fixed;
        }
        standing
    }

    pub fn offers(&self, action: Moderation) -> bool {
        self.roles.as_ref().is_some_and(|roles| {
            roles
                .present
                .moderation_of(&self.profile.user_id)
                .offer(action, self.profile.membership)
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum DirectChat {
    #[default]
    Hidden,
    Open,
    Start,
    Starting,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum PendingModeration {
    #[default]
    None,
    Kick,
    Ban,
    Unban,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum VerifyOffer {
    #[default]
    Hidden,
    Offered,
    Requesting,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct UserInfoView {
    pub card: Option<UserCard>,
    pub direct: DirectChat,
    pub verify: VerifyOffer,
    pub sessions: Option<Arc<[UserDevice]>>,
    pub ignore_busy: bool,
    pub moderating: PendingModeration,
    pub avatars_ready: usize,
    pub banner: BannerShown,
    pub banner_busy: bool,
    pub may_change_banner: bool,
    pub error: UserMessage,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BannerShown {
    #[default]
    None,
    Unknown,
    Loading(Banner),
    Ready(Banner),
    Failed(Banner),
}

impl BannerShown {
    pub const fn drawn(&self) -> Option<&Banner> {
        match self {
            Self::Loading(banner) | Self::Ready(banner) => Some(banner),
            Self::None | Self::Unknown | Self::Failed(_) => None,
        }
    }

    pub const fn takes_room(&self) -> bool {
        self.drawn().is_some()
    }

    pub const fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown)
    }

    pub const fn is_set(&self) -> bool {
        matches!(self, Self::Loading(_) | Self::Ready(_) | Self::Failed(_))
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct BannerView {
    pub room_id: Option<RoomId>,
    pub shown: BannerShown,
}

impl BannerView {
    pub fn of(&self, room_id: Option<&str>) -> &BannerShown {
        const UNKNOWN: &BannerShown = &BannerShown::Unknown;
        if room_id.is_some_and(|id| self.room_id.as_deref() == Some(id)) {
            &self.shown
        } else {
            UNKNOWN
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct RoomBannersView {
    pub sheet: BannerView,
    pub space: BannerView,
}

#[derive(Clone, PartialEq, Eq)]
pub enum EditedAvatar {
    Kept { mxc: Option<String>, own: bool },
    Picked(PathBuf),
    Removed,
}

impl EditedAvatar {
    pub const fn is_set(&self) -> bool {
        matches!(self, Self::Kept { own: true, .. } | Self::Picked(_))
    }

    pub const fn is_edited(&self) -> bool {
        !matches!(self, Self::Kept { .. })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum EditedBanner {
    Kept(BannerShown),
    Picked(PathBuf),
    Removed,
}

impl EditedBanner {
    pub const fn takes_room(&self) -> bool {
        match self {
            Self::Kept(shown) => shown.takes_room(),
            Self::Picked(_) => true,
            Self::Removed => false,
        }
    }

    pub const fn is_set(&self) -> bool {
        match self {
            Self::Kept(shown) => shown.is_set(),
            Self::Picked(_) => true,
            Self::Removed => false,
        }
    }

    pub const fn is_edited(&self) -> bool {
        !matches!(self, Self::Kept(_))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoomEditPage {
    #[default]
    Form,
    Access,
    Addresses,
    History,
    Encryption,
    Roles,
    Permissions,
    Requests,
    Banned,
    Version,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AdmittedSpace {
    pub id: RoomId,
    pub name: Option<String>,
    pub admitted: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AccessForm {
    pub policy: JoinPolicy,
    pub busy: bool,
    pub spaces: Vec<AdmittedSpace>,
    pub others_ask: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HistoryForm {
    pub readers: HistoryReaders,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomEncryption {
    Off,
    OffDuringCall,
    TurningOn,
    On,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomUpgrade {
    NoneNewer,
    Unchecked,
    NotYours,
    Offered(VersionUpgrade),
    Upgrading,
    Replaced,
}

#[derive(Clone, PartialEq, Eq)]
pub struct VersionForm {
    pub default: Option<String>,
    pub upgrade: RoomUpgrade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressStanding {
    Main,
    Published,
    Unpublished,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AddressRow {
    pub alias: String,
    pub standing: AddressStanding,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressesStatus {
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DirectoryListing {
    pub listed: bool,
    pub busy: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AddressForm {
    pub rows: Vec<AddressRow>,
    pub server: String,
    pub status: AddressesStatus,
    pub busy: bool,
    pub adding: bool,
    pub added: i32,
    pub listing: DirectoryListing,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RolesForm {
    pub roles: ShownRoles,
    pub members: MemberListView,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RoomForm {
    pub serial: i32,
    pub room_id: RoomId,
    pub kind: RoomKind,
    pub shown_name: String,
    pub settings: RoomSettings,
    pub avatar: EditedAvatar,
    pub banner: EditedBanner,
    pub picking: Option<RoomPicture>,
    pub saving: bool,
    pub errors: Vec<UserMessage>,
    pub page: RoomEditPage,
    pub page_error: UserMessage,
    pub access: AccessForm,
    pub addresses: AddressForm,
    pub history: HistoryForm,
    pub encryption: RoomEncryption,
    pub roles: RolesForm,
    pub version: VersionForm,
}

#[derive(Clone, Default)]
pub struct RoomInfoView {
    pub placement: RoomInfoPlacement,
    pub card: Option<RoomCard>,
    pub about: Option<RoomAbout>,
    pub members: MemberListView,
    pub notify: NotifyMode,
    pub notify_busy: bool,
    pub leaving: bool,
    pub error: UserMessage,
}
