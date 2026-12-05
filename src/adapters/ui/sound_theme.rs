use std::path::PathBuf;

use slint::ComponentHandle;

use super::audio::preferred_sound;
use crate::adapters::video::audio_player::{self, AudioEvent};
use crate::adapters::video::playback::Playback;

const SOUND_THEME_DIR: &str = "sounds/freedesktop/stereo";

pub fn play<W>(
    weak: &slint::Weak<W>,
    file: &str,
    generation: u64,
    at_end: fn(u64),
) -> Option<Playback>
where
    W: ComponentHandle + 'static,
{
    let Some(path) = find(file) else {
        tracing::debug!(file, "the sound theme has no such sound");
        return None;
    };
    let weak = weak.clone();
    let sink = Box::new(move |event: AudioEvent| {
        if !matches!(event, AudioEvent::Ended) {
            return;
        }
        if weak
            .upgrade_in_event_loop(move |_| at_end(generation))
            .is_err()
        {
            tracing::debug!("the event loop is gone before a sound of the theme ended");
        }
    });
    let playback = audio_player::start(&path, preferred_sound(), sink)?;
    playback.play();
    tracing::debug!(path = %path.display(), "a sound of the theme plays");
    Some(playback)
}

#[cfg(unix)]
fn find(file: &str) -> Option<PathBuf> {
    xdg::BaseDirectories::new().find_data_file(PathBuf::from(SOUND_THEME_DIR).join(file))
}

#[cfg(not(unix))]
fn find(_file: &str) -> Option<PathBuf> {
    None
}
