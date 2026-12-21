use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use matrix_sdk::Client;
use matrix_sdk::ruma::api::client::profile::get_profile;
use matrix_sdk::ruma::{MxcUri, OwnedUserId};
use serde::Deserialize;
use serde_json::Value as JsonValue;
use tokio::sync::OnceCell;

use crate::domain::banner::Banner;
use crate::domain::user_info::ProfileBanner;

const PRONOUNS_FIELD: &str = "m.pronouns";
const PRONOUNS_FIELD_UNSTABLE: &str = "io.fsky.nyx.pronouns";
pub(super) const PROFILE_BANNER_FIELD: &str = "m.banner_url";
pub(super) const PROFILE_BANNER_FIELD_UNSTABLE: &str = "chat.commet.profile_banner";
const MAX_CACHED_SENDERS: usize = 512;
const FAILURE_COOLDOWN: Duration = Duration::from_mins(5);

#[derive(Deserialize)]
struct PronounSet {
    summary: String,
}

struct FetchFailed;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CachedProfile {
    pub(super) pronouns: Vec<String>,
    pub(super) banner: Option<Banner>,
}

impl CachedProfile {
    pub(super) fn of(profile: &get_profile::v3::Response) -> Self {
        Self {
            pronouns: pronouns_of(profile),
            banner: banner_of(profile),
        }
    }
}

struct SenderEntry {
    cell: Arc<OnceCell<CachedProfile>>,
    failed_at: Option<Instant>,
}

impl SenderEntry {
    fn read(profile: CachedProfile) -> Self {
        Self {
            cell: Arc::new(OnceCell::new_with(Some(profile))),
            failed_at: None,
        }
    }

    fn value(&self) -> Option<CachedProfile> {
        self.cell.get().cloned()
    }

    fn in_cooldown(&self) -> bool {
        self.failed_at
            .is_some_and(|failed_at| failed_at.elapsed() < FAILURE_COOLDOWN)
    }
}

enum Acquire {
    Resolved(CachedProfile),
    Skip,
    Fetch(Arc<OnceCell<CachedProfile>>),
}

#[derive(Default)]
struct ProfileStore {
    senders: HashMap<String, SenderEntry>,
    insertion_order: VecDeque<String>,
}

impl ProfileStore {
    fn insert(&mut self, sender: &str, entry: SenderEntry) {
        if self.senders.insert(sender.to_owned(), entry).is_some() {
            return;
        }
        self.insertion_order.push_back(sender.to_owned());
        while self.insertion_order.len() > MAX_CACHED_SENDERS {
            if let Some(evicted) = self.insertion_order.pop_front() {
                self.senders.remove(&evicted);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct GlobalProfileCache {
    store: StdMutex<ProfileStore>,
}

impl GlobalProfileCache {
    pub(super) fn pronouns(&self, sender: &str) -> Vec<String> {
        self.read(sender)
            .map(|profile| profile.pronouns)
            .unwrap_or_default()
    }

    pub(super) fn banner(&self, user: &str) -> ProfileBanner {
        self.read(user).map_or(ProfileBanner::Unknown, |profile| {
            ProfileBanner::Known(profile.banner)
        })
    }

    pub(super) fn needs_fetch(&self, sender: &str) -> bool {
        self.store.lock().is_ok_and(|store| {
            store
                .senders
                .get(sender)
                .is_none_or(|entry| !entry.cell.initialized() && !entry.in_cooldown())
        })
    }

    pub(super) async fn resolve(&self, client: &Client, sender: &str) -> Vec<String> {
        let cell = match self.acquire(sender) {
            Acquire::Resolved(resolved) => return resolved.pronouns,
            Acquire::Skip => return Vec::new(),
            Acquire::Fetch(cell) => cell,
        };
        if let Ok(resolved) = cell.get_or_try_init(|| fetch_profile(client, sender)).await {
            resolved.pronouns.clone()
        } else {
            self.record_failure(sender);
            Vec::new()
        }
    }

    pub(super) fn remember(&self, user: &str, profile: CachedProfile) {
        if let Ok(mut store) = self.store.lock() {
            store.insert(user, SenderEntry::read(profile));
        }
    }

    pub(super) fn change_banner(&self, user: &str, banner: Option<Banner>) {
        if let Some(read) = self.read(user) {
            self.remember(user, CachedProfile { banner, ..read });
        }
    }

    fn read(&self, sender: &str) -> Option<CachedProfile> {
        let store = self.store.lock().ok()?;
        store.senders.get(sender).and_then(SenderEntry::value)
    }

    fn acquire(&self, sender: &str) -> Acquire {
        let Ok(mut store) = self.store.lock() else {
            return Acquire::Skip;
        };
        if let Some(entry) = store.senders.get(sender) {
            if let Some(resolved) = entry.value() {
                return Acquire::Resolved(resolved);
            }
            if entry.in_cooldown() {
                return Acquire::Skip;
            }
            return Acquire::Fetch(Arc::clone(&entry.cell));
        }
        let cell = Arc::new(OnceCell::new());
        store.insert(
            sender,
            SenderEntry {
                cell: Arc::clone(&cell),
                failed_at: None,
            },
        );
        Acquire::Fetch(cell)
    }

    fn record_failure(&self, sender: &str) {
        if let Ok(mut store) = self.store.lock()
            && let Some(entry) = store.senders.get_mut(sender)
        {
            entry.failed_at = Some(Instant::now());
        }
    }
}

async fn fetch_profile(client: &Client, sender: &str) -> Result<CachedProfile, FetchFailed> {
    let Ok(user_id) = OwnedUserId::try_from(sender) else {
        return Ok(CachedProfile::default());
    };

    let profile = match client.account().fetch_user_profile_of(&user_id).await {
        Ok(profile) => profile,
        Err(e) => {
            tracing::debug!("profile lookup failed for {sender}: {e}");
            return Err(FetchFailed);
        }
    };

    Ok(CachedProfile::of(&profile))
}

fn pronouns_of(profile: &get_profile::v3::Response) -> Vec<String> {
    profile
        .get(PRONOUNS_FIELD)
        .or_else(|| profile.get(PRONOUNS_FIELD_UNSTABLE))
        .map_or_else(Vec::new, summaries)
}

fn banner_of(profile: &get_profile::v3::Response) -> Option<Banner> {
    let url = match profile
        .get(PROFILE_BANNER_FIELD_UNSTABLE)
        .and_then(JsonValue::as_str)
    {
        Some(unstable) => unstable,
        None => profile.get(PROFILE_BANNER_FIELD)?.as_str()?,
    };
    <&MxcUri>::from(url).is_valid().then(|| Banner {
        mxc: url.to_owned(),
    })
}

fn summaries(value: &JsonValue) -> Vec<String> {
    if let Some(single) = value.as_str() {
        return vec![single.to_owned()];
    }
    match serde_json::from_value::<Vec<PronounSet>>(value.clone()) {
        Ok(sets) => sets.into_iter().map(|set| set.summary).collect(),
        Err(e) => {
            tracing::debug!("pronouns field is not a known shape: {e}");
            Vec::new()
        }
    }
}
