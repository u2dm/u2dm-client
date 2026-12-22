#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
mod native;
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
mod secret_service;

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use futures_util::future::BoxFuture;

use crate::domain::account::AccountScope;
use crate::domain::keyring::KeyringTrouble;
use crate::error::{AppError, Result};
use crate::ports::keyring::KeyringPort;

pub const SESSION_KEY: &str = "session-credentials";
pub const SUPERSEDED_KEY: &str = "superseded-login";
const APPLICATION: &str = "u2dm";

pub type KeyedAccounts = Box<dyn Fn() -> BoxFuture<'static, Vec<AccountScope>> + Send + Sync>;

pub fn passphrase_key(account: &AccountScope) -> String {
    format!("db-passphrase-{}", account.id())
}

#[async_trait]
pub trait KeyringEntries: Send + Sync {
    async fn read(&self, key: &str) -> Result<Option<String>>;
    async fn write(&self, key: &str, secret: &str) -> Result<()>;
    async fn remove(&self, key: &str) -> Result<()>;
}

pub struct Keyring {
    pub port: Arc<dyn KeyringPort>,
    pub entries: Arc<dyn KeyringEntries>,
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub fn desktop(data_dir: &Path, keyed_accounts: KeyedAccounts) -> Keyring {
    let keyring = secret_service::SecretServiceKeyring::follow(data_dir, keyed_accounts);
    Keyring {
        port: Arc::<secret_service::SecretServiceKeyring>::clone(&keyring),
        entries: keyring,
    }
}

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
pub fn desktop(_data_dir: &Path, _keyed_accounts: KeyedAccounts) -> Keyring {
    let keyring = Arc::new(native::NativeKeyring::new());
    Keyring {
        port: Arc::<native::NativeKeyring>::clone(&keyring),
        entries: keyring,
    }
}

fn entry_error(key: &str, trouble: KeyringTrouble) -> AppError {
    AppError::Keyring(match trouble {
        KeyringTrouble::Closed(closed) => KeyringTrouble::Closed(closed),
        KeyringTrouble::Failed(reason) => KeyringTrouble::Failed(format!("{key}: {reason}")),
    })
}
