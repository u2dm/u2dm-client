use serde::{Deserialize, Serialize};

pub const ROOM_KIND: &str = "room";
pub const ROOM_ACCESS: &str = "invite-only";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProbeCommand {
    RetryRestore,
    OpenKeyring,
    CheckServer {
        homeserver: String,
    },
    LoginOauth,
    CancelSignIn,
    BackToHomeserver,
    ReauthOauth,
    SelectSpace {
        #[serde(default)]
        space_id: Option<String>,
    },
    SelectDirect,
    MoveSpace {
        from: usize,
        to: usize,
    },
    SelectRoom {
        room_id: String,
    },
    RevealRoom {
        room_id: String,
    },
    FilterRooms {
        query: String,
    },
    FoldInvites,
    UnfoldInvites,
    OpenSpace {
        space_id: String,
    },
    OpenParentSpace,
    OpenSpaceIndex,
    CloseSpaceIndex,
    PageSpaceIndex,
    RetrySpaceIndex,
    JoinSpaceChild {
        room_id: String,
    },
    OpenSpaceChild {
        room_id: String,
    },
    OpenInvite {
        room_id: String,
    },
    CloseInvite,
    AcceptInvite {
        room_id: String,
    },
    DeclineInvite {
        room_id: String,
    },
    OpenRemoval {
        room_id: String,
    },
    CloseRemoval,
    ForgetRoom {
        room_id: String,
    },
    OpenLeaveSpace {
        space_id: String,
    },
    CloseLeaveSpace,
    LeaveSpace {
        space_id: String,
        #[serde(default)]
        with_rooms: bool,
    },
    DeclineCall {
        room_id: String,
    },
    SilenceRing,
    OpenCallSheet(OpenCallSheet),
    CloseCallSheet,
    StartCall(StartCall),
    JoinCall(JoinCall),
    AnswerCall(AnswerCall),
    LeaveCall,
    RetryFailedCall,
    DismissFailedCall,
    AnnounceCallAgain,
    SetMicrophone {
        on: bool,
    },
    SetCamera {
        on: bool,
    },
    ReleasePublication,
    ShareScreen {
        on: bool,
    },
    ChangeScreenShare,
    UseCallDevice {
        kind: CallDeviceKind,
        #[serde(default)]
        key: Option<String>,
    },
    RefreshCallDevices,
    FocusCallTile {
        key: String,
    },
    UnpinCallTile,
    RingDevices {
        open: bool,
    },
    MuteForMe {
        user_id: String,
        on: bool,
    },
    RaiseHand {
        on: bool,
    },
    SendCallReaction {
        name: String,
    },
    WatchMicrophone {
        on: bool,
    },
    WatchConnections {
        on: bool,
    },
    ShowCallGallery,
    ViewCallShare,
    ShowSelfView {
        on: bool,
    },
    ShowSharePreview {
        on: bool,
    },
    FollowSpeaker {
        on: bool,
    },
    JoinSuccessor {
        #[serde(default)]
        room_id: Option<String>,
    },
    RetryUpgradeInvites {
        #[serde(default)]
        room_id: Option<String>,
    },
    EndUpgradeInvites {
        #[serde(default)]
        room_id: Option<String>,
    },
    OpenRoomLink(OpenRoomLink),
    OpenRoomFinder,
    FindRoom {
        address: String,
    },
    JoinPreviewedRoom {
        address: String,
    },
    RetryRoomPreview,
    CloseRoomPreview,
    OpenCreateRoom,
    OpenCreateSpace,
    CloseCreateRoom,
    CreateRoom(CreateRoom),
    OpenInvitePeople {
        #[serde(default)]
        room_id: Option<String>,
    },
    CloseInvitePeople,
    SearchPeople {
        query: String,
    },
    RetryPeopleSearch,
    PickInvitee {
        user_id: String,
    },
    UnpickInvitee {
        user_id: String,
    },
    SendInvites {
        #[serde(default)]
        reason: String,
    },
    JoinPredecessor {
        #[serde(default)]
        room_id: Option<String>,
    },
    OpenRoomInfo {
        #[serde(default)]
        room_id: Option<String>,
    },
    CloseRoomInfo,
    ShowRoomInfoPane,
    HideRoomInfoPane,
    PageRoomMembers,
    RetryRoomMembers,
    FilterRoomMembers {
        query: String,
    },
    SetRoomNotify {
        #[serde(default)]
        room_id: Option<String>,
        mode: String,
    },
    LeaveRoom {
        #[serde(default)]
        room_id: Option<String>,
    },
    EditRoom {
        #[serde(default)]
        room_id: Option<String>,
    },
    CancelRoomEdit,
    PickRoomPicture {
        picture: String,
    },
    RemoveRoomPicture {
        picture: String,
    },
    SaveRoomEdit(SaveRoomEdit),
    ShowRoomEditPage {
        page: String,
    },
    ChooseRoomAccess {
        #[serde(default)]
        room_id: Option<String>,
        policy: String,
    },
    LetOthersAsk {
        #[serde(default)]
        room_id: Option<String>,
        others_ask: bool,
    },
    AdmitSpace {
        #[serde(default)]
        room_id: Option<String>,
        space_id: String,
        admitted: bool,
    },
    AddRoomAddress {
        #[serde(default)]
        room_id: Option<String>,
        address: String,
    },
    PublishRoomAddress {
        #[serde(default)]
        room_id: Option<String>,
        address: String,
    },
    MakeMainAddress {
        #[serde(default)]
        room_id: Option<String>,
        address: String,
    },
    RemoveRoomAddress {
        #[serde(default)]
        room_id: Option<String>,
        address: String,
    },
    ListRoomInDirectory {
        #[serde(default)]
        room_id: Option<String>,
        listed: bool,
    },
    RetryRoomAddresses,
    ShareRoomHistory {
        #[serde(default)]
        room_id: Option<String>,
        readers: String,
    },
    TurnOnRoomEncryption {
        #[serde(default)]
        room_id: Option<String>,
    },
    UpgradeRoom {
        #[serde(default)]
        room_id: Option<String>,
        #[serde(default)]
        invites_members: bool,
    },
    OpenRoomMenu {
        #[serde(default)]
        room_id: Option<String>,
    },
    CloseRoomMenu,
    MarkRoomRead {
        #[serde(default)]
        room_id: Option<String>,
    },
    CopyRoomLink {
        #[serde(default)]
        room_id: Option<String>,
    },
    OpenRoomLog {
        #[serde(default)]
        room_id: Option<String>,
    },
    CloseRoomLog,
    OpenUserInfo {
        user_id: String,
    },
    OpenMemberInfo {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
    },
    OpenRoleMenu {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
    },
    CloseRoleMenu,
    GiveRole {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
        role: String,
    },
    AcceptJoinRequest {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
    },
    DeclineJoinRequest {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
    },
    UnbanPerson {
        #[serde(default)]
        room_id: Option<String>,
        user_id: String,
    },
    ShowMoreRequests,
    PageSpaceRequests,
    PageBannedPeople,
    FilterBannedPeople {
        query: String,
    },
    RetryBannedPeople,
    PersonAsks {
        room_id: String,
        user_id: String,
        #[serde(default)]
        reason: Option<String>,
    },
    PersonWithdraws {
        room_id: String,
        user_id: String,
    },
    RequireRole {
        #[serde(default)]
        room_id: Option<String>,
        permission: String,
        role: String,
    },
    PageEditedMembers,
    RetryEditedMembers,
    FilterEditedMembers {
        query: String,
    },
    CloseUserInfo,
    RetryUserInfo,
    ChooseProfileBanner,
    RemoveProfileBanner,
    MessageUser {
        user_id: String,
    },
    VerifyUser {
        user_id: String,
    },
    IgnoreUser {
        user_id: String,
    },
    UnignoreUser {
        user_id: String,
    },
    KickUser {
        user_id: String,
        #[serde(default)]
        reason: String,
    },
    BanUser {
        user_id: String,
        #[serde(default)]
        reason: String,
    },
    UnbanUser {
        user_id: String,
    },
    AcceptIdentity {
        user_id: String,
    },
    WithdrawVerification {
        user_id: String,
    },
    AcknowledgeIdentityReset,
    SkipIdentityConfirmation,
    OpenEncryption,
    CloseEncryption,
    ShowEncryptionOverview,
    EnterRecoveryKey,
    UseRecoveryKey {
        key: String,
    },
    VerifyWithOtherSession,
    SetUpRecovery,
    ChangeRecoveryKey,
    RetryEncryptionSetup,
    StartIdentityReset,
    ResetIdentity,
    StartKeyExport,
    ExportRoomKeys {
        passphrase: String,
    },
    StartKeyImport,
    ImportRoomKeys {
        passphrase: String,
    },
    OpenSettings {
        #[serde(default)]
        page: Option<String>,
    },
    CloseSettings,
    ClearMediaCache,
    SetAccountNotifications {
        on: bool,
    },
    SetRoomDefault {
        rooms: String,
        mode: String,
    },
    AddKeyword {
        keyword: String,
    },
    RemoveKeyword {
        keyword: String,
    },
    StopIgnoring {
        user_id: String,
    },
    SaveProfile(SaveProfile),
    RemoveProfile {
        id: String,
    },
    SendAs(SendAs),
    PickProfileAvatar,
    DropProfileAvatar,
    ShowSettingsPage {
        page: String,
    },
    ShowSettingsList,
    SetSetting {
        name: String,
        value: String,
    },
    SetQuickReaction {
        slot: i64,
        key: String,
    },
    SetOneClickReaction {
        slot: i64,
    },
    ResetQuickReactions,
    SetShortcut {
        command: String,
        keys: String,
    },
    TurnShortcut {
        command: String,
        on: bool,
    },
    ResetShortcut {
        command: String,
    },
    ResetShortcuts,
    OpenAccount,
    CloseAccount,
    ShowAccountOverview,
    RenameSession {
        device_id: String,
        name: String,
    },
    SignOutSession {
        device_id: String,
    },
    VerifyOwnSession {
        device_id: String,
    },
    OpenAccountPage,
    OpenSessionsPage,
    StartPasswordChange,
    ChangePassword {
        password: String,
        #[serde(default = "signs_out_others")]
        sign_out_others: bool,
    },
    StartDeactivation,
    DeactivateAccount {
        #[serde(default)]
        erase: bool,
    },
    AnswerAuthPassword {
        password: String,
    },
    ContinueAuth,
    ReopenAuthPage,
    CancelAuth,
    ConfirmLogout,
    CancelLogout,
    SendMessage(SendMessage),
    EditMessage(EditMessage),
    DismissUnsent {
        submission: i32,
    },
    SendPoll(SendPoll),
    EditPoll(EditPoll),
    SendSticker(SendSticker),
    PickAttachment(PickAttachment),
    SendAttachment(SendAttachment),
    CancelAttachment,
    PaginateBackwards(TimelineTarget),
    PaginateForwards(TimelineTarget),
    JumpToLatest(TimelineTarget),
    JumpToEvent {
        event_id: String,
    },
    OpenThread {
        root: String,
        #[serde(default)]
        event_id: Option<String>,
    },
    CloseThread,
    OpenNextMention,
    MentionSeen {
        event_id: String,
    },
    OpenPinned {
        event_id: String,
    },
    PreviousPinned {
        event_id: String,
    },
    NextPinned {
        event_id: String,
    },
    CopyMessageLink {
        event_id: String,
    },
    LoadMedia {
        event_id: String,
    },
    ShowRefused {
        event_id: String,
    },
    OpenEventSource {
        event_id: String,
    },
    CloseEventSource,
    OpenReaders {
        event_id: String,
    },
    CloseReaders,
    PageReaders,
    SuggestMentions(SuggestMentions),
    EndMentions,
    PinMessage {
        event_id: String,
    },
    UnpinMessage {
        event_id: String,
    },
    DeleteMessage {
        event_id: String,
    },
    ToggleReaction {
        event_id: String,
        key: String,
    },
    ReactWithEmote {
        event_id: String,
        pack: String,
        shortcode: String,
    },
    SetPackGlobal {
        pack: String,
        global: bool,
    },
    VotePoll {
        event_id: String,
        answer_id: String,
    },
    EndPoll {
        event_id: String,
    },
    RetrySend {
        local_id: String,
    },
    DiscardSend {
        local_id: String,
    },
    RetryTimeline,
    OpenViewer {
        event_id: String,
    },
    CloseViewer,
    PlayAudio {
        event_id: String,
    },
    CloseAudio,
    SaveFile {
        event_id: String,
        filename: String,
        #[serde(default)]
        mimetype: Option<String>,
    },
    ToggleAudio,
    SeekAudio {
        ms: u64,
    },
    WindowFocus {
        focused: bool,
    },
    ResizeWindow {
        width: f32,
        height: f32,
    },
    UserActivity {
        active: bool,
    },
    SwipeTravel {
        px: i32,
    },
    TouchpadPinch {
        permille: i32,
    },
    ContextPress,
    CloseWindow,
    CloseCallWindow,
    ClickNotification(ClickNotification),
    ClickKeyringNotification(ClickKeyringNotification),
    ClickTray(ClickTray),
    OpenLink {
        url: String,
    },
    OpenExternalLink {
        url: String,
    },
    HandOff(HandOff),
    AcceptVerification,
    RejectVerification,
    ConfirmVerification,
    DismissVerification,
    SessionExpired,
    SoftLogout,
    SessionRefused,
    InviteArrived {
        room_id: String,
    },
    InviteWithdrawn {
        room_id: String,
    },
    SetKeyring {
        state: String,
    },
    AnswerKeyringPrompt {
        accept: bool,
    },
    RefreshSession,
    DismissToast,
    Logout,
    Quit,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct OpenCallSheet {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub video: bool,
    #[serde(default)]
    pub join: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StartCall {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub video: bool,
    #[serde(default = "microphone_on")]
    pub microphone: bool,
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub leaving: Option<String>,
}

impl Default for StartCall {
    fn default() -> Self {
        Self {
            room_id: None,
            video: false,
            microphone: true,
            camera: false,
            leaving: None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct JoinCall {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default = "microphone_on")]
    pub microphone: bool,
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub leaving: Option<String>,
}

impl Default for JoinCall {
    fn default() -> Self {
        Self {
            room_id: None,
            microphone: true,
            camera: false,
            leaving: None,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct AnswerCall {
    pub room_id: String,
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub leaving: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct OpenRoomLink {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(default)]
    pub via: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CreateRoom {
    pub name: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default = "default_room_kind")]
    pub kind: String,
    #[serde(default = "default_room_access")]
    pub access: String,
    #[serde(default)]
    pub address: String,
    #[serde(default = "encrypted_by_default")]
    pub encrypted: bool,
    #[serde(default = "in_space_by_default")]
    pub in_space: bool,
}

impl Default for CreateRoom {
    fn default() -> Self {
        Self {
            name: String::new(),
            topic: String::new(),
            kind: ROOM_KIND.to_owned(),
            access: ROOM_ACCESS.to_owned(),
            address: String::new(),
            encrypted: true,
            in_space: true,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SaveProfile {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub triggers: Vec<ProfileTriggerOp>,
    #[serde(default)]
    pub by_default: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SaveRoomEdit {
    #[serde(default)]
    pub room_id: Option<String>,
    pub name: String,
    pub topic: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SendAs {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub yourself: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SendMessage {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    pub body: String,
    #[serde(default)]
    pub emotes: Vec<EmoteDto>,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub reply_sender: String,
    #[serde(default)]
    pub reply_preview: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EditMessage {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub event_id: String,
    #[serde(default)]
    pub local_id: String,
    #[serde(default)]
    pub caption: bool,
    pub body: String,
    #[serde(default)]
    pub original: Option<String>,
    #[serde(default)]
    pub emotes: Vec<EmoteDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SendPoll {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    pub question: String,
    #[serde(default)]
    pub answers: Vec<String>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub hide_results: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EditPoll {
    pub event_id: String,
    pub question: String,
    #[serde(default)]
    pub answers: Vec<String>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub hide_results: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SendSticker {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    pub pack: String,
    pub shortcode: String,
    #[serde(default)]
    pub reply_to: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct PickAttachment {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub document: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SendAttachment {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub caption_emotes: Vec<EmoteDto>,
    #[serde(default)]
    pub as_document: bool,
    #[serde(default)]
    pub reply_to: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct TimelineTarget {
    #[serde(default)]
    pub room_id: Option<String>,
    #[serde(default)]
    pub generation: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SuggestMentions {
    #[serde(default)]
    pub room_id: Option<String>,
    pub query: String,
    #[serde(default)]
    pub recent: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct ClickNotification {
    pub room_id: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct ClickKeyringNotification {
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct ClickTray {
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct HandOff {
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CallDeviceKind {
    Microphone,
    Speaker,
    Camera,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EmoteDto {
    pub token: String,
    pub mxc: String,
    pub title: String,
    #[serde(default)]
    pub alt: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct ProfileTriggerOp {
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
    #[serde(default)]
    pub keep: bool,
}

fn microphone_on() -> bool {
    true
}

fn signs_out_others() -> bool {
    true
}

fn default_room_kind() -> String {
    ROOM_KIND.to_owned()
}

fn default_room_access() -> String {
    ROOM_ACCESS.to_owned()
}

fn encrypted_by_default() -> bool {
    true
}

fn in_space_by_default() -> bool {
    true
}
