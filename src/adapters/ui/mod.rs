#![allow(clippy::pub_use)]

mod about;
mod activation;
mod activity;
mod audio;
mod autolink;
mod backend;
mod call;
mod call_video;
mod call_window;
mod calm_scroll;
mod chime;
mod clipboard;
mod clock;
mod context_press;
mod conversation;
mod decode;
mod drafts;
mod dto;
#[cfg(feature = "demo")]
pub(crate) mod dump;
mod emoji;
mod emote;
mod fields;
mod finger_direction;
mod focus;
mod handoff;
mod keyring_notice;
mod list_keys;
mod mention;
mod motion;
mod multiplex;
mod notices;
mod output;
mod permalink;
mod place;
mod present;
mod props;
mod reconcile;
mod reduce;
mod richtext;
mod ringtone;
mod router;
mod rows;
pub(crate) mod schema;
mod sending;
mod session;
mod settings_search;
mod shortcuts;
#[cfg(feature = "video")]
mod sound_theme;
mod splice_model;
mod spoilers;
mod standby;
mod swipe;
mod touchpad_pinch;
mod tray;
mod typed_word;
mod video;
mod viewer;
#[cfg(target_os = "linux")]
mod wayland;
mod window_events;

pub use output::UiEventOutput;
#[cfg(feature = "demo")]
pub(crate) use permalink::{matrix_link, room_address_entry};
#[cfg(feature = "demo")]
pub(crate) use present::{IdentityAlertKind, identity_banner};
#[cfg(feature = "demo")]
pub(crate) use router::link_command;
pub(crate) use router::open_external_link;
use slint::PlatformError;
pub use standby::Opening;
#[cfg(feature = "demo")]
pub(crate) use viewer::ViewedMark;

use crate::error::AppError;

impl From<PlatformError> for AppError {
    fn from(err: PlatformError) -> Self {
        Self::Ui(err.to_string())
    }
}

#[cfg(not(any(feature = "compiled", feature = "interpreted")))]
compile_error!("enable the `compiled` or `interpreted` feature");

#[cfg(not(feature = "interpreted"))]
mod compiled;
#[cfg(not(feature = "interpreted"))]
pub use compiled::SlintUiAdapter;
#[cfg(all(not(feature = "interpreted"), feature = "demo"))]
pub use compiled::install_timeline_dump;

#[cfg(feature = "interpreted")]
mod interpreted;
#[cfg(feature = "interpreted")]
pub use interpreted::SlintUiAdapter;
#[cfg(all(feature = "interpreted", feature = "demo"))]
pub use interpreted::install_timeline_dump;
