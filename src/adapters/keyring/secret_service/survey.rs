use zbus::Result;
use zbus::zvariant::OwnedObjectPath;

use super::bus::{Attributes, Bus, is_gone};
use super::{APPLICATION_ATTRIBUTE, KEY_ATTRIBUTE};
use crate::adapters::keyring::APPLICATION;
use crate::domain::keyring::WhyClosed;

struct Collection {
    path: OwnedObjectPath,
    label: String,
    locked: bool,
    lists_items: bool,
}

impl Collection {
    async fn read(bus: &Bus, path: OwnedObjectPath) -> Result<Self> {
        Ok(Self {
            label: bus.label(&path).await?,
            locked: bus.is_locked(&path).await?,
            lists_items: bus.lists_items(&path).await?,
            path,
        })
    }

    fn holds(&self, item: &OwnedObjectPath) -> bool {
        item.as_str()
            .strip_prefix(self.path.as_str())
            .is_some_and(|rest| rest.starts_with('/'))
    }

    fn may_hide_items(&self) -> bool {
        self.locked && !self.lists_items
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Unlock(OwnedObjectPath),
    AllowAccess(Vec<OwnedObjectPath>),
    CreateDefault,
}

pub(super) enum Verdict {
    Open {
        keyring: String,
    },
    Closed {
        why: WhyClosed,
        keyring: Option<String>,
        request: Request,
    },
}

impl Verdict {
    fn locked(collection: &Collection) -> Self {
        Self::Closed {
            why: WhyClosed::Locked,
            keyring: Some(collection.label.clone()),
            request: Request::Unlock(collection.path.clone()),
        }
    }
}

pub(super) struct Survey {
    collections: Vec<Collection>,
    default: Option<OwnedObjectPath>,
    entries: Vec<OwnedObjectPath>,
    refused_entries: Vec<OwnedObjectPath>,
    misses_a_store_key: bool,
}

impl Survey {
    pub(super) async fn take(bus: &Bus, store_keys: &[String]) -> Result<Self> {
        bus.owner().await?;
        let mut survey = Self {
            collections: read_collections(bus).await?,
            default: bus.default_collection().await?,
            entries: Vec::new(),
            refused_entries: Vec::new(),
            misses_a_store_key: !store_keys.is_empty(),
        };
        if survey.can_be_searched() {
            let found = bus
                .search(&Attributes::from([(APPLICATION_ATTRIBUTE, APPLICATION)]))
                .await?;
            survey.entries = found.unlocked;
            survey.refused_entries = found.locked;
            survey.misses_a_store_key =
                survey.may_hide_entries() && misses_any(bus, store_keys).await?;
        }
        Ok(survey)
    }

    pub(super) fn finds_entries(&self) -> bool {
        !(self.entries.is_empty() && self.refused_entries.is_empty())
    }

    pub(super) fn can_be_searched(&self) -> bool {
        self.collections.iter().any(|collection| !collection.locked)
    }

    fn may_hide_entries(&self) -> bool {
        self.collections.iter().any(Collection::may_hide_items)
    }

    pub(super) fn verdict(&self) -> Verdict {
        if let Some(closed) = self.locked_home() {
            return Verdict::locked(closed);
        }
        if !self.refused_entries.is_empty() {
            return Verdict::Closed {
                why: WhyClosed::AccessNeeded,
                keyring: self.home().map(|home| home.label.clone()),
                request: Request::AllowAccess(self.refused_entries.clone()),
            };
        }
        if let Some(hiding) = self.hiding_a_store_key() {
            return Verdict::locked(hiding);
        }
        match self.home() {
            Some(home) if home.locked => Verdict::locked(home),
            Some(home) => Verdict::Open {
                keyring: home.label.clone(),
            },
            None => Verdict::Closed {
                why: WhyClosed::NoDefault,
                keyring: None,
                request: Request::CreateDefault,
            },
        }
    }

    pub(super) fn hides_a_store_key(&self) -> bool {
        self.hiding_a_store_key().is_some()
    }

    pub(super) fn home_path(&self) -> Option<&OwnedObjectPath> {
        self.home()
            .filter(|home| !home.locked)
            .map(|home| &home.path)
    }

    fn home(&self) -> Option<&Collection> {
        self.entries
            .iter()
            .chain(&self.refused_entries)
            .find_map(|entry| self.holder_of(entry))
            .or_else(|| self.default_collection())
    }

    fn locked_home(&self) -> Option<&Collection> {
        self.refused_entries
            .iter()
            .filter_map(|entry| self.holder_of(entry))
            .find(|collection| collection.locked)
    }

    fn hiding_a_store_key(&self) -> Option<&Collection> {
        if !self.misses_a_store_key {
            return None;
        }
        self.default_collection()
            .into_iter()
            .chain(&self.collections)
            .find(|collection| collection.may_hide_items())
    }

    fn default_collection(&self) -> Option<&Collection> {
        let default = self.default.as_ref()?;
        self.collections
            .iter()
            .find(|collection| collection.path == *default)
    }

    fn holder_of(&self, entry: &OwnedObjectPath) -> Option<&Collection> {
        self.collections
            .iter()
            .find(|collection| collection.holds(entry))
    }
}

async fn read_collections(bus: &Bus) -> Result<Vec<Collection>> {
    let mut collections = Vec::new();
    for path in bus.collections().await? {
        match Collection::read(bus, path).await {
            Ok(collection) => collections.push(collection),
            Err(e) if is_gone(&e) => {
                tracing::debug!("a keyring went away while it was read: {e}");
            }
            Err(e) => return Err(e),
        }
    }
    Ok(collections)
}

async fn misses_any(bus: &Bus, store_keys: &[String]) -> Result<bool> {
    for key in store_keys {
        let found = bus.search(&attributes_of(key)).await?;
        if found.unlocked.is_empty() && found.locked.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn attributes_of(key: &str) -> Attributes<'_> {
    Attributes::from([(APPLICATION_ATTRIBUTE, APPLICATION), (KEY_ATTRIBUTE, key)])
}
