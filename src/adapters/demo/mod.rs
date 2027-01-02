mod account;
mod attachments;
pub mod audio;
mod background;
mod browser;
mod call_devices;
mod call_media;
mod calls;
pub mod catalog;
pub mod clock;
mod create_room;
mod data;
mod departures;
mod dto;
mod encryption;
mod files;
pub mod frames;
mod handoff;
mod identity;
mod invite_people;
mod invites;
mod keyring;
mod links;
mod login;
mod logout;
mod matrix;
mod media;
mod message_menu;
mod motion;
mod msgtypes;
mod names;
pub mod notifications;
mod outsiders;
mod pace;
mod pinned;
mod polls;
mod powers;
mod presence;
pub mod probe;
mod profile_banners;
mod profiles;
mod reactions;
mod receipts;
mod revisions;
mod richtext;
mod room_banners;
mod room_edit;
mod room_info;
mod saved_profiles;
mod settings;
mod shields;
mod source;
mod space_index;
mod stickers;
mod storage;
mod sync;
mod threads;
mod timeline;
mod tokens;
mod tray;
mod typing;
mod upgrades;
mod uploads;
mod user_info;
mod verification;
mod videos;
mod viewer;

use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use super::ui::SlintUiAdapter;
use crate::ports::appearance::AppearancePort;
use crate::ports::background::BackgroundPort;
use crate::ports::browser::BrowserPort;
use crate::ports::call::{CallMediaPort, CallVideoPort};
use crate::ports::handoff::HandoffPort;
use crate::ports::keyring::KeyringPort;
use crate::ports::matrix::AuthPort;
use crate::ports::media::{MediaCache, MediaFilePort};
use crate::ports::notifier::NotifierPort;
use crate::ports::settings::SettingsPort;
use crate::ports::storage::StoragePort;
use crate::ports::tray::TrayPort;

const WINDOW_SIZE: (f32, f32) = (860.0, 1000.0);
const WINDOW_ENV: &str = "U2DM_DEMO_WINDOW";

pub fn matrix() -> Arc<dyn AuthPort> {
    Arc::new(matrix::DemoMatrix)
}

pub fn log_data_source() {
    let (rooms, spaces, timelines) = data::counts();
    tracing::info!(
        path = %data::source_path(),
        rooms,
        spaces,
        timelines,
        "demo mode: loaded the fixture"
    );
    if let Some(error) = data::load_error() {
        tracing::error!(
            error,
            "demo mode: the fixture did not load, so the app starts empty"
        );
    }
}

pub fn keyring() -> (Arc<dyn KeyringPort>, Arc<dyn StoragePort>) {
    let keyring = keyring::shared();
    let storage = storage::DemoStorage::new(Arc::clone(&keyring));
    (keyring, Arc::new(storage))
}

pub fn media_cache() -> Arc<dyn MediaCache> {
    Arc::new(media::DemoMediaCache)
}

pub fn browser() -> Arc<dyn BrowserPort> {
    Arc::new(browser::DemoBrowser)
}

pub fn notifier() -> Arc<dyn NotifierPort> {
    notifications::notifier()
}

pub fn call_media() -> (Arc<dyn CallMediaPort>, Arc<dyn CallVideoPort>) {
    let demo = Arc::new(call_media::DemoCallMedia::default());
    let media: Arc<dyn CallMediaPort> = Arc::<call_media::DemoCallMedia>::clone(&demo);
    (media, demo)
}

pub fn handoff() -> Arc<dyn HandoffPort> {
    handoff::port()
}

pub fn appearance() -> Arc<dyn AppearancePort> {
    motion::port()
}

pub fn settings() -> Arc<dyn SettingsPort> {
    settings::port()
}

pub fn background() -> Arc<dyn BackgroundPort> {
    background::port()
}

pub fn tray() -> Arc<dyn TrayPort> {
    tray::port()
}

pub fn handoff_socket() -> Option<PathBuf> {
    handoff::socket()
}

pub fn media_files() -> Arc<dyn MediaFilePort> {
    Arc::new(files::DemoMediaFiles::new())
}

pub fn configure_audio() {
    if audio::scenario().silent {
        SlintUiAdapter::prefer_silent_audio();
    }
}

pub fn size_window_for_screenshots(ui: &SlintUiAdapter) {
    let (width, height) = requested_window_size().unwrap_or(WINDOW_SIZE);
    ui.set_window_size(width, height);
}

fn requested_window_size() -> Option<(f32, f32)> {
    let raw = env::var(WINDOW_ENV).ok()?;
    let (width, height) = raw.split_once(['x', 'X'])?;
    let parsed = (width.trim().parse().ok()?, height.trim().parse().ok()?);
    tracing::info!(
        target: "u2dm::adapters::demo",
        width = parsed.0,
        height = parsed.1,
        "demo mode: overriding the window size"
    );
    Some(parsed)
}
