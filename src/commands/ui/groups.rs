use strum::Display as StrumDisplay;

use super::UiCommand;
use crate::commands::view::{RoomEditPage, SettingsLayout, SettingsPage};
use crate::domain::call::devices::{DeviceKey, DeviceKind};
use crate::domain::call::media::MediaChoice;
use crate::domain::capabilities::AccountPage;
use crate::domain::encryption::KeyPassphrase;
use crate::domain::profile_book::ProfileEdit;
use crate::domain::room::RoomId;
use crate::domain::room_access::{HistoryReaders, JoinPolicy};
use crate::domain::room_edit::RoomPicture;
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::domain::server_rules::{Keyword, RoomClass, RoomDefault};
use crate::domain::settings::SettingChange;
use crate::domain::settings::quick_reactions::QuickReactionChange;
use crate::domain::shortcut::ShortcutChange;
use crate::domain::timeline::RoomPlace;
use crate::domain::uia::AccountPassword;
use crate::domain::user_info::UserId;

#[derive(StrumDisplay)]
pub enum DepartureCommand {
    #[strum(to_string = "OpenRemoval({0})")]
    OpenRemoval(RoomId),
    CloseRemoval,
    #[strum(to_string = "ForgetRoom({0})")]
    ForgetRoom(RoomId),
    #[strum(to_string = "OpenLeaveSpace({0})")]
    OpenLeaveSpace(RoomId),
    CloseLeaveSpace,
    #[strum(to_string = "LeaveSpace({space_id}, {with_rooms})")]
    LeaveSpace {
        space_id: RoomId,
        with_rooms: bool,
    },
}

impl DepartureCommand {
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::OpenRemoval(room_id)
            | Self::ForgetRoom(room_id)
            | Self::OpenLeaveSpace(room_id)
            | Self::LeaveSpace {
                space_id: room_id, ..
            } => Some(room_id),
            Self::CloseRemoval | Self::CloseLeaveSpace => None,
        }
    }
}

#[derive(StrumDisplay)]
pub enum ThreadCommand {
    #[strum(to_string = "OpenThread({root})")]
    Open {
        room_id: RoomId,
        root: String,
        at: Option<String>,
    },
    #[strum(to_string = "CloseThread({room_id})")]
    Close {
        room_id: RoomId,
        place: Option<RoomPlace>,
    },
}

impl ThreadCommand {
    pub const fn room_id(&self) -> &RoomId {
        match self {
            Self::Open { room_id, .. } | Self::Close { room_id, .. } => room_id,
        }
    }
}

#[derive(StrumDisplay)]
pub enum UpgradeCommand {
    #[strum(to_string = "JoinSuccessor({0})")]
    JoinSuccessor(RoomId),
    #[strum(to_string = "JoinPredecessor({0})")]
    JoinPredecessor(RoomId),
    #[strum(to_string = "RetryUpgradeInvites({0})")]
    RetryInvites(RoomId),
    #[strum(to_string = "EndUpgradeInvites({0})")]
    EndInvites(RoomId),
}

impl UpgradeCommand {
    pub const fn room_id(&self) -> &RoomId {
        match self {
            Self::JoinSuccessor(room_id)
            | Self::JoinPredecessor(room_id)
            | Self::RetryInvites(room_id)
            | Self::EndInvites(room_id) => room_id,
        }
    }
}

#[derive(StrumDisplay)]
pub enum RoomEditCommand {
    #[strum(to_string = "EditRoom({0})")]
    Open(RoomId),
    #[strum(to_string = "CancelRoomEdit")]
    Cancel,
    #[strum(to_string = "PickRoomPicture")]
    Pick(RoomPicture),
    #[strum(to_string = "RemoveRoomPicture")]
    Remove(RoomPicture),
    #[strum(to_string = "SaveRoomEdit({room_id})")]
    Save {
        room_id: RoomId,
        name: String,
        topic: String,
    },
    #[strum(to_string = "ShowRoomEditPage")]
    ShowPage(RoomEditPage),
    #[strum(to_string = "ChooseRoomAccess({room_id})")]
    Admit { room_id: RoomId, policy: JoinPolicy },
    #[strum(to_string = "AdmitSpace({room_id}, {space_id}, {admitted})")]
    AdmitSpace {
        room_id: RoomId,
        space_id: RoomId,
        admitted: bool,
    },
    #[strum(to_string = "LetOthersAsk({room_id}, {others_ask})")]
    LetOthersAsk { room_id: RoomId, others_ask: bool },
    #[strum(to_string = "AddRoomAddress({room_id})")]
    AddAddress { room_id: RoomId, typed: String },
    #[strum(to_string = "PublishAddress({room_id})")]
    PublishAddress { room_id: RoomId, alias: String },
    #[strum(to_string = "MakeMainAddress({room_id})")]
    MakeMainAddress { room_id: RoomId, alias: String },
    #[strum(to_string = "RemoveRoomAddress({room_id})")]
    RemoveAddress { room_id: RoomId, alias: String },
    #[strum(to_string = "ListRoomInDirectory({room_id}, {listed})")]
    ListInDirectory { room_id: RoomId, listed: bool },
    #[strum(to_string = "RetryRoomAddresses")]
    RetryAddresses,
    #[strum(to_string = "ShareRoomHistory({room_id})")]
    ShareHistory {
        room_id: RoomId,
        readers: HistoryReaders,
    },
    #[strum(to_string = "TurnOnRoomEncryption({0})")]
    TurnOnEncryption(RoomId),
    #[strum(to_string = "PageEditedMembers")]
    PageMembers,
    #[strum(to_string = "RetryEditedMembers")]
    RetryMembers,
    #[strum(to_string = "FilterEditedMembers")]
    FilterMembers(String),
    #[strum(to_string = "RequireRole({room_id}, {permission:?}, {role:?})")]
    RequireRole {
        room_id: RoomId,
        permission: Permission,
        role: MemberRole,
    },
    #[strum(to_string = "UpgradeRoom({room_id}, {invites_members})")]
    Upgrade {
        room_id: RoomId,
        invites_members: bool,
    },
}

impl RoomEditCommand {
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::Open(room_id)
            | Self::Save { room_id, .. }
            | Self::Admit { room_id, .. }
            | Self::AdmitSpace { room_id, .. }
            | Self::LetOthersAsk { room_id, .. }
            | Self::AddAddress { room_id, .. }
            | Self::PublishAddress { room_id, .. }
            | Self::MakeMainAddress { room_id, .. }
            | Self::RemoveAddress { room_id, .. }
            | Self::ListInDirectory { room_id, .. }
            | Self::ShareHistory { room_id, .. }
            | Self::TurnOnEncryption(room_id)
            | Self::RequireRole { room_id, .. }
            | Self::Upgrade { room_id, .. } => Some(room_id),
            Self::Cancel
            | Self::Pick(_)
            | Self::Remove(_)
            | Self::ShowPage(_)
            | Self::RetryAddresses
            | Self::PageMembers
            | Self::RetryMembers
            | Self::FilterMembers(_) => None,
        }
    }
}

#[derive(StrumDisplay)]
pub enum RoleCommand {
    #[strum(to_string = "OpenRoleMenu({room_id}, {user_id})")]
    OpenMenu { room_id: RoomId, user_id: UserId },
    #[strum(to_string = "CloseRoleMenu")]
    CloseMenu,
    #[strum(to_string = "GiveRole({room_id}, {user_id}, {role:?})")]
    Give {
        room_id: RoomId,
        user_id: UserId,
        role: GivenRole,
    },
}

impl RoleCommand {
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::OpenMenu { room_id, .. } | Self::Give { room_id, .. } => Some(room_id),
            Self::CloseMenu => None,
        }
    }
}

#[derive(StrumDisplay)]
pub enum OutsiderCommand {
    #[strum(to_string = "AcceptJoinRequest({room_id}, {user_id})")]
    Accept {
        room_id: RoomId,
        user_id: UserId,
    },
    #[strum(to_string = "DeclineJoinRequest({room_id}, {user_id})")]
    Decline {
        room_id: RoomId,
        user_id: UserId,
    },
    #[strum(to_string = "UnbanPerson({room_id}, {user_id})")]
    Unban {
        room_id: RoomId,
        user_id: UserId,
    },
    #[strum(to_string = "ShowMoreRequests")]
    PageRoomRequests,
    PageSpaceRequests,
    PageBanned,
    #[strum(to_string = "FilterBanned")]
    FilterBanned(String),
    RetryBanned,
}

impl OutsiderCommand {
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::Accept { room_id, .. }
            | Self::Decline { room_id, .. }
            | Self::Unban { room_id, .. } => Some(room_id),
            Self::PageRoomRequests
            | Self::PageSpaceRequests
            | Self::PageBanned
            | Self::FilterBanned(_)
            | Self::RetryBanned => None,
        }
    }
}

#[derive(StrumDisplay)]
pub enum KeysCommand {
    StartIdentityReset,
    ResetIdentity,
    StartKeyExport,
    #[strum(to_string = "ExportRoomKeys(...)")]
    ExportRoomKeys(KeyPassphrase),
    StartKeyImport,
    #[strum(to_string = "ImportRoomKeys(...)")]
    ImportRoomKeys(KeyPassphrase),
}

#[derive(StrumDisplay)]
pub enum AccountCommand {
    OpenAccount,
    CloseAccount,
    ShowAccountOverview,
    #[strum(to_string = "RenameSession({device_id})")]
    RenameSession {
        device_id: String,
        name: String,
    },
    #[strum(to_string = "SignOutSession({0})")]
    SignOutSession(String),
    #[strum(to_string = "VerifySession({0})")]
    VerifySession(String),
    #[strum(to_string = "OpenAccountPage")]
    OpenAccountPage(AccountPage),
    StartPasswordChange,
    #[strum(to_string = "ChangePassword(...)")]
    ChangePassword {
        password: AccountPassword,
        sign_out_others: bool,
    },
    StartDeactivation,
    #[strum(to_string = "DeactivateAccount({erase})")]
    DeactivateAccount {
        erase: bool,
    },
}

#[derive(StrumDisplay)]
pub enum SettingsCommand {
    #[strum(to_string = "OpenSettings")]
    Open(Option<SettingsPage>),
    CloseSettings,
    #[strum(to_string = "ShowSettingsPage")]
    ShowPage(SettingsPage),
    #[strum(to_string = "ShowSettingsList")]
    ShowList,
    #[strum(to_string = "SettingsLayout")]
    Layout(SettingsLayout),
    #[strum(to_string = "ChangeSetting")]
    Change(SettingChange),
    #[strum(to_string = "ChangeQuickReactions")]
    QuickReactions(QuickReactionChange),
    #[strum(to_string = "ChangeShortcut")]
    Shortcut(ShortcutChange),
    ClearDownloadedMedia,
    #[strum(to_string = "ChangeNotificationRule")]
    Rule(RuleCommand),
    #[strum(to_string = "StopIgnoring({0})")]
    StopIgnoring(UserId),
    #[strum(to_string = "ChangeSavedProfiles")]
    Profile(ProfileCommand),
}

pub enum ProfileCommand {
    Save(ProfileEdit),
    Remove(String),
    PickAvatar,
    DropPickedAvatar,
}

impl From<ProfileCommand> for UiCommand {
    fn from(command: ProfileCommand) -> Self {
        Self::Settings(SettingsCommand::Profile(command))
    }
}

pub enum RuleCommand {
    SetAccountNotifications(bool),
    SetRoomDefault(RoomClass, RoomDefault),
    AddKeyword(Keyword),
    RemoveKeyword(String),
}

impl From<RuleCommand> for UiCommand {
    fn from(command: RuleCommand) -> Self {
        Self::Settings(SettingsCommand::Rule(command))
    }
}

#[derive(StrumDisplay)]
pub enum AuthCommand {
    #[strum(to_string = "AnswerAuthPassword(...)")]
    AnswerAuthPassword(AccountPassword),
    ContinueAuth,
    ReopenAuthPage,
    CancelAuth,
}

#[derive(StrumDisplay)]
pub enum CallCommand {
    #[strum(to_string = "DeclineCall({0})")]
    DeclineCall(RoomId),
    SilenceRing,
    #[strum(to_string = "OpenCallSheet({room_id})")]
    OpenCallSheet {
        room_id: RoomId,
        video: bool,
        join: bool,
    },
    CloseCallSheet,
    #[strum(to_string = "SheetCamera({0})")]
    SheetCamera(bool),
    #[strum(to_string = "TestCallDevice({kind}, {on})")]
    TestCallDevice {
        kind: DeviceKind,
        on: bool,
    },
    #[strum(to_string = "StartCall({room_id})")]
    StartCall {
        room_id: RoomId,
        video: bool,
        media: MediaChoice,
        leaving: Option<RoomId>,
    },
    #[strum(to_string = "JoinCall({room_id})")]
    JoinCall {
        room_id: RoomId,
        media: MediaChoice,
        leaving: Option<RoomId>,
    },
    #[strum(to_string = "AnswerCall({room_id})")]
    AnswerCall {
        room_id: RoomId,
        camera: bool,
        leaving: Option<RoomId>,
    },
    LeaveCall,
    RetryFailedCall,
    DismissFailedCall,
    AnnounceCallAgain,
    #[strum(to_string = "SetMicrophone({0})")]
    SetMicrophone(bool),
    #[strum(to_string = "SetCamera({0})")]
    SetCamera(bool),
    #[strum(to_string = "ShareScreen({0})")]
    ShareScreen(bool),
    ChangeScreenShare,
    #[strum(to_string = "UseCallDevice({kind})")]
    UseCallDevice {
        kind: DeviceKind,
        key: Option<DeviceKey>,
    },
    RefreshCallDevices,
    #[strum(to_string = "FocusCallTile({0})")]
    FocusCallTile(String),
    UnpinCallTile,
    #[strum(to_string = "RingDevices({0})")]
    RingDevices(bool),
    ShowCallGallery,
    ViewCallShare,
    #[strum(to_string = "ShowSelfView({0})")]
    ShowSelfView(bool),
    #[strum(to_string = "ShowSharePreview({0})")]
    ShowSharePreview(bool),
    #[strum(to_string = "FollowSpeaker({0})")]
    FollowSpeaker(bool),
    #[strum(to_string = "WatchMicrophone({0})")]
    WatchMicrophone(bool),
    #[strum(to_string = "WatchConnections({0})")]
    WatchConnections(bool),
    #[strum(to_string = "MuteForMe({on})")]
    MuteForMe {
        user_id: String,
        on: bool,
    },
    #[strum(to_string = "RaiseHand({0})")]
    RaiseHand(bool),
    #[strum(to_string = "SendCallReaction({0})")]
    SendCallReaction(String),
}

impl CallCommand {
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::DeclineCall(room_id)
            | Self::OpenCallSheet { room_id, .. }
            | Self::StartCall { room_id, .. }
            | Self::JoinCall { room_id, .. }
            | Self::AnswerCall { room_id, .. } => Some(room_id),
            Self::SilenceRing
            | Self::CloseCallSheet
            | Self::SheetCamera(_)
            | Self::TestCallDevice { .. }
            | Self::LeaveCall
            | Self::RetryFailedCall
            | Self::DismissFailedCall
            | Self::AnnounceCallAgain
            | Self::SetMicrophone(_)
            | Self::SetCamera(_)
            | Self::ShareScreen(_)
            | Self::ChangeScreenShare
            | Self::UseCallDevice { .. }
            | Self::RefreshCallDevices
            | Self::FocusCallTile(_)
            | Self::UnpinCallTile
            | Self::RingDevices(_)
            | Self::ShowCallGallery
            | Self::ViewCallShare
            | Self::ShowSelfView(_)
            | Self::ShowSharePreview(_)
            | Self::FollowSpeaker(_)
            | Self::MuteForMe { .. }
            | Self::RaiseHand(_)
            | Self::SendCallReaction(_)
            | Self::WatchMicrophone(_)
            | Self::WatchConnections(_) => None,
        }
    }
}

macro_rules! command_groups {
    ($($variant:ident($group:ident),)*) => {
        $(
            impl From<$group> for UiCommand {
                fn from(command: $group) -> Self {
                    Self::$variant(command)
                }
            }
        )*
    };
}

command_groups! {
    Departure(DepartureCommand),
    Thread(ThreadCommand),
    Upgrade(UpgradeCommand),
    RoomEdit(RoomEditCommand),
    Role(RoleCommand),
    Outsider(OutsiderCommand),
    Keys(KeysCommand),
    Account(AccountCommand),
    Settings(SettingsCommand),
    Auth(AuthCommand),
    Call(CallCommand),
}
