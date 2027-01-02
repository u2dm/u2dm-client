use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::domain::account::AccountScope;
use crate::domain::auth::{LoginCredentials, OAuthLoginData, ServerInfo, Session};
use crate::domain::banner::Banner;
use crate::domain::call::hands::HandSighting;
use crate::domain::call::reactions::ReactionOption;
use crate::domain::call::ring::{CallSignal, OutgoingRing, RingId};
use crate::domain::call::sfu::{GrantRequest, GrantResult};
use crate::domain::call::{
    DelayedLeave, DeviceStanding, KeySendReport, MemberKey, OutgoingKey, OwnMembership,
    RestartResult, ScheduleResult, SentMembership, TransportLookup,
};
use crate::domain::capabilities::{AccountFacts, AccountPage};
use crate::domain::departure::AdminStanding;
use crate::domain::emote::Emote;
use crate::domain::encryption::{
    AccountEncryption, IdentityOutcome, KeyImport, KeyPassphrase, RecoveryAttempt, RecoveryKey,
    RecoverySetup,
};
use crate::domain::identity::{OwnIdentity, RoomAlert};
use crate::domain::image_pack::{ImagePack, PackId};
use crate::domain::invite_people::{InviteResult, SearchResult};
use crate::domain::link::LauncherSafeUrl;
use crate::domain::matrix_link::RoomAddress;
use crate::domain::media::{
    MediaRendition, MediaResult, MediaUsage, OutgoingAttachment, PickedAttachment, WaveformNeed,
};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessageEdit, PinChange, PinnedMessage};
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind};
use crate::domain::poll::PollDraft;
use crate::domain::presence::{Availability, BeaconResult, LookupResult};
use crate::domain::profile_book::{DefaultProfile, ProfileBook, ProfileWrite, SavedProfile};
use crate::domain::push::PushNotice;
use crate::domain::room::{NotifyMode, RoomId};
use crate::domain::room_access::{HistoryReaders, JoinRule};
use crate::domain::room_addresses::{
    AddressChange, AddressResult, ListingResult, RoomAddresses, ServerAddresses,
};
use crate::domain::room_creation::{CreateResult, RoomBlueprint};
use crate::domain::room_edit::RoomSettings;
use crate::domain::room_info::{MemberRole, Reader, RoomAbout, RosterMember};
use crate::domain::room_permissions::Permission;
use crate::domain::room_preview::PreviewResult;
use crate::domain::room_roles::GivenRole;
use crate::domain::room_upgrade::UpgradeResult;
use crate::domain::server_rules::{Keyword, RoomClass, RoomDefault, ServerRules};
use crate::domain::sessions::{LogoutRisks, OwnSessions};
use crate::domain::settings::{ReceiptVisibility, RowFilter};
use crate::domain::space_index::HierarchyPage;
use crate::domain::sync::{SyncEvent, SyncOutcome};
use crate::domain::thread::{Conversation, ThreadSummaries};
use crate::domain::timeline::{TimelineCommand, TimelineFocus, TimelineUpdate};
use crate::domain::uia::{AccountPassword, AuthAnswer, Guarded};
use crate::domain::user_info::{
    GlobalProfile, IgnoreChange, Moderation, UserId, UserProfile, UserTrust,
};
use crate::domain::verification::VerificationEvent;
use crate::error::Result;

pub type SyncSink = Arc<dyn Fn(SyncEvent) + Send + Sync>;
pub type ProgressSink = Box<dyn Fn(RestoreStep) + Send + Sync>;

#[derive(Clone, Copy)]
pub enum RestoreStep {
    Connecting,
    RestoringAuth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttachmentHandoff {
    Queued,
    Abandoned,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoginResolution {
    RollBack,
    RollForward,
    Close,
}

pub struct PendingLogin {
    pub txn: String,
    pub account: AccountScope,
    pub resolution: LoginResolution,
    pub credentials_staged: bool,
}

pub enum InterruptedLogin {
    Journaled(PendingLogin),
    Unreadable { txn: String, reason: String },
}

impl InterruptedLogin {
    pub fn txn(&self) -> &str {
        match self {
            Self::Journaled(login) => &login.txn,
            Self::Unreadable { txn, .. } => txn,
        }
    }
}

pub enum LocalDataOwnership {
    Exclusive,
    AnotherInstance { lock: String },
    Undetermined { reason: String },
}

#[derive(Debug, Default)]
pub struct CleanupReport {
    pub quarantined: Vec<PathBuf>,
    pub failures: Vec<String>,
}

impl CleanupReport {
    pub fn is_clean(&self) -> bool {
        self.quarantined.is_empty() && self.failures.is_empty()
    }

    pub fn is_quarantined_only(&self) -> bool {
        self.failures.is_empty() && !self.quarantined.is_empty()
    }

    pub fn has_failures(&self) -> bool {
        !self.failures.is_empty()
    }

    pub fn fail(&mut self, detail: impl Into<String>) {
        self.failures.push(detail.into());
    }

    pub fn merge(&mut self, other: Self) {
        self.quarantined.extend(other.quarantined);
        self.failures.extend(other.failures);
    }

    pub fn summary(&self) -> String {
        let mut parts = self.failures.clone();
        parts.extend(
            self.quarantined
                .iter()
                .map(|p| format!("{} could not be deleted", p.display())),
        );
        parts.join("; ")
    }

    pub fn quarantined_paths(&self) -> String {
        self.quarantined
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("; ")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceRemoval {
    Confirmed,
    Unconfirmed,
}

pub enum RestoreOutcome {
    Restored(Box<AuthenticatedSession>),
    Diverged(DeviceRemoval),
}

pub struct AuthenticatedSession {
    pub session: Session,
    pub sync: Arc<dyn SyncPort>,
    pub timeline: Arc<dyn TimelinePort>,
    pub pinned: Arc<dyn PinnedPort>,
    pub threads: Arc<dyn ThreadsPort>,
    pub media: Arc<dyn MediaPort>,
    pub server_rules: Arc<dyn ServerRulesPort>,
    pub profiles: Arc<dyn ProfilePort>,
    pub verification: Arc<dyn VerificationPort>,
    pub identity: Arc<dyn IdentityPort>,
    pub encryption: Arc<dyn EncryptionPort>,
    pub space_order: Arc<dyn SpaceOrderPort>,
    pub space_index: Arc<dyn SpaceIndexPort>,
    pub invites: Arc<dyn InvitePort>,
    pub leaves: Arc<dyn LeavePort>,
    pub upgrades: Arc<dyn UpgradePort>,
    pub room_previews: Arc<dyn RoomPreviewPort>,
    pub room_creation: Arc<dyn RoomCreationPort>,
    pub invite_people: Arc<dyn InvitePeoplePort>,
    pub typing: Arc<dyn TypingPort>,
    pub presence: Arc<dyn PresencePort>,
    pub call_signals: Arc<dyn CallSignalPort>,
    pub rtc_membership: Arc<dyn RtcMembershipPort>,
    pub push: Arc<dyn PushPort>,
    pub room_info: Arc<dyn RoomInfoPort>,
    pub room_banners: Arc<dyn RoomBannerPort>,
    pub room_edit: Arc<dyn RoomEditPort>,
    pub room_addresses: Arc<dyn RoomAddressPort>,
    pub outsiders: Arc<dyn OutsiderPort>,
    pub user_info: Arc<dyn UserInfoPort>,
    pub image_packs: Arc<dyn ImagePackPort>,
    pub account: Arc<dyn AccountPort>,
    pub lifecycle: Arc<dyn SessionPort>,
}

#[async_trait]
pub trait AuthPort: Send + Sync {
    async fn discover_auth(&self, homeserver: &str, passphrase: &str) -> Result<ServerInfo>;
    async fn login_password(&self, creds: LoginCredentials) -> Result<Session>;
    async fn login_oauth_start(&self) -> Result<OAuthLoginData>;
    async fn login_oauth_finish(&self) -> Result<Session>;
    async fn cancel_oauth(&self);
    async fn adopt_session(
        &self,
        session: &Session,
        passphrase: &str,
    ) -> Result<Box<dyn StoreAdoption>>;
    async fn restore_session(
        &self,
        session: &Session,
        passphrase: &str,
        on_progress: ProgressSink,
    ) -> Result<RestoreOutcome>;
    async fn reauthenticate(
        &self,
        prior: &Session,
        passphrase: &str,
        creds: LoginCredentials,
    ) -> Result<AuthenticatedSession>;
    async fn reauth_oauth_start(&self, prior: &Session, passphrase: &str)
    -> Result<OAuthLoginData>;
    async fn reauth_oauth_finish(&self, prior: &Session) -> Result<AuthenticatedSession>;
    fn local_data_ownership(&self) -> LocalDataOwnership;
    async fn keeps_account_data(&self) -> bool;
    async fn keyed_accounts(&self) -> Vec<AccountScope>;
    async fn interrupted_logins(&self) -> Result<Vec<InterruptedLogin>>;
    async fn unwind_login(&self, txn: &str) -> CleanupReport;
    async fn settle_login(&self, txn: &str) -> CleanupReport;
    async fn mark_rolled_back(&self, txn: &str) -> Result<()>;
    async fn forget_login(&self, txn: &str);
}

#[async_trait]
pub trait StoreAdoption: Send + Sync {
    fn transaction(&self) -> &str;
    async fn credentials_staged(&self) -> Result<()>;
    async fn credentials_written(&self) -> Result<()>;
    async fn rolling_back(&self) -> Result<()>;
    async fn logout(&self) -> DeviceRemoval;
    async fn commit(self: Box<Self>) -> AuthenticatedSession;
    async fn unwind(self: Box<Self>) -> CleanupReport;
}

#[async_trait]
pub trait SyncPort: Send + Sync {
    async fn start_sync(&self, on_sync: SyncSink, cancel: CancellationToken) -> SyncOutcome;
    fn set_selected_room(&self, room_id: Option<&RoomId>);
    fn set_call_room(&self, room_id: Option<&RoomId>);
}

#[async_trait]
pub trait SpaceOrderPort: Send + Sync {
    async fn set_space_order(&self, space_id: &RoomId, order: &str) -> Result<()>;
}

#[async_trait]
pub trait SpaceIndexPort: Send + Sync {
    async fn hierarchy_page(&self, space_id: &RoomId, from: Option<&str>) -> Result<HierarchyPage>;
    async fn join(&self, room_id: &RoomId, via: &[String]) -> Result<()>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
}

#[async_trait]
pub trait InvitePort: Send + Sync {
    async fn accept(&self, room_id: &RoomId) -> Result<()>;
    async fn decline(&self, room_id: &RoomId) -> Result<()>;
}

#[async_trait]
pub trait LeavePort: Send + Sync {
    async fn leave(&self, room_id: &RoomId) -> Result<()>;
    async fn forget(&self, room_id: &RoomId) -> Result<()>;
    async fn admin_standing(&self, room_id: &RoomId) -> Result<AdminStanding>;
}

#[async_trait]
pub trait UpgradePort: Send + Sync {
    async fn join_successor(&self, room_id: &RoomId) -> Result<()>;
    async fn join_predecessor(&self, room_id: &RoomId) -> Result<()>;
    async fn default_version(&self) -> Result<String>;
    async fn upgrade(&self, room_id: &RoomId, version: &str, spaces: &[RoomId]) -> UpgradeResult;
    async fn invite(&self, room_id: &RoomId, user_id: &UserId) -> InviteResult;
}

#[async_trait]
pub trait RoomPreviewPort: Send + Sync {
    async fn preview(&self, room: &RoomAddress, via: &[String]) -> PreviewResult;
    async fn join(
        &self,
        room: &RoomAddress,
        known: Option<&RoomId>,
        via: &[String],
    ) -> Result<RoomId>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
}

#[async_trait]
pub trait RoomCreationPort: Send + Sync {
    async fn create_room(&self, blueprint: &RoomBlueprint) -> CreateResult;
}

#[async_trait]
pub trait InvitePeoplePort: Send + Sync {
    async fn search_people(&self, room_id: &RoomId, term: &str) -> SearchResult;
    async fn invite(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
        reason: Option<&str>,
    ) -> InviteResult;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
}

#[async_trait]
pub trait TypingPort: Send + Sync {
    async fn follow_typing(
        &self,
        room_id: &RoomId,
        typists_tx: mpsc::Sender<Vec<NamedUser>>,
    ) -> Result<()>;
    async fn notify_typing(&self, room_id: &RoomId, typing: bool) -> Result<()>;
}

#[async_trait]
pub trait PresencePort: Send + Sync {
    async fn announce(&self, availability: Availability, status: Option<&str>) -> BeaconResult;
    async fn hold_sync_offline(&self);
    async fn presence_of(&self, user_id: &UserId) -> LookupResult;
}

#[async_trait]
pub trait CallSignalPort: Send + Sync {
    async fn follow_signals(&self, signals_tx: mpsc::Sender<CallSignal>) -> Result<()>;
    async fn decline(&self, room_id: &RoomId, ring: &RingId) -> Result<()>;
    async fn announce_call(&self, room_id: &RoomId, ring: &OutgoingRing) -> Result<RingId>;
    async fn send_key(
        &self,
        room_id: &RoomId,
        key: &OutgoingKey,
        to: &[MemberKey],
    ) -> KeySendReport;
    async fn device_standing(&self, members: &[MemberKey]) -> Vec<(MemberKey, DeviceStanding)>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
    async fn raise_hand(&self, room_id: &RoomId, membership_event: &str) -> Result<String>;
    async fn lower_hand(&self, room_id: &RoomId, reaction: &str) -> Result<()>;
    async fn raised_hands(&self, room_id: &RoomId, memberships: &[String]) -> Vec<HandSighting>;
    async fn send_reaction(
        &self,
        room_id: &RoomId,
        membership_event: &str,
        reaction: ReactionOption,
    ) -> Result<String>;
}

#[async_trait]
pub trait RtcMembershipPort: Send + Sync {
    async fn own_transports(&self) -> Result<TransportLookup>;
    async fn schedule_leave(&self, room_id: &RoomId, delay: Duration) -> ScheduleResult;
    async fn restart_leave(&self, leave: &DelayedLeave) -> RestartResult;
    async fn send_leave(&self, leave: &DelayedLeave) -> Result<()>;
    async fn clear_membership(&self, room_id: &RoomId) -> Result<()>;
    async fn send_membership(
        &self,
        room_id: &RoomId,
        membership: &OwnMembership,
    ) -> Result<SentMembership>;
    async fn sfu_grant(&self, room_id: &RoomId, request: &GrantRequest) -> GrantResult;
}

#[async_trait]
pub trait PushPort: Send + Sync {
    async fn follow_notifications(&self, notices_tx: mpsc::Sender<PushNotice>) -> Result<()>;
}

#[async_trait]
pub trait RoomInfoPort: Send + Sync {
    async fn about(&self, room_id: &RoomId) -> Result<RoomAbout>;
    async fn roster(&self, room_id: &RoomId) -> Result<Vec<RosterMember>>;
    async fn readers(&self, room_id: &RoomId, user_ids: &[String]) -> Result<Vec<Reader>>;
    async fn set_notify(&self, room_id: &RoomId, mode: NotifyMode) -> Result<()>;
    async fn mark_read(&self, room_id: &RoomId, visibility: ReceiptVisibility) -> Result<()>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
    async fn room_link(&self, room_id: &RoomId) -> Result<String>;
    async fn event_link(&self, room_id: &RoomId, event_id: &str) -> Result<String>;
}

#[async_trait]
pub trait RoomBannerPort: Send + Sync {
    async fn follow_banner(
        &self,
        room_id: &RoomId,
        banner_tx: mpsc::Sender<Option<Banner>>,
    ) -> Result<()>;
    async fn fetch_banner(&self, banner: &Banner) -> bool;
    async fn set_banner(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<Banner>;
    async fn remove_banner(&self, room_id: &RoomId) -> Result<()>;
}

#[async_trait]
pub trait RoomEditPort: Send + Sync {
    async fn follow_room(
        &self,
        room_id: &RoomId,
        settings_tx: mpsc::Sender<RoomSettings>,
    ) -> Result<()>;
    async fn set_name(&self, room_id: &RoomId, name: &str) -> Result<()>;
    async fn set_topic(&self, room_id: &RoomId, topic: &str) -> Result<()>;
    async fn set_avatar(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<String>;
    async fn remove_avatar(&self, room_id: &RoomId) -> Result<()>;
    async fn set_join_rule(&self, room_id: &RoomId, rule: &JoinRule) -> Result<()>;
    async fn set_history_readers(&self, room_id: &RoomId, readers: HistoryReaders) -> Result<()>;
    async fn turn_on_encryption(&self, room_id: &RoomId) -> Result<()>;
    async fn give_role(&self, room_id: &RoomId, user_id: &UserId, role: GivenRole) -> Result<()>;
    async fn require_role(
        &self,
        room_id: &RoomId,
        permission: Permission,
        role: MemberRole,
    ) -> Result<()>;
}

#[async_trait]
pub trait RoomAddressPort: Send + Sync {
    async fn server_addresses(&self, room_id: &RoomId) -> Result<ServerAddresses>;
    async fn create_address(&self, room_id: &RoomId, alias: &str) -> AddressResult;
    async fn delete_address(&self, alias: &str) -> Result<()>;
    async fn publish_address(
        &self,
        room_id: &RoomId,
        change: &AddressChange,
    ) -> Result<RoomAddresses>;
    async fn set_listed(&self, room_id: &RoomId, listed: bool) -> ListingResult;
}

#[async_trait]
pub trait OutsiderPort: Send + Sync {
    async fn follow_outsiders(
        &self,
        room_id: &RoomId,
        kind: OutsiderKind,
        listed_tx: mpsc::Sender<Result<Vec<Outsider>>>,
    ) -> Result<()>;
    async fn decide(&self, room_id: &RoomId, user_id: &UserId, decision: Decision) -> InviteResult;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
}

#[async_trait]
pub trait UserInfoPort: Send + Sync {
    async fn profile(&self, room_id: Option<&RoomId>, user_id: &UserId) -> Result<UserProfile>;
    async fn global_profile(&self, user_id: &UserId) -> Result<GlobalProfile>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
    async fn fetch_banner(&self, banner: &Banner) -> bool;
    async fn may_change_own_banner(&self) -> bool;
    async fn set_own_banner(&self, picked: &PickedAttachment) -> Result<Banner>;
    async fn remove_own_banner(&self) -> Result<()>;
    async fn start_dm(&self, user_id: &UserId) -> Result<RoomId>;
    async fn set_ignored(&self, user_id: &UserId, change: IgnoreChange) -> Result<()>;
    async fn follow_ignored(&self, ignored_tx: mpsc::Sender<Vec<UserId>>) -> Result<()>;
    async fn moderate(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
        action: Moderation,
        reason: Option<&str>,
    ) -> Result<()>;
    async fn follow_trust(&self, user_id: &UserId, trust_tx: mpsc::Sender<UserTrust>)
    -> Result<()>;
}

#[async_trait]
pub trait TimelinePort: Send + Sync {
    async fn subscribe_timeline(
        &self,
        room_id: &RoomId,
        focus: TimelineFocus,
        rows: RowFilter,
        timeline_tx: mpsc::Sender<TimelineUpdate>,
        cmd_rx: mpsc::UnboundedReceiver<TimelineCommand>,
        close: CancellationToken,
    ) -> Result<()>;
    async fn send_text(
        &self,
        conversation: &Conversation,
        body: &str,
        emotes: &[Emote],
        in_reply_to: Option<&str>,
        profile: Option<&SavedProfile>,
    ) -> Result<()>;
    async fn edit_message(&self, room_id: &RoomId, edit: &MessageEdit) -> Result<()>;
    async fn send_poll(&self, conversation: &Conversation, draft: &PollDraft) -> Result<()>;
    async fn send_attachment(
        &self,
        conversation: &Conversation,
        attachment: &OutgoingAttachment,
        abandon: CancellationToken,
    ) -> Result<AttachmentHandoff>;
    async fn resend(&self, room_id: &RoomId, local_id: &str) -> Result<()>;
    async fn discard_send(&self, room_id: &RoomId, local_id: &str) -> Result<()>;
    async fn delete_message(&self, room_id: &RoomId, event_id: &str) -> Result<()>;
}

#[async_trait]
pub trait ThreadsPort: Send + Sync {
    async fn follow_threads(
        &self,
        room_id: &RoomId,
        threads_tx: mpsc::Sender<ThreadSummaries>,
    ) -> Result<()>;
}

#[async_trait]
pub trait PinnedPort: Send + Sync {
    async fn subscribe_pinned(
        &self,
        room_id: &RoomId,
        pinned_tx: mpsc::Sender<Vec<PinnedMessage>>,
    ) -> Result<()>;
    async fn change_pin(&self, room_id: &RoomId, event_id: &str, change: PinChange) -> Result<()>;
}

#[async_trait]
pub trait MediaPort: Send + Sync {
    fn set_auto_load(&self, on: bool);
    async fn cache_usage(&self) -> Result<MediaUsage>;
    async fn clear_cache(&self, keep: Vec<PathBuf>) -> Result<MediaUsage>;
    async fn download_media(
        &self,
        room_id: &RoomId,
        event_id: &str,
        rendition: MediaRendition,
    ) -> Result<Vec<u8>>;
    async fn materialize_picture(&self, room_id: &RoomId, event_id: &str) -> MediaResult<PathBuf>;
    async fn materialize_mxc_picture(&self, mxc: &str) -> MediaResult<PathBuf>;
    async fn materialize_video(&self, room_id: &RoomId, event_id: &str) -> MediaResult<PathBuf>;
    async fn materialize_audio(
        &self,
        room_id: &RoomId,
        event_id: &str,
        need: WaveformNeed,
    ) -> Result<PathBuf>;
}

#[async_trait]
pub trait ServerRulesPort: Send + Sync {
    async fn follow(&self, rules_tx: mpsc::Sender<ServerRules>) -> Result<()>;
    async fn set_account_notifications(&self, on: bool) -> Result<()>;
    async fn set_room_default(&self, rooms: RoomClass, mode: RoomDefault) -> Result<()>;
    async fn add_keyword(&self, keyword: &Keyword) -> Result<()>;
    async fn remove_keyword(&self, keyword: &str) -> Result<()>;
}

#[async_trait]
pub trait ProfilePort: Send + Sync {
    async fn follow_profiles(&self, book_tx: mpsc::Sender<ProfileBook>) -> Result<()>;
    async fn follow_room_profiles(
        &self,
        room_id: &RoomId,
        book_tx: mpsc::Sender<ProfileBook>,
    ) -> Result<()>;
    async fn room_profiles(&self, room_id: &RoomId) -> Result<ProfileBook>;
    async fn set_room_default(&self, room_id: &RoomId, default: &DefaultProfile) -> Result<()>;
    async fn save_profile(&self, write: &ProfileWrite) -> Result<()>;
    async fn remove_profile(&self, id: &str) -> Result<()>;
    async fn upload_avatar(&self, picked: &PickedAttachment) -> Result<String>;
    async fn fetch_avatars(&self, mxcs: &[String]) -> usize;
}

#[derive(Debug, Default)]
pub struct PackCatalog {
    pub packs: Vec<ImagePack>,
    pub room_encrypted: bool,
}

#[async_trait]
pub trait ImagePackPort: Send + Sync {
    async fn catalog(&self, room_id: &RoomId) -> Result<PackCatalog>;
    async fn prefetch(&self, mxcs: &[String]) -> usize;
    async fn send_sticker(
        &self,
        conversation: &Conversation,
        pack: &PackId,
        shortcode: &str,
        in_reply_to: Option<&str>,
        profile: Option<&SavedProfile>,
    ) -> Result<()>;
    async fn set_global(&self, pack: &PackId, global: bool) -> Result<()>;
}

#[async_trait]
pub trait VerificationPort: Send + Sync {
    async fn listen_for_verification(
        &self,
        tx: mpsc::UnboundedSender<VerificationEvent>,
    ) -> Result<()>;
    async fn verify_this_session(&self) -> Result<()>;
    async fn verify_own_session(&self, device_id: &str, name: &str) -> Result<()>;
    async fn verify_user(&self, user_id: &UserId) -> Result<()>;
    async fn accept_verification(&self) -> Result<()>;
    async fn confirm_verification(&self) -> Result<()>;
    async fn reject_verification(&self) -> Result<()>;
    async fn cancel_verification(&self) -> Result<()>;
}

#[async_trait]
pub trait IdentityPort: Send + Sync {
    async fn follow_room(
        &self,
        room_id: &RoomId,
        alerts_tx: mpsc::Sender<Vec<RoomAlert>>,
    ) -> Result<()>;
    async fn follow_own(&self, own_tx: mpsc::Sender<OwnIdentity>) -> Result<()>;
    async fn pin_identity(&self, user_id: &UserId) -> Result<()>;
    async fn withdraw_verification(&self, user_id: &UserId) -> Result<()>;
    async fn acknowledge_own_reset(&self) -> Result<()>;
}

#[async_trait]
pub trait EncryptionPort: Send + Sync {
    async fn follow(&self, state_tx: mpsc::Sender<AccountEncryption>) -> Result<()>;
    async fn set_up_identity(&self, auth: Option<&AuthAnswer>) -> Result<IdentityOutcome>;
    async fn recover(&self, key: &RecoveryKey) -> Result<RecoveryAttempt>;
    async fn enable_recovery(&self) -> Result<RecoverySetup>;
    async fn change_recovery_key(&self) -> Result<RecoveryKey>;
    async fn reset_identity(&self) -> Result<Guarded>;
    async fn finish_identity_reset(&self, auth: &AuthAnswer) -> Result<Guarded>;
    async fn abandon_identity_reset(&self);
    async fn export_room_keys(&self, path: &Path, passphrase: &KeyPassphrase) -> Result<usize>;
    async fn import_room_keys(&self, path: &Path, passphrase: &KeyPassphrase) -> Result<KeyImport>;
}

#[async_trait]
pub trait AccountPort: Send + Sync {
    async fn facts(&self) -> AccountFacts;
    async fn follow_sessions(&self, sessions_tx: mpsc::Sender<OwnSessions>) -> Result<()>;
    async fn rename_session(&self, device_id: &str, name: &str) -> Result<()>;
    async fn sign_out_session(&self, device_id: &str, auth: Option<&AuthAnswer>)
    -> Result<Guarded>;
    async fn change_password(
        &self,
        password: &AccountPassword,
        sign_out_others: bool,
        auth: Option<&AuthAnswer>,
    ) -> Result<Guarded>;
    async fn deactivate(&self, erase: bool, auth: Option<&AuthAnswer>) -> Result<Guarded>;
    async fn page(&self, page: &AccountPage) -> Option<LauncherSafeUrl>;
    async fn logout_risks(&self) -> LogoutRisks;
}

#[async_trait]
pub trait SessionPort: Send + Sync {
    async fn subscribe_session_changes(
        &self,
        session_tx: mpsc::UnboundedSender<Session>,
    ) -> Result<()>;
    async fn fetch_user_avatar(&self) -> Result<Option<PathBuf>>;
    async fn logout(&self) -> DeviceRemoval;
    async fn suspend(&self);
    async fn clear_store(&self) -> CleanupReport;
}
