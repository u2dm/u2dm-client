mod bus;
mod last_keeper;
mod manager;
mod prompts;
mod survey;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use futures_util::{FutureExt, StreamExt};
use secret_service::{EncryptionType, Error as ServiceError, Item, SecretService};
use tokio::sync::{Mutex, Notify, watch};
use tokio::time::{sleep, timeout};
use zbus::Error as BusError;
use zbus::names::OwnedUniqueName;

use self::bus::{Bus, KDE_WALLET, PromptEnd, SERVICE};
use self::last_keeper::LastKeeper;
use self::manager::Manager;
use self::prompts::Prompts;
use self::survey::{Request, Survey, Verdict, attributes_of};
use super::{
    KeyedAccounts, KeyringEntries, SESSION_KEY, SUPERSEDED_KEY, entry_error, passphrase_key,
};
use crate::domain::keyring::{
    ClosedKeyring, Keeper, KeyringService, KeyringStatus, KeyringTrouble, WhyClosed,
};
use crate::error::Result as AppResult;
use crate::ports::keyring::KeyringPort;

const APPLICATION_ATTRIBUTE: &str = "service";
const KEY_ATTRIBUTE: &str = "username";
const SECRET_CONTENT_TYPE: &str = "application/octet-stream";
const SESSION_LABEL: &str = "U2DM session";
const SUPERSEDED_LABEL: &str = "U2DM previous session";
const STORE_KEY_LABEL: &str = "U2DM encryption key";
const LAST_KEEPER_NOTE: &str = "keyring-service";
const IS_LOCKED: &str = "org.freedesktop.Secret.Error.IsLocked";
const SIGNALS_SETTLE: Duration = Duration::from_millis(200);
const CLOSED_POLL: Duration = Duration::from_secs(5);
const RECONNECT_WAIT: Duration = Duration::from_secs(5);
const UNLOCK_SETTLE: Duration = Duration::from_millis(100);
const UNLOCK_SETTLE_TRIES: usize = 10;
const SERVICE_SETTLE: Duration = Duration::from_millis(100);
const SERVICE_SETTLE_TRIES: usize = 5;

type Attempt<T> = Result<T, KeyringTrouble>;

struct Session {
    owner: OwnedUniqueName,
    service: SecretService<'static>,
}

struct Look {
    status: KeyringStatus,
    request: Option<Request>,
    survey: Option<Survey>,
}

impl Look {
    fn trouble(&self) -> KeyringTrouble {
        match &self.status {
            KeyringStatus::Closed(closed) => KeyringTrouble::Closed(closed.clone()),
            KeyringStatus::Open(_) | KeyringStatus::Unchecked => {
                KeyringTrouble::Failed("the keyring locked while it was read".to_owned())
            }
        }
    }

    fn into_answer(self) -> Result<(), ClosedKeyring> {
        match self.status {
            KeyringStatus::Closed(closed) => Err(closed),
            KeyringStatus::Open(_) | KeyringStatus::Unchecked => Ok(()),
        }
    }
}

pub(super) struct SecretServiceKeyring {
    keyed_accounts: KeyedAccounts,
    last_keeper: LastKeeper,
    status: watch::Sender<KeyringStatus>,
    looking: Mutex<()>,
    bus: Mutex<Option<Arc<Bus>>>,
    renewed: watch::Sender<()>,
    session: Mutex<Option<Arc<Session>>>,
    prompts: Prompts,
    refused_access: AtomicBool,
}

impl SecretServiceKeyring {
    pub(super) fn follow(data_dir: &Path, keyed_accounts: KeyedAccounts) -> Arc<Self> {
        let keyring = Arc::new(Self {
            keyed_accounts,
            last_keeper: LastKeeper::recall(data_dir.join(LAST_KEEPER_NOTE)),
            status: watch::Sender::default(),
            looking: Mutex::new(()),
            bus: Mutex::new(None),
            renewed: watch::Sender::default(),
            session: Mutex::new(None),
            prompts: Prompts::default(),
            refused_access: AtomicBool::new(false),
        });
        tokio::spawn(follow_changes(Arc::clone(&keyring)));
        keyring
    }

    async fn bus(&self) -> zbus::Result<Arc<Bus>> {
        let mut held = self.bus.lock().await;
        if let Some(bus) = held.as_ref() {
            return Ok(Arc::clone(bus));
        }
        let bus = Arc::new(Bus::connect().await?);
        *held = Some(Arc::clone(&bus));
        Ok(bus)
    }

    async fn drop_bus(&self) {
        *self.bus.lock().await = None;
        *self.session.lock().await = None;
        self.renewed.send_replace(());
    }

    async fn look(&self) -> Look {
        let _one_at_a_time = self.looking.lock().await;
        let mut look = match self.bus().await {
            Ok(bus) => self.survey(&bus).await,
            Err(e) => self.unanswered(None, &e).await,
        };
        self.show(&mut look).await;
        look
    }

    async fn show(&self, look: &mut Look) {
        let manager = self.manager_of(&look.status).await;
        if let Some(keeper) = look.status.keeper_mut() {
            keeper.manager = manager.map(|manager| manager.name);
        }
        self.publish(&look.status);
    }

    async fn manager_of(&self, status: &KeyringStatus) -> Option<Manager> {
        let service = status.service().or_else(|| self.last_keeper.service());
        Manager::installed_for(service).await
    }

    async fn survey(&self, bus: &Bus) -> Look {
        let survey = settled_survey(bus, &self.store_keys().await).await;
        let service = bus.service().await;
        match survey {
            Ok(survey) => {
                if survey.finds_entries() {
                    self.last_keeper.remember(service).await;
                }
                surveyed(service, survey)
            }
            Err(e) => self.unanswered(service, &e).await,
        }
    }

    async fn unanswered(&self, service: Option<KeyringService>, error: &BusError) -> Look {
        if bus::lost_the_bus(error) {
            self.drop_bus().await;
        }
        tracing::debug!("the keyring could not be read: {error}");
        let why = if bus::is_not_running(error) {
            WhyClosed::Missing
        } else {
            WhyClosed::Unreadable(error.to_string())
        };
        let keeper = Keeper {
            service,
            ..Keeper::default()
        };
        Look {
            status: KeyringStatus::Closed(ClosedKeyring { why, keeper }),
            request: None,
            survey: None,
        }
    }

    async fn look_starting_one(&self) -> Look {
        if let Ok(bus) = self.bus().await
            && bus.owner().await.is_err()
        {
            self.start_one(&bus).await;
        }
        self.look().await
    }

    async fn start_one(&self, bus: &Bus) {
        let keeps_accounts = !(self.keyed_accounts)().await.is_empty();
        for name in startable(keeps_accounts, self.last_keeper.service()) {
            if bus.start(name).await && serves(bus).await {
                return;
            }
        }
    }

    async fn store_keys(&self) -> Vec<String> {
        (self.keyed_accounts)()
            .await
            .iter()
            .map(passphrase_key)
            .collect()
    }

    fn publish(&self, status: &KeyringStatus) {
        self.status.send_if_modified(|shown| {
            if shown == status {
                return false;
            }
            tracing::info!("{status}");
            shown.clone_from(status);
            true
        });
    }

    async fn is_granted(&self, request: &Request, service: Option<KeyringService>) -> bool {
        let Ok(bus) = self.bus().await else {
            return false;
        };
        let mut status = self.status.subscribe();
        let opened_otherwise = async { status.wait_for(KeyringStatus::is_open).await.is_ok() };
        tokio::select! {
            end = self.prompts.ask(bus, request, service) => end == PromptEnd::Accepted,
            opened = opened_otherwise => opened,
        }
    }

    async fn look_after(&self, answered: &Request) -> Look {
        for _ in 1..UNLOCK_SETTLE_TRIES {
            let look = self.look().await;
            if look.request.as_ref() != Some(answered) {
                return look;
            }
            sleep(UNLOCK_SETTLE).await;
        }
        self.look().await
    }

    async fn forget_refused_access(&self) {
        if self.refused_access.swap(false, Ordering::Relaxed) {
            self.drop_bus().await;
        }
    }

    async fn session(&self) -> Attempt<Arc<Session>> {
        let bus = self.bus().await.map_err(|e| failed(&e))?;
        let owner = bus.owner().await.map_err(|e| failed(&e))?;
        let mut held = self.session.lock().await;
        if let Some(session) = held.as_ref().filter(|session| session.owner == owner) {
            return Ok(Arc::clone(session));
        }
        let service = SecretService::connect_with_existing(EncryptionType::Dh, bus.connection())
            .await
            .map_err(|e| failed(&e))?;
        let session = Arc::new(Session { owner, service });
        *held = Some(Arc::clone(&session));
        Ok(session)
    }

    async fn searchable(&self) -> Attempt<(Look, Arc<Session>)> {
        let look = self.look().await;
        if !look.survey.as_ref().is_some_and(Survey::can_be_searched) {
            return Err(look.trouble());
        }
        let session = self.session().await?;
        Ok((look, session))
    }

    async fn trouble_with(&self, error: &ServiceError) -> KeyringTrouble {
        if is_locked(error) {
            return self.look().await.trouble();
        }
        failed(error)
    }

    async fn read_entry(&self, key: &str) -> Attempt<Option<String>> {
        let (look, session) = self.searchable().await?;
        let Some(item) = find(&look, &session, key).await? else {
            return Ok(None);
        };
        let secret = match item.get_secret().await {
            Ok(secret) => secret,
            Err(e) => return Err(self.trouble_with(&e).await),
        };
        String::from_utf8(secret).map(Some).map_err(|e| failed(&e))
    }

    async fn write_entry(&self, key: &str, secret: &str) -> Attempt<()> {
        let (look, session) = self.searchable().await?;
        let written = match find(&look, &session, key).await? {
            Some(item) => {
                item.set_secret(secret.as_bytes(), SECRET_CONTENT_TYPE)
                    .await
            }
            None => create(&look, &session, key, secret).await?,
        };
        match written {
            Ok(()) => Ok(()),
            Err(e) => Err(self.trouble_with(&e).await),
        }
    }

    async fn remove_entry(&self, key: &str) -> Attempt<()> {
        let (look, session) = self.searchable().await?;
        let Some(item) = find(&look, &session, key).await? else {
            return Ok(());
        };
        match item.delete().await {
            Ok(()) => Ok(()),
            Err(e) => Err(self.trouble_with(&e).await),
        }
    }
}

#[async_trait]
impl KeyringPort for SecretServiceKeyring {
    fn status(&self) -> watch::Receiver<KeyringStatus> {
        self.status.subscribe()
    }

    fn tells_status(&self) -> bool {
        true
    }

    fn last_keeper(&self) -> Option<KeyringService> {
        self.last_keeper.service()
    }

    async fn check(&self) -> Result<(), ClosedKeyring> {
        self.look_starting_one().await.into_answer()
    }

    async fn open(&self) -> Result<(), ClosedKeyring> {
        self.forget_refused_access().await;
        let mut look = self.look_starting_one().await;
        while let Some(request) = look.request.take() {
            if !self.is_granted(&request, look.status.service()).await {
                let refused_access = matches!(request, Request::AllowAccess(_));
                self.refused_access.store(refused_access, Ordering::Relaxed);
                return self.look().await.into_answer();
            }
            look = self.look_after(&request).await;
            if look.request.as_ref() == Some(&request) {
                tracing::warn!("the keyring stayed closed after its prompt was accepted");
                break;
            }
        }
        look.into_answer()
    }

    async fn open_manager(&self) {
        let status = self.status.borrow().clone();
        let Some(manager) = self.manager_of(&status).await else {
            tracing::warn!("the application that manages the keyring is no longer installed");
            self.look().await;
            return;
        };
        match manager.launch() {
            Ok(()) => tracing::info!("{name} opens", name = manager.name),
            Err(e) => tracing::warn!("{name} could not be opened: {e}", name = manager.name),
        }
    }
}

#[async_trait]
impl KeyringEntries for SecretServiceKeyring {
    async fn read(&self, key: &str) -> AppResult<Option<String>> {
        self.read_entry(key).await.map_err(|e| entry_error(key, e))
    }

    async fn write(&self, key: &str, secret: &str) -> AppResult<()> {
        self.write_entry(key, secret)
            .await
            .map_err(|e| entry_error(key, e))
    }

    async fn remove(&self, key: &str) -> AppResult<()> {
        self.remove_entry(key)
            .await
            .map_err(|e| entry_error(key, e))
    }
}

async fn follow_changes(keyring: Arc<SecretServiceKeyring>) {
    let mut renewed = keyring.renewed.subscribe();
    loop {
        renewed.mark_unchanged();
        let changes = match keyring.bus().await {
            Ok(bus) => bus.changes().await,
            Err(e) => Err(e),
        };
        match changes {
            Ok(changes) => follow_bus(&keyring, changes, &mut renewed).await,
            Err(e) => {
                let mut look = keyring.unanswered(None, &e).await;
                keyring.show(&mut look).await;
                sleep(RECONNECT_WAIT).await;
            }
        }
    }
}

async fn follow_bus(
    keyring: &SecretServiceKeyring,
    mut changes: BoxStream<'static, ()>,
    renewed: &mut watch::Receiver<()>,
) {
    let nudge = Notify::new();
    let until_the_bus_is_lost = async {
        while changes.next().await.is_some() {
            nudge.notify_one();
        }
    };
    tokio::select! {
        () = until_the_bus_is_lost => keyring.drop_bus().await,
        () = look_after_each_nudge(keyring, &nudge) => {}
        _ = renewed.changed() => {}
    }
}

async fn look_after_each_nudge(keyring: &SecretServiceKeyring, nudge: &Notify) {
    loop {
        let status = keyring.look().await.status;
        if waits_quietly(&status) {
            nudge.notified().await;
        } else if timeout(CLOSED_POLL, nudge.notified()).await.is_err() {
            continue;
        }
        sleep(SIGNALS_SETTLE).await;
        nudge.notified().now_or_never();
    }
}

fn startable(keeps_accounts: bool, last_keeper: Option<KeyringService>) -> Vec<&'static str> {
    match last_keeper.filter(|_| keeps_accounts) {
        Some(KeyringService::KdeWallet) => KDE_WALLET.to_vec(),
        Some(KeyringService::KeePassXc) => Vec::new(),
        None if !keeps_accounts && bus::is_kde_session() => {
            [KDE_WALLET.as_slice(), &[SERVICE]].concat()
        }
        Some(KeyringService::GnomeKeyring) | None => vec![SERVICE],
    }
}

async fn serves(bus: &Bus) -> bool {
    for _ in 1..SERVICE_SETTLE_TRIES {
        if bus.owner().await.is_ok() {
            return true;
        }
        sleep(SERVICE_SETTLE).await;
    }
    bus.owner().await.is_ok()
}

async fn settled_survey(bus: &Bus, store_keys: &[String]) -> zbus::Result<Survey> {
    for _ in 1..SERVICE_SETTLE_TRIES {
        match Survey::take(bus, store_keys).await {
            Err(e) if bus::is_starting_or_stopping(&e) => sleep(SERVICE_SETTLE).await,
            survey => return survey,
        }
    }
    Survey::take(bus, store_keys).await
}

fn waits_quietly(status: &KeyringStatus) -> bool {
    match status {
        KeyringStatus::Open(_) => true,
        KeyringStatus::Closed(closed) => closed.why == WhyClosed::Missing,
        KeyringStatus::Unchecked => false,
    }
}

fn surveyed(service: Option<KeyringService>, survey: Survey) -> Look {
    let (status, request) = match survey.verdict() {
        Verdict::Open { keyring } => {
            let keeper = Keeper {
                service,
                keyring: Some(keyring),
                manager: None,
            };
            (KeyringStatus::Open(keeper), None)
        }
        Verdict::Closed {
            why,
            keyring,
            request,
        } => {
            let keeper = Keeper {
                service,
                keyring,
                manager: None,
            };
            let closed = ClosedKeyring { why, keeper };
            let request = closed.can_be_asked().then_some(request);
            (KeyringStatus::Closed(closed), request)
        }
    };
    Look {
        status,
        request,
        survey: Some(survey),
    }
}

async fn find<'a>(look: &Look, session: &'a Session, key: &str) -> Attempt<Option<Item<'a>>> {
    let mut found = session
        .service
        .search_items(attributes_of(key))
        .await
        .map_err(|e| failed(&e))?;
    if found.unlocked.len() > 1 {
        return Err(KeyringTrouble::Failed(format!(
            "{count} entries match",
            count = found.unlocked.len()
        )));
    }
    if let Some(item) = found.unlocked.pop() {
        return Ok(Some(item));
    }
    let hidden = look.survey.as_ref().is_some_and(Survey::hides_a_store_key);
    if hidden || !found.locked.is_empty() {
        return Err(look.trouble());
    }
    Ok(None)
}

async fn create(
    look: &Look,
    session: &Session,
    key: &str,
    secret: &str,
) -> Attempt<Result<(), ServiceError>> {
    let Some(home) = look.survey.as_ref().and_then(Survey::home_path) else {
        return Err(look.trouble());
    };
    let created = async {
        session
            .service
            .get_collection_by_path(home.clone())
            .await?
            .create_item(
                label_of(key),
                attributes_of(key),
                secret.as_bytes(),
                true,
                SECRET_CONTENT_TYPE,
            )
            .await
            .map(drop)
    };
    Ok(created.await)
}

fn label_of(key: &str) -> &'static str {
    match key {
        SESSION_KEY => SESSION_LABEL,
        SUPERSEDED_KEY => SUPERSEDED_LABEL,
        _ => STORE_KEY_LABEL,
    }
}

fn is_locked(error: &ServiceError) -> bool {
    match error {
        ServiceError::Locked => true,
        ServiceError::Zbus(BusError::MethodError(name, ..)) => name.as_str() == IS_LOCKED,
        _ => false,
    }
}

fn failed(error: &impl ToString) -> KeyringTrouble {
    KeyringTrouble::Failed(error.to_string())
}
