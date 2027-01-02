mod activity;
mod drafts;
mod groups;

use strum::Display as StrumDisplay;

pub(crate) use self::activity::{
    AudioEnd, ComposerActivity, TimelineVisibility, UserActivity, ViewportChanged, WindowAttention,
    WindowFocus,
};
pub(crate) use self::drafts::{Draft, MessageDraft, ReplyDraft};
pub(crate) use self::groups::{
    AccountCommand, AuthCommand, CallCommand, DepartureCommand, KeysCommand, OutsiderCommand,
    ProfileCommand, RoleCommand, RoomEditCommand, RuleCommand, SettingsCommand, ThreadCommand,
    UpgradeCommand,
};
use crate::commands::view::PictureSubject;
use crate::domain::auth::LoginCredentials;
use crate::domain::emote::ComposerText;
use crate::domain::encryption::RecoveryKey;
use crate::domain::image_pack::PackId;
use crate::domain::link::LauncherSafeUrl;
use crate::domain::matrix_link::{AddressEntry, MatrixLink, RoomAddress, RoomLink};
use crate::domain::media::AttachmentPick;
use crate::domain::message::MessageEdit;
use crate::domain::poll::PollDraft;
use crate::domain::profile_book::DefaultProfile;
use crate::domain::room::{NotifyMode, RoomId};
use crate::domain::room_creation::RoomDraft;
use crate::domain::thread::Conversation;
use crate::domain::user_info::UserId;

#[derive(StrumDisplay)]
pub enum UiCommand {
    RestoreSession,
    RestoreQuietly,
    WindowOpened,
    OpenKeyring,
    OpenKeyringManager,
    #[strum(to_string = "CheckServer({0})")]
    CheckServer(String),
    #[strum(to_string = "LoginPassword(...)")]
    LoginPassword(LoginCredentials),
    LoginOAuth,
    CancelSignIn,
    BackToHomeserver,
    #[strum(to_string = "ReauthPassword(...)")]
    ReauthPassword(String),
    ReauthOAuth,
    #[strum(to_string = "SelectSpace")]
    SelectSpace(Option<RoomId>),
    SelectDirect,
    #[strum(to_string = "MoveSpace({from},{to})")]
    MoveSpace {
        from: usize,
        to: usize,
    },
    #[strum(to_string = "SelectRoom({0})")]
    SelectRoom(RoomId),
    #[strum(to_string = "RevealRoom({0})")]
    RevealRoom(RoomId),
    #[strum(to_string = "OpenNotification({0})")]
    OpenNotification(RoomId),
    #[strum(to_string = "FilterRooms")]
    FilterRooms(String),
    FoldInvites,
    UnfoldInvites,
    #[strum(to_string = "OpenSpace({0})")]
    OpenSpace(RoomId),
    OpenParentSpace,
    OpenSpaceIndex,
    CloseSpaceIndex,
    PageSpaceIndex,
    RetrySpaceIndex,
    #[strum(to_string = "JoinSpaceChild({0})")]
    JoinSpaceChild(RoomId),
    #[strum(to_string = "OpenSpaceChild({0})")]
    OpenSpaceChild(RoomId),
    #[strum(to_string = "OpenInvite({0})")]
    OpenInvite(RoomId),
    CloseInvite,
    #[strum(to_string = "AcceptInvite({0})")]
    AcceptInvite(RoomId),
    #[strum(to_string = "DeclineInvite({0})")]
    DeclineInvite(RoomId),
    #[strum(transparent)]
    Departure(DepartureCommand),
    #[strum(transparent)]
    Thread(ThreadCommand),
    #[strum(transparent)]
    Upgrade(UpgradeCommand),
    #[strum(to_string = "OpenRoomLink")]
    OpenRoomLink(RoomLink),
    #[strum(to_string = "OpenExternalLink")]
    OpenExternalLink(MatrixLink),
    OpenRoomFinder,
    #[strum(to_string = "FindRoom")]
    FindRoom(AddressEntry),
    #[strum(to_string = "JoinPreviewedRoom({0})")]
    JoinPreviewedRoom(String),
    RetryRoomPreview,
    CloseRoomPreview,
    OpenCreateRoom,
    OpenCreateSpace,
    CloseCreateRoom,
    #[strum(to_string = "CreateRoom")]
    CreateRoom(RoomDraft),
    #[strum(to_string = "OpenInvitePeople({0})")]
    OpenInvitePeople(RoomId),
    CloseInvitePeople,
    #[strum(to_string = "SearchPeople")]
    SearchPeople(String),
    RetryPeopleSearch,
    #[strum(to_string = "PickInvitee({0})")]
    PickInvitee(UserId),
    #[strum(to_string = "UnpickInvitee({0})")]
    UnpickInvitee(UserId),
    #[strum(to_string = "SendInvites")]
    SendInvites(String),
    #[strum(to_string = "OpenRoomInfo({0})")]
    OpenRoomInfo(RoomId),
    CloseRoomInfo,
    ShowRoomInfoPane,
    HideRoomInfoPane,
    PageRoomMembers,
    RetryRoomMembers,
    #[strum(to_string = "FilterRoomMembers")]
    FilterRoomMembers(String),
    #[strum(to_string = "SetRoomNotify({room_id})")]
    SetRoomNotify {
        room_id: RoomId,
        mode: NotifyMode,
    },
    #[strum(to_string = "LeaveRoom({0})")]
    LeaveRoom(RoomId),
    #[strum(transparent)]
    RoomEdit(RoomEditCommand),
    #[strum(transparent)]
    Role(RoleCommand),
    #[strum(transparent)]
    Outsider(OutsiderCommand),
    #[strum(to_string = "OpenRoomMenu({0})")]
    OpenRoomMenu(RoomId),
    CloseRoomMenu,
    #[strum(to_string = "MarkRoomRead({0})")]
    MarkRoomRead(RoomId),
    #[strum(to_string = "CopyRoomLink({0})")]
    CopyRoomLink(RoomId),
    #[strum(to_string = "OpenRoomLog({0})")]
    OpenRoomLog(RoomId),
    CloseRoomLog,
    #[strum(to_string = "OpenUserInfo({0})")]
    OpenUserInfo(UserId),
    #[strum(to_string = "OpenMemberInfo({room_id}, {user_id})")]
    OpenMemberInfo {
        room_id: RoomId,
        user_id: UserId,
    },
    CloseUserInfo,
    RetryUserInfo,
    ChooseProfileBanner,
    RemoveProfileBanner,
    #[strum(to_string = "MessageUser({0})")]
    MessageUser(UserId),
    #[strum(to_string = "VerifyUser({0})")]
    VerifyUser(UserId),
    #[strum(to_string = "IgnoreUser({0})")]
    IgnoreUser(UserId),
    #[strum(to_string = "UnignoreUser({0})")]
    UnignoreUser(UserId),
    #[strum(to_string = "KickUser({user_id})")]
    KickUser {
        user_id: UserId,
        reason: Option<String>,
    },
    #[strum(to_string = "BanUser({user_id})")]
    BanUser {
        user_id: UserId,
        reason: Option<String>,
    },
    #[strum(to_string = "UnbanUser({0})")]
    UnbanUser(UserId),
    #[strum(to_string = "AcceptIdentity({0})")]
    AcceptIdentity(UserId),
    #[strum(to_string = "WithdrawVerification({0})")]
    WithdrawVerification(UserId),
    AcknowledgeIdentityReset,
    OpenEncryption,
    CloseEncryption,
    ShowEncryptionOverview,
    EnterRecoveryKey,
    #[strum(to_string = "UseRecoveryKey(...)")]
    UseRecoveryKey(RecoveryKey),
    VerifyWithOtherSession,
    SetUpRecovery,
    ChangeRecoveryKey,
    RetryEncryptionSetup,
    #[strum(transparent)]
    Keys(KeysCommand),
    #[strum(transparent)]
    Account(AccountCommand),
    #[strum(transparent)]
    Settings(SettingsCommand),
    #[strum(transparent)]
    Auth(AuthCommand),
    #[strum(to_string = "SendMessage({conversation})")]
    SendMessage {
        conversation: Conversation,
        draft: MessageDraft,
    },
    #[strum(to_string = "ReplyFromNotification({room_id})")]
    ReplyFromNotification {
        room_id: RoomId,
        body: String,
    },
    #[strum(to_string = "SendAs({room_id})")]
    SendAs {
        room_id: RoomId,
        default: DefaultProfile,
    },
    #[strum(to_string = "EditMessage({conversation})")]
    EditMessage {
        conversation: Conversation,
        edit: MessageEdit,
    },
    #[strum(to_string = "SuggestMentions")]
    SuggestMentions {
        room_id: RoomId,
        query: String,
        recent: Vec<UserId>,
    },
    EndMentions,
    #[strum(to_string = "DismissUnsent({submission})")]
    DismissUnsent {
        submission: i32,
    },
    #[strum(to_string = "PickAttachment({conversation})")]
    PickAttachment {
        conversation: Conversation,
        pick: AttachmentPick,
    },
    #[strum(to_string = "SendAttachment({conversation})")]
    SendAttachment {
        conversation: Conversation,
        caption: ComposerText,
        as_document: bool,
        reply_to: Option<String>,
    },
    CancelAttachment,
    #[strum(to_string = "SendPoll({conversation})")]
    SendPoll {
        conversation: Conversation,
        draft: PollDraft,
    },
    #[strum(to_string = "SendSticker({conversation},{shortcode})")]
    SendSticker {
        conversation: Conversation,
        pack: PackId,
        shortcode: String,
        reply_to: Option<String>,
    },
    #[strum(to_string = "PaginateBackwards({room_id})")]
    PaginateBackwards {
        room_id: RoomId,
        generation: i32,
    },
    #[strum(to_string = "PaginateForwards({room_id})")]
    PaginateForwards {
        room_id: RoomId,
        generation: i32,
    },
    #[strum(to_string = "JumpToLatest({room_id})")]
    JumpToLatest {
        room_id: RoomId,
        generation: i32,
    },
    #[strum(to_string = "JumpToEvent({event_id})")]
    JumpToEvent {
        event_id: String,
    },
    OpenNextMention,
    #[strum(to_string = "MentionSeen({event_id})")]
    MentionSeen {
        event_id: String,
    },
    #[strum(to_string = "OpenPinned({event_id})")]
    OpenPinned {
        event_id: String,
    },
    #[strum(to_string = "PreviousPinned({event_id})")]
    PreviousPinned {
        event_id: String,
    },
    #[strum(to_string = "NextPinned({event_id})")]
    NextPinned {
        event_id: String,
    },
    #[strum(to_string = "CopyMessageLink({event_id})")]
    CopyMessageLink {
        event_id: String,
    },
    #[strum(to_string = "OpenEventSource({event_id})")]
    OpenEventSource {
        event_id: String,
    },
    CloseEventSource,
    #[strum(to_string = "OpenReaders({event_id})")]
    OpenReaders {
        event_id: String,
    },
    CloseReaders,
    PageReaders,
    #[strum(to_string = "PinMessage({event_id})")]
    PinMessage {
        event_id: String,
    },
    #[strum(to_string = "UnpinMessage({event_id})")]
    UnpinMessage {
        event_id: String,
    },
    #[strum(to_string = "DeleteMessage({event_id})")]
    DeleteMessage {
        event_id: String,
    },
    #[strum(to_string = "ToggleReaction({event_id})")]
    ToggleReaction {
        event_id: String,
        key: String,
    },
    #[strum(to_string = "ReactWithEmote({event_id})")]
    ReactWithEmote {
        event_id: String,
        pack: PackId,
        shortcode: String,
    },
    #[strum(to_string = "SetPackGlobal({pack}, {global})")]
    SetPackGlobal {
        pack: PackId,
        global: bool,
    },
    #[strum(to_string = "VotePoll({event_id})")]
    VotePoll {
        event_id: String,
        answer_id: String,
    },
    #[strum(to_string = "EndPoll({event_id})")]
    EndPoll {
        event_id: String,
    },
    #[strum(to_string = "EditPoll({event_id})")]
    EditPoll {
        event_id: String,
        draft: PollDraft,
    },
    #[strum(to_string = "RetrySend({local_id})")]
    RetrySend {
        local_id: String,
    },
    #[strum(to_string = "DiscardSend({local_id})")]
    DiscardSend {
        local_id: String,
    },
    RetryTimeline,
    AcceptVerification,
    RejectVerification,
    ConfirmVerification,
    DismissVerification,
    #[strum(to_string = "OpenMedia({event_id})")]
    OpenMedia {
        event_id: String,
    },
    #[strum(to_string = "LoadMedia({event_id})")]
    LoadMedia {
        event_id: String,
    },
    #[strum(to_string = "ShowRefused({event_id})")]
    ShowRefused {
        event_id: String,
    },
    #[strum(to_string = "OpenViewer({event_id})")]
    OpenViewer {
        event_id: String,
    },
    #[strum(to_string = "ViewPicture({subject})")]
    ViewPicture {
        subject: PictureSubject,
    },
    CloseViewer,
    ViewEarlier,
    ViewLater,
    CopyViewed,
    SaveViewed,
    OpenViewedExternally,
    ShowViewedInChat,
    #[strum(to_string = "PlayAudio({event_id})")]
    PlayAudio {
        event_id: String,
    },
    CloseAudio,
    #[strum(to_string = "AudioEnded({request}, {end})")]
    AudioEnded {
        request: u64,
        end: AudioEnd,
    },
    #[strum(to_string = "OpenLink")]
    OpenLink {
        url: LauncherSafeUrl,
    },
    #[strum(to_string = "SaveFile({filename})")]
    SaveFile {
        event_id: String,
        filename: String,
        mimetype: Option<String>,
    },
    #[strum(transparent)]
    Call(CallCommand),
    DismissToast,
    SkipIdentityConfirmation,
    Logout,
    ConfirmLogout,
    CancelLogout,
    Quit,
}

impl UiCommand {
    #[allow(clippy::too_many_lines)]
    pub fn room_id(&self) -> Option<&RoomId> {
        match self {
            Self::SelectRoom(room_id)
            | Self::RevealRoom(room_id)
            | Self::OpenNotification(room_id)
            | Self::OpenSpace(room_id)
            | Self::JoinSpaceChild(room_id)
            | Self::OpenSpaceChild(room_id)
            | Self::OpenInvite(room_id)
            | Self::AcceptInvite(room_id)
            | Self::DeclineInvite(room_id)
            | Self::OpenRoomLink(RoomLink {
                room: RoomAddress::Id(room_id),
                ..
            })
            | Self::OpenRoomInfo(room_id)
            | Self::OpenInvitePeople(room_id)
            | Self::LeaveRoom(room_id)
            | Self::OpenRoomMenu(room_id)
            | Self::MarkRoomRead(room_id)
            | Self::CopyRoomLink(room_id)
            | Self::OpenRoomLog(room_id)
            | Self::OpenMemberInfo { room_id, .. }
            | Self::SetRoomNotify { room_id, .. }
            | Self::ReplyFromNotification { room_id, .. }
            | Self::SendAs { room_id, .. }
            | Self::PaginateBackwards { room_id, .. }
            | Self::PaginateForwards { room_id, .. }
            | Self::JumpToLatest { room_id, .. } => Some(room_id),
            Self::SendMessage { conversation, .. }
            | Self::EditMessage { conversation, .. }
            | Self::PickAttachment { conversation, .. }
            | Self::SendAttachment { conversation, .. }
            | Self::SendPoll { conversation, .. }
            | Self::SendSticker { conversation, .. } => Some(&conversation.room_id),
            Self::Departure(command) => command.room_id(),
            Self::Thread(command) => Some(command.room_id()),
            Self::Upgrade(command) => Some(command.room_id()),
            Self::RoomEdit(command) => command.room_id(),
            Self::Outsider(command) => command.room_id(),
            Self::Role(command) => command.room_id(),
            Self::Call(command) => command.room_id(),
            Self::RestoreSession
            | Self::RestoreQuietly
            | Self::WindowOpened
            | Self::OpenKeyring
            | Self::OpenKeyringManager
            | Self::CheckServer(_)
            | Self::LoginPassword(_)
            | Self::LoginOAuth
            | Self::CancelSignIn
            | Self::BackToHomeserver
            | Self::ReauthPassword(_)
            | Self::ReauthOAuth
            | Self::SelectSpace(_)
            | Self::SelectDirect
            | Self::OpenParentSpace
            | Self::MoveSpace { .. }
            | Self::FilterRooms(_)
            | Self::FoldInvites
            | Self::UnfoldInvites
            | Self::OpenSpaceIndex
            | Self::CloseSpaceIndex
            | Self::PageSpaceIndex
            | Self::RetrySpaceIndex
            | Self::CloseInvite
            | Self::OpenRoomLink(_)
            | Self::OpenExternalLink(_)
            | Self::OpenRoomFinder
            | Self::FindRoom(_)
            | Self::JoinPreviewedRoom(_)
            | Self::RetryRoomPreview
            | Self::CloseRoomPreview
            | Self::OpenCreateRoom
            | Self::OpenCreateSpace
            | Self::CloseCreateRoom
            | Self::CreateRoom(_)
            | Self::CloseInvitePeople
            | Self::SearchPeople(_)
            | Self::RetryPeopleSearch
            | Self::PickInvitee(_)
            | Self::UnpickInvitee(_)
            | Self::SendInvites(_)
            | Self::CloseRoomInfo
            | Self::ShowRoomInfoPane
            | Self::HideRoomInfoPane
            | Self::PageRoomMembers
            | Self::RetryRoomMembers
            | Self::FilterRoomMembers(_)
            | Self::CloseRoomMenu
            | Self::CloseRoomLog
            | Self::OpenUserInfo(_)
            | Self::CloseUserInfo
            | Self::RetryUserInfo
            | Self::ChooseProfileBanner
            | Self::RemoveProfileBanner
            | Self::MessageUser(_)
            | Self::VerifyUser(_)
            | Self::IgnoreUser(_)
            | Self::UnignoreUser(_)
            | Self::KickUser { .. }
            | Self::BanUser { .. }
            | Self::UnbanUser(_)
            | Self::AcceptIdentity(_)
            | Self::WithdrawVerification(_)
            | Self::AcknowledgeIdentityReset
            | Self::OpenEncryption
            | Self::CloseEncryption
            | Self::ShowEncryptionOverview
            | Self::EnterRecoveryKey
            | Self::UseRecoveryKey(_)
            | Self::VerifyWithOtherSession
            | Self::SetUpRecovery
            | Self::ChangeRecoveryKey
            | Self::RetryEncryptionSetup
            | Self::Keys(_)
            | Self::Account(_)
            | Self::Settings(_)
            | Self::Auth(_)
            | Self::SuggestMentions { .. }
            | Self::EndMentions
            | Self::DismissUnsent { .. }
            | Self::CancelAttachment
            | Self::JumpToEvent { .. }
            | Self::OpenNextMention
            | Self::MentionSeen { .. }
            | Self::OpenPinned { .. }
            | Self::PreviousPinned { .. }
            | Self::NextPinned { .. }
            | Self::CopyMessageLink { .. }
            | Self::OpenEventSource { .. }
            | Self::CloseEventSource
            | Self::OpenReaders { .. }
            | Self::CloseReaders
            | Self::PageReaders
            | Self::PinMessage { .. }
            | Self::UnpinMessage { .. }
            | Self::DeleteMessage { .. }
            | Self::ToggleReaction { .. }
            | Self::ReactWithEmote { .. }
            | Self::SetPackGlobal { .. }
            | Self::VotePoll { .. }
            | Self::EndPoll { .. }
            | Self::EditPoll { .. }
            | Self::RetrySend { .. }
            | Self::DiscardSend { .. }
            | Self::RetryTimeline
            | Self::AcceptVerification
            | Self::RejectVerification
            | Self::ConfirmVerification
            | Self::DismissVerification
            | Self::OpenMedia { .. }
            | Self::LoadMedia { .. }
            | Self::ShowRefused { .. }
            | Self::OpenViewer { .. }
            | Self::ViewPicture { .. }
            | Self::CloseViewer
            | Self::ViewEarlier
            | Self::ViewLater
            | Self::CopyViewed
            | Self::SaveViewed
            | Self::OpenViewedExternally
            | Self::ShowViewedInChat
            | Self::PlayAudio { .. }
            | Self::CloseAudio
            | Self::AudioEnded { .. }
            | Self::OpenLink { .. }
            | Self::SaveFile { .. }
            | Self::DismissToast
            | Self::SkipIdentityConfirmation
            | Self::Logout
            | Self::ConfirmLogout
            | Self::CancelLogout
            | Self::Quit => None,
        }
    }
}
