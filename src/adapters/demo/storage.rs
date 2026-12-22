use std::sync::Arc;

use async_trait::async_trait;

use super::keyring::{self, DemoKeyring};
use super::{data, login};
use crate::domain::account::AccountScope;
use crate::domain::auth::Session;
use crate::domain::keyring::KeyringTrouble;
use crate::error::{AppError, Result};
use crate::ports::storage::{StagedCredentials, StoragePort, StoredSession, SupersededLogin};

pub struct DemoStorage {
    keyring: Arc<DemoKeyring>,
}

impl DemoStorage {
    pub fn new(keyring: Arc<DemoKeyring>) -> Self {
        Self { keyring }
    }

    fn reach_entries(&self) -> Result<()> {
        let Some(closed) = self.keyring.closed() else {
            return Ok(());
        };
        tracing::info!("demo: {closed}, so an entry is out of reach");
        Err(AppError::Keyring(KeyringTrouble::Closed(closed)))
    }
}

#[async_trait]
impl StoragePort for DemoStorage {
    async fn save_session(&self, _session: &Session) -> Result<()> {
        self.reach_entries()?;
        tracing::info!("demo: the keyring saved the session");
        Ok(())
    }

    async fn load_session(&self) -> Result<StoredSession> {
        if let Err(e) = self.reach_entries() {
            return Ok(StoredSession::CredentialsUnavailable(e));
        }
        if let Some(trouble) = keyring::read_trouble() {
            return Ok(StoredSession::CredentialsUnavailable(AppError::Keyring(
                trouble,
            )));
        }
        Ok(if login::keeps_account_data() && keyring::has_entries() {
            StoredSession::Present(data::session())
        } else {
            StoredSession::Absent
        })
    }

    async fn clear_session(&self) -> Result<()> {
        self.reach_entries()
    }

    async fn save_passphrase(&self, _account: &AccountScope, _passphrase: &str) -> Result<()> {
        self.reach_entries()
    }

    async fn load_passphrase(&self, _account: &AccountScope) -> Result<Option<String>> {
        self.reach_entries()?;
        Ok(keyring::has_entries().then(|| "demo-passphrase".to_owned()))
    }

    async fn clear_passphrase(&self, _account: &AccountScope) -> Result<()> {
        self.reach_entries()
    }

    async fn save_superseded(&self, _superseded: &SupersededLogin) -> Result<()> {
        self.reach_entries()
    }

    async fn load_superseded(&self) -> Result<StagedCredentials> {
        self.reach_entries()?;
        Ok(StagedCredentials::Absent)
    }

    async fn clear_superseded(&self, _txn: &str) -> Result<()> {
        self.reach_entries()
    }
}
