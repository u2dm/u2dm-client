mod banner_port;
mod call_ports;
mod crypto_ports;
mod media_ports;
mod outsider_port;
mod people_ports;
mod profile_port;
mod room_address_port;
mod room_edit_port;
mod room_ports;
mod rule_ports;
mod sync_ports;
mod thread_port;
mod timeline_port;
mod timeline_tasks;
mod upgrade_port;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokio::sync::{mpsc, watch};
use url::Url;

use super::account::AccountBook;
use super::encryption::EncryptionBook;
use super::identity::IdentityBook;
use super::{
    data, login, logout, media, powers, presence, receipts, saved_profiles, settings, sync, tokens,
    typing, user_info,
};
use crate::adapters::draft_size::RoomFacts;
use crate::adapters::markdown::RoomMentions;
use crate::domain::account::AccountScope;
use crate::domain::auth::{AuthMethod, LoginCredentials, OAuthLoginData, ServerInfo, Session};
use crate::domain::banner::Banner;
use crate::domain::departure::Removal;
use crate::domain::event_size::{Encryption, EventIds};
use crate::domain::invite::Invite;
use crate::domain::link::LauncherSafeUrl;
use crate::domain::message::TimelineMessage;
use crate::domain::room::{Room, RoomId, Space};
use crate::domain::room_addresses::ServerAddresses;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::RoomSettings;
use crate::domain::settings::RowFilter;
use crate::domain::sync::SyncEvent;
use crate::domain::thread::Conversation;
use crate::domain::timeline::TimelineUpdate;
use crate::domain::user_info::RoomMembership;
use crate::domain::verification::VerificationEvent;
use crate::error::{AppError, Result};
use crate::ports::matrix::{
    AuthPort, AuthenticatedSession, CleanupReport, DeviceRemoval, InterruptedLogin,
    LocalDataOwnership, ProgressSink, RestoreOutcome, RestoreStep, SessionPort, StoreAdoption,
    SyncSink,
};

pub struct DemoMatrix;

#[async_trait]
impl AuthPort for DemoMatrix {
    async fn discover_auth(&self, homeserver: &str, _passphrase: &str) -> Result<ServerInfo> {
        login::pause().await;
        let (auth_methods, unsupported_flows) = login::requested().map_or_else(
            || (vec![AuthMethod::Password], Vec::new()),
            |demo| (demo.methods.clone(), demo.unsupported_flows.clone()),
        );
        Ok(ServerInfo {
            auth_methods,
            unsupported_flows,
            homeserver_url: format!("https://{homeserver}"),
            sync: sync::support(),
        })
    }

    async fn login_password(&self, _creds: LoginCredentials) -> Result<Session> {
        tracing::info!("demo: the homeserver checks the password");
        login::pause().await;
        Ok(data::session())
    }

    async fn login_oauth_start(&self) -> Result<OAuthLoginData> {
        demo_oauth_start().await
    }

    async fn login_oauth_finish(&self) -> Result<Session> {
        unavailable_if(!login::oauth_succeeds(), "OAuth login")?;
        login::pause().await;
        Ok(oauth_session())
    }

    async fn adopt_session(
        &self,
        session: &Session,
        _passphrase: &str,
    ) -> Result<Box<dyn StoreAdoption>> {
        login::pause().await;
        Ok(Box::new(DemoAdoption {
            session: session.clone(),
            txn: "demo".to_owned(),
        }))
    }

    async fn cancel_oauth(&self) {}

    async fn restore_session(
        &self,
        session: &Session,
        _passphrase: &str,
        on_progress: ProgressSink,
    ) -> Result<RestoreOutcome> {
        for step in [RestoreStep::Connecting, RestoreStep::RestoringAuth] {
            on_progress(step);
            login::pause().await;
        }
        if login::identity_diverged() {
            tracing::info!(
                "demo mode: the homeserver publishes another signing key for this device"
            );
            return Ok(RestoreOutcome::Diverged(logout::answer().await));
        }
        Ok(RestoreOutcome::Restored(Box::new(authenticated(
            session.clone(),
        ))))
    }

    async fn reauthenticate(
        &self,
        prior: &Session,
        _passphrase: &str,
        _creds: LoginCredentials,
    ) -> Result<AuthenticatedSession> {
        login::pause().await;
        Ok(authenticated(prior.clone()))
    }

    async fn reauth_oauth_start(
        &self,
        _prior: &Session,
        _passphrase: &str,
    ) -> Result<OAuthLoginData> {
        demo_oauth_start().await
    }

    async fn reauth_oauth_finish(&self, prior: &Session) -> Result<AuthenticatedSession> {
        unavailable_if(!login::oauth_succeeds(), "OAuth login")?;
        login::pause().await;
        Ok(authenticated(prior.clone()))
    }

    fn local_data_ownership(&self) -> LocalDataOwnership {
        LocalDataOwnership::Exclusive
    }

    async fn keeps_account_data(&self) -> bool {
        login::keeps_account_data()
    }

    async fn keyed_accounts(&self) -> Vec<AccountScope> {
        if login::keeps_account_data() {
            vec![AccountScope::from_session(&data::session())]
        } else {
            Vec::new()
        }
    }

    async fn interrupted_logins(&self) -> Result<Vec<InterruptedLogin>> {
        Ok(Vec::new())
    }

    async fn unwind_login(&self, _txn: &str) -> CleanupReport {
        CleanupReport::default()
    }

    async fn settle_login(&self, _txn: &str) -> CleanupReport {
        CleanupReport::default()
    }

    async fn mark_rolled_back(&self, _txn: &str) -> Result<()> {
        Ok(())
    }

    async fn forget_login(&self, _txn: &str) {}
}

struct DemoAdoption {
    session: Session,
    txn: String,
}

#[async_trait]
impl StoreAdoption for DemoAdoption {
    fn transaction(&self) -> &str {
        &self.txn
    }

    async fn credentials_staged(&self) -> Result<()> {
        Ok(())
    }

    async fn credentials_written(&self) -> Result<()> {
        Ok(())
    }

    async fn rolling_back(&self) -> Result<()> {
        Ok(())
    }

    async fn logout(&self) -> DeviceRemoval {
        logout::answer().await
    }

    async fn commit(self: Box<Self>) -> AuthenticatedSession {
        authenticated(self.session)
    }

    async fn unwind(self: Box<Self>) -> CleanupReport {
        CleanupReport::default()
    }
}

fn oauth_session() -> Session {
    Session {
        client_id: Some("demo-oauth-client".to_owned()),
        ..data::session()
    }
}

fn authenticated(session: Session) -> AuthenticatedSession {
    let authed = Arc::new(DemoAuthed {
        signed_in: Some(session.clone()),
        ..DemoAuthed::default()
    });
    let sync = Arc::clone(&authed);
    let timeline = Arc::clone(&authed);
    let pinned = Arc::clone(&authed);
    let threads = Arc::clone(&authed);
    let media = Arc::clone(&authed);
    let server_rules = Arc::clone(&authed);
    let profiles = Arc::clone(&authed);
    let verification = Arc::clone(&authed);
    let identity = Arc::clone(&authed);
    let encryption = Arc::clone(&authed);
    let space_order = Arc::clone(&authed);
    let space_index = Arc::clone(&authed);
    let invites = Arc::clone(&authed);
    let leaves = Arc::clone(&authed);
    let upgrades = Arc::clone(&authed);
    let room_previews = Arc::clone(&authed);
    let room_creation = Arc::clone(&authed);
    let invite_people = Arc::clone(&authed);
    let typing = Arc::clone(&authed);
    let presence = Arc::clone(&authed);
    let call_signals = Arc::clone(&authed);
    let rtc_membership = Arc::clone(&authed);
    let push = Arc::clone(&authed);
    let room_info = Arc::clone(&authed);
    let room_banners = Arc::clone(&authed);
    let room_edit = Arc::clone(&authed);
    let room_addresses = Arc::clone(&authed);
    let outsiders = Arc::clone(&authed);
    let user_info = Arc::clone(&authed);
    let image_packs = Arc::clone(&authed);
    let account = Arc::clone(&authed);
    AuthenticatedSession {
        session,
        sync,
        timeline,
        pinned,
        threads,
        media,
        server_rules,
        profiles,
        verification,
        identity,
        encryption,
        space_order,
        space_index,
        invites,
        leaves,
        upgrades,
        room_previews,
        room_creation,
        invite_people,
        typing,
        presence,
        call_signals,
        rtc_membership,
        push,
        room_info,
        room_banners,
        room_edit,
        room_addresses,
        outsiders,
        user_info,
        image_packs,
        account,
        lifecycle: authed,
    }
}

struct ActiveRoom {
    conversation: Conversation,
    live: bool,
    rows: RowFilter,
    timeline_tx: mpsc::Sender<TimelineUpdate>,
    messages: Vec<TimelineMessage>,
    prepended: usize,
    receipts: Vec<receipts::Receipt>,
}

impl ActiveRoom {
    fn room_id(&self) -> &RoomId {
        &self.conversation.room_id
    }

    fn goes_on_with(&self, message: &TimelineMessage) -> bool {
        self.live
            && (self.conversation.thread.is_none()
                || self.conversation.thread == message.thread_root)
    }
}

type SharedActiveRoom = Arc<Mutex<Option<ActiveRoom>>>;

#[derive(Default, Clone)]
struct RoomLists {
    joined: Vec<RoomId>,
    overrides: data::RoomOverrides,
}

impl RoomLists {
    fn rooms(&self) -> Vec<Arc<Room>> {
        data::rooms_with(&self.joined, &self.overrides)
    }

    fn spaces(&self) -> Vec<Space> {
        data::spaces_with(&self.joined, &self.overrides)
    }

    fn invites(&self) -> Vec<Arc<Invite>> {
        data::invites_with(&self.joined, &self.overrides)
    }

    fn removals(&self) -> Vec<Arc<Removal>> {
        data::removals_with(&self.overrides)
    }
}

fn current_lists(lists: &Mutex<RoomLists>) -> RoomLists {
    lists.lock().map(|lists| lists.clone()).unwrap_or_default()
}

#[derive(Clone, Copy)]
enum ListKind {
    Removals,
    Rooms,
    Invites,
    Spaces,
}

impl ListKind {
    const fn edited_kind(self) -> RoomKind {
        match self {
            Self::Spaces => RoomKind::Space,
            Self::Rooms | Self::Invites | Self::Removals => RoomKind::Room,
        }
    }
}

const EVERY_LIST: [ListKind; 4] = [
    ListKind::Removals,
    ListKind::Rooms,
    ListKind::Invites,
    ListKind::Spaces,
];

fn announce_lists(sink: &SyncSink, lists: &Mutex<RoomLists>, kinds: &[ListKind]) {
    let Ok(lists) = lists.lock() else {
        return;
    };
    for kind in kinds {
        sink(match kind {
            ListKind::Removals => SyncEvent::Removals(lists.removals().into()),
            ListKind::Rooms => SyncEvent::Rooms(lists.rooms().into()),
            ListKind::Invites => SyncEvent::Invites(lists.invites().into()),
            ListKind::Spaces => SyncEvent::Spaces(lists.spaces().into()),
        });
    }
}

#[derive(Default, Clone, PartialEq, Eq)]
enum OutgoingFlow {
    #[default]
    None,
    Session,
    OwnSession(String),
    Person(String),
}

#[derive(Default)]
struct DemoAuthed {
    signed_in: Option<Session>,
    active: SharedActiveRoom,
    sent: AtomicU64,
    own_sends: Mutex<HashMap<RoomId, Vec<TimelineMessage>>>,
    arrived: Mutex<HashMap<RoomId, Vec<TimelineMessage>>>,
    verification_tx: Mutex<Option<mpsc::UnboundedSender<VerificationEvent>>>,
    sas_started: Arc<AtomicBool>,
    outgoing: Arc<Mutex<OutgoingFlow>>,
    flows: Arc<AtomicU64>,
    sync_sink: Mutex<Option<SyncSink>>,
    lists: Arc<Mutex<RoomLists>>,
    pin_boards: Mutex<HashMap<RoomId, watch::Sender<Vec<String>>>>,
    banner_boards: Mutex<HashMap<RoomId, watch::Sender<Option<Banner>>>>,
    settings_boards: Mutex<HashMap<RoomId, watch::Sender<RoomSettings>>>,
    server_addresses: Mutex<HashMap<RoomId, ServerAddresses>>,
    deleted: Arc<Mutex<HashSet<String>>>,
    thread_news: watch::Sender<u64>,
    ignored: user_info::IgnoreList,
    memberships: Mutex<HashMap<(RoomId, String), RoomMembership>>,
    creations: AtomicU64,
    shared_packs: Mutex<HashMap<String, bool>>,
    identity: IdentityBook,
    encryption: EncryptionBook,
    account: Arc<AccountBook>,
    verified_people: user_info::VerifiedPeople,
    typing_notices: typing::NoticeClock,
    presence: presence::PresenceBook,
    server_rules: settings::RulesBook,
    saved_profiles: saved_profiles::SavedBook,
    room_profiles: saved_profiles::RoomBooks,
}

#[async_trait]
impl SessionPort for DemoAuthed {
    async fn subscribe_session_changes(
        &self,
        session_tx: mpsc::UnboundedSender<Session>,
    ) -> Result<()> {
        if let Some(signed_in) = &self.signed_in {
            tokens::follow(signed_in, &session_tx).await;
        }
        Ok(())
    }

    async fn fetch_user_avatar(&self) -> Result<Option<PathBuf>> {
        Ok(media::user_avatar_path())
    }

    async fn logout(&self) -> DeviceRemoval {
        logout::answer().await
    }

    async fn suspend(&self) {}

    async fn clear_store(&self) -> CleanupReport {
        CleanupReport::default()
    }
}

async fn demo_oauth_start() -> Result<OAuthLoginData> {
    let page = login::sign_in_page().ok_or_else(|| unavailable("OAuth login"))?;
    login::pause().await;
    let page = Url::parse(page).map_err(AppError::other)?;
    Ok(OAuthLoginData {
        auth_url: LauncherSafeUrl::sign_in_page(page)?,
    })
}

impl DemoAuthed {
    fn room_is_encrypted(&self, room_id: &RoomId) -> bool {
        current_lists(&self.lists)
            .rooms()
            .iter()
            .any(|room| room.id == *room_id && room.is_encrypted)
    }

    fn with_room_facts<T>(
        &self,
        conversation: &Conversation,
        measure: impl FnOnce(&RoomFacts<'_>) -> T,
    ) -> T {
        let Conversation { room_id, thread } = conversation;
        let session = data::session();
        measure(&RoomFacts {
            room_id: room_id.as_ref(),
            thread: thread.as_deref(),
            sender: &session.user_id,
            device_id: &session.device_id,
            encryption: Encryption::when(self.room_is_encrypted(room_id)),
            event_ids: EventIds::Hashed,
            room_mentions: RoomMentions::when(powers::messages().notify_room),
        })
    }
}

fn unavailable(action: &str) -> AppError {
    AppError::Other(format!("{action} is not available in demo mode"))
}

fn unavailable_if(refused: bool, action: &str) -> Result<()> {
    if refused {
        return Err(unavailable(action));
    }
    Ok(())
}
