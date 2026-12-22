use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::{fs, mem};

use tokio::fs as async_fs;
use tokio::sync::watch;

use crate::adapters::private_fs;
use crate::domain::keyring::KeyringService;

const KDE_WALLET: &str = "kde-wallet";
const GNOME_KEYRING: &str = "gnome-keyring";
const KEEPASSXC: &str = "keepassxc";

pub(super) struct LastKeeper {
    note: PathBuf,
    noted: watch::Sender<Option<KeyringService>>,
}

impl LastKeeper {
    pub(super) fn recall(note: PathBuf) -> Self {
        let noted = match fs::read_to_string(&note) {
            Ok(word) => service_of(word.trim()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!("the note of which keyring has the entries is unreadable: {e}");
                None
            }
        };
        Self {
            note,
            noted: watch::Sender::new(noted),
        }
    }

    pub(super) fn service(&self) -> Option<KeyringService> {
        *self.noted.borrow()
    }

    pub(super) async fn remember(&self, service: Option<KeyringService>) {
        let is_news = self
            .noted
            .send_if_modified(|noted| mem::replace(noted, service) != service);
        if !is_news {
            return;
        }
        if let Err(e) = self.write_note(service).await {
            tracing::warn!("which keyring has the entries could not be noted: {e}");
        }
    }

    async fn write_note(&self, service: Option<KeyringService>) -> io::Result<()> {
        let Some(service) = service else {
            tracing::info!("a keyring service U2DM does not know has its entries");
            return async_fs::remove_file(&self.note).await;
        };
        tracing::info!("{name} has U2DM's entries", name = service.name());
        private_fs::write_atomically(&self.note, word_for(service).as_bytes()).await
    }
}

const fn word_for(service: KeyringService) -> &'static str {
    match service {
        KeyringService::KdeWallet => KDE_WALLET,
        KeyringService::GnomeKeyring => GNOME_KEYRING,
        KeyringService::KeePassXc => KEEPASSXC,
    }
}

fn service_of(word: &str) -> Option<KeyringService> {
    match word {
        KDE_WALLET => Some(KeyringService::KdeWallet),
        GNOME_KEYRING => Some(KeyringService::GnomeKeyring),
        KEEPASSXC => Some(KeyringService::KeePassXc),
        _ => None,
    }
}
