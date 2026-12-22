use async_trait::async_trait;
use keyring_core::{Entry, Error};
use tokio::sync::watch;

use super::{APPLICATION, KeyringEntries, entry_error};
use crate::domain::keyring::{
    ClosedKeyring, Keeper, KeyringService, KeyringStatus, KeyringTrouble,
};
use crate::error::{AppError, Result as AppResult};
use crate::ports::keyring::KeyringPort;

#[cfg(target_os = "macos")]
const STORE: Option<&str> = Some("Keychain");
#[cfg(target_os = "windows")]
const STORE: Option<&str> = Some("Windows Credential Manager");
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const STORE: Option<&str> = None;

pub(super) struct NativeKeyring {
    status: watch::Sender<KeyringStatus>,
}

impl NativeKeyring {
    pub(super) fn new() -> Self {
        let keeper = Keeper {
            keyring: STORE.map(str::to_owned),
            ..Keeper::default()
        };
        Self {
            status: watch::Sender::new(KeyringStatus::Open(keeper)),
        }
    }
}

#[async_trait]
impl KeyringPort for NativeKeyring {
    fn status(&self) -> watch::Receiver<KeyringStatus> {
        self.status.subscribe()
    }

    fn tells_status(&self) -> bool {
        false
    }

    fn last_keeper(&self) -> Option<KeyringService> {
        None
    }

    async fn check(&self) -> Result<(), ClosedKeyring> {
        Ok(())
    }

    async fn open(&self) -> Result<(), ClosedKeyring> {
        Ok(())
    }

    async fn open_manager(&self) {
        tracing::debug!("this system's credential store has no application U2DM can open");
    }
}

#[async_trait]
impl KeyringEntries for NativeKeyring {
    async fn read(&self, key: &str) -> AppResult<Option<String>> {
        match open_entry(key)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(failed(key, &e)),
        }
    }

    async fn write(&self, key: &str, secret: &str) -> AppResult<()> {
        open_entry(key)?
            .set_password(secret)
            .map_err(|e| failed(key, &e))
    }

    async fn remove(&self, key: &str) -> AppResult<()> {
        match open_entry(key)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(failed(key, &e)),
        }
    }
}

fn failed(key: &str, error: &Error) -> AppError {
    entry_error(key, KeyringTrouble::Failed(error.to_string()))
}

fn open_entry(key: &str) -> AppResult<Entry> {
    if keyring_core::get_default_store().is_none() {
        register_default_store().map_err(|e| failed(key, &e))?;
    }
    Entry::new(APPLICATION, key).map_err(|e| failed(key, &e))
}

#[cfg(target_os = "macos")]
fn register_default_store() -> keyring_core::Result<()> {
    keyring_core::set_default_store(apple_native_keyring_store::keychain::Store::new()?);
    Ok(())
}

#[cfg(target_os = "windows")]
fn register_default_store() -> keyring_core::Result<()> {
    keyring_core::set_default_store(windows_native_keyring_store::Store::new()?);
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn register_default_store() -> keyring_core::Result<()> {
    Err(Error::NoDefaultStore)
}
