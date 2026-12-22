use async_trait::async_trait;
use tokio::sync::watch;

use crate::domain::keyring::{ClosedKeyring, KeyringService, KeyringStatus};

#[async_trait]
pub trait KeyringPort: Send + Sync {
    fn status(&self) -> watch::Receiver<KeyringStatus>;
    fn tells_status(&self) -> bool;
    fn last_keeper(&self) -> Option<KeyringService>;
    async fn check(&self) -> Result<(), ClosedKeyring>;
    async fn open(&self) -> Result<(), ClosedKeyring>;
    async fn open_manager(&self);
}
