use std::path::PathBuf;
use std::sync::Arc;

use tokio::runtime::Handle;

#[cfg(feature = "matrix")]
use crate::adapters::appearance;
#[cfg(feature = "matrix")]
use crate::adapters::background;
#[cfg(feature = "matrix")]
use crate::adapters::browser::DesktopBrowser;
#[cfg(feature = "matrix")]
use crate::adapters::call_media;
#[cfg(feature = "demo")]
use crate::adapters::demo;
#[cfg(feature = "matrix")]
use crate::adapters::handoff::{DesktopHandoff, SilentHandoff, socket_in};
#[cfg(feature = "matrix")]
use crate::adapters::keyring::{self, Keyring};
#[cfg(feature = "matrix")]
use crate::adapters::matrix::MatrixAdapter;
#[cfg(feature = "matrix")]
use crate::adapters::media::DesktopMediaFiles;
#[cfg(feature = "matrix")]
use crate::adapters::notifier;
#[cfg(feature = "matrix")]
use crate::adapters::settings::JsonSettings;
#[cfg(feature = "matrix")]
use crate::adapters::storage::SecureStorage;
#[cfg(feature = "matrix")]
use crate::adapters::tray;
use crate::config::AppConfig;
use crate::ports::appearance::AppearancePort;
use crate::ports::background::BackgroundPort;
use crate::ports::browser::BrowserPort;
use crate::ports::call::{CallMediaPort, CallVideoPort};
use crate::ports::handoff::HandoffPort;
use crate::ports::keyring::KeyringPort;
use crate::ports::matrix::AuthPort;
#[cfg(feature = "matrix")]
use crate::ports::matrix::LocalDataOwnership;
use crate::ports::media::{MediaCache, MediaFilePort};
use crate::ports::notifier::NotifierPort;
use crate::ports::settings::SettingsPort;
use crate::ports::storage::StoragePort;
use crate::ports::tray::TrayPort;

#[cfg(not(any(feature = "matrix", feature = "demo")))]
compile_error!("enable the `matrix` or `demo` feature");

pub struct Backend {
    pub auth: Arc<dyn AuthPort>,
    pub storage: Arc<dyn StoragePort>,
    pub keyring: Arc<dyn KeyringPort>,
    pub media_cache: Arc<dyn MediaCache>,
    pub media_files: Arc<dyn MediaFilePort>,
    pub browser: Arc<dyn BrowserPort>,
    pub notifier: Arc<dyn NotifierPort>,
    pub handoff: Arc<dyn HandoffPort>,
    pub appearance: Arc<dyn AppearancePort>,
    pub settings: Arc<dyn SettingsPort>,
    pub background: Arc<dyn BackgroundPort>,
    pub tray: Arc<dyn TrayPort>,
    pub call_media: Option<Arc<dyn CallMediaPort>>,
    pub call_video: Option<Arc<dyn CallVideoPort>>,
}

impl Backend {
    #[cfg(feature = "matrix")]
    pub fn select(cfg: &AppConfig, runtime: &Handle) -> Self {
        Self::demo().unwrap_or_else(|| Self::production(cfg, runtime))
    }

    #[cfg(not(feature = "matrix"))]
    pub fn select(_cfg: &AppConfig, _runtime: &Handle) -> Self {
        Self::fake()
    }

    #[cfg(all(feature = "matrix", feature = "demo"))]
    #[allow(clippy::unnecessary_wraps)]
    fn demo() -> Option<Self> {
        Some(Self::fake())
    }

    #[cfg(not(feature = "demo"))]
    fn demo() -> Option<Self> {
        None
    }

    #[cfg(feature = "demo")]
    pub fn handoff_socket(_cfg: &AppConfig) -> Option<PathBuf> {
        demo::handoff_socket()
    }

    #[cfg(not(feature = "demo"))]
    #[allow(clippy::unnecessary_wraps)]
    pub fn handoff_socket(cfg: &AppConfig) -> Option<PathBuf> {
        Some(socket_in(&cfg.data_dir))
    }

    #[cfg(feature = "demo")]
    fn fake() -> Self {
        tracing::info!("demo mode: serving fake rooms, spaces and timeline");
        demo::log_data_source();
        let (call_media, call_video) = demo::call_media();
        let (keyring, storage) = demo::keyring();
        Self {
            auth: demo::matrix(),
            storage,
            keyring,
            media_cache: demo::media_cache(),
            media_files: demo::media_files(),
            browser: demo::browser(),
            notifier: demo::notifier(),
            handoff: demo::handoff(),
            appearance: demo::appearance(),
            settings: demo::settings(),
            background: demo::background(),
            tray: demo::tray(),
            call_media: Some(call_media),
            call_video: Some(call_video),
        }
    }

    #[cfg(feature = "matrix")]
    fn production(cfg: &AppConfig, runtime: &Handle) -> Self {
        let adapter = MatrixAdapter::new(cfg.data_dir.clone(), cfg.cache_dir.clone());
        let media_cache = adapter.media_cache();
        let handoff: Arc<dyn HandoffPort> = match adapter.local_data_ownership() {
            LocalDataOwnership::Exclusive => {
                Arc::new(DesktopHandoff::new(socket_in(&cfg.data_dir)))
            }
            LocalDataOwnership::AnotherInstance { .. }
            | LocalDataOwnership::Undetermined { .. } => Arc::new(SilentHandoff),
        };
        let calls = call_media::production();
        let Keyring { port, entries } =
            keyring::desktop(&cfg.data_dir, adapter.keyed_accounts_reader());
        Self {
            auth: Arc::new(adapter),
            storage: Arc::new(SecureStorage::new(&cfg.data_dir, entries, runtime)),
            keyring: port,
            media_cache,
            media_files: Arc::new(DesktopMediaFiles::new()),
            browser: Arc::new(DesktopBrowser::new()),
            notifier: notifier::desktop(),
            handoff,
            appearance: appearance::desktop(),
            settings: Arc::new(JsonSettings::new(cfg.settings_file())),
            background: background::desktop(cfg.autostart_entry()),
            tray: tray::desktop(),
            call_media: calls.media,
            call_video: calls.video,
        }
    }
}
