#[cfg(feature = "video")]
use std::cell::{Cell, RefCell};

#[cfg(feature = "video")]
use slint::ComponentHandle;

#[cfg(feature = "video")]
use super::sound_theme;
#[cfg(feature = "video")]
use crate::adapters::video::playback::Playback;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chime {
    Joined,
    Left,
}

impl Chime {
    #[cfg(feature = "video")]
    const fn file(self) -> &'static str {
        match self {
            Self::Joined => "service-login.oga",
            Self::Left => "service-logout.oga",
        }
    }
}

#[cfg(feature = "video")]
thread_local! {
    static CHIMING: RefCell<Option<Chiming>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

#[cfg(feature = "video")]
struct Chiming {
    chime: Chime,
    generation: u64,
    _playback: Playback,
}

#[cfg(all(feature = "demo", feature = "video"))]
pub fn sounding() -> Option<Chime> {
    CHIMING.with(|cell| cell.borrow().as_ref().map(|chiming| chiming.chime))
}

#[cfg(all(feature = "demo", not(feature = "video")))]
pub fn sounding() -> Option<Chime> {
    None
}

#[cfg(not(feature = "video"))]
pub fn play<W>(_weak: &slint::Weak<W>, chime: Chime)
where
    W: slint::ComponentHandle + 'static,
{
    tracing::debug!(?chime, "this build plays no call sounds");
}

#[cfg(feature = "video")]
pub fn play<W>(weak: &slint::Weak<W>, chime: Chime)
where
    W: ComponentHandle + 'static,
{
    CHIMING.with(|cell| drop(cell.borrow_mut().take()));
    let generation = GENERATION.get().wrapping_add(1);
    GENERATION.set(generation);
    let Some(playback) = sound_theme::play(weak, chime.file(), generation, ended) else {
        return;
    };
    tracing::debug!(?chime, "a call chime plays");
    CHIMING.with(|cell| {
        *cell.borrow_mut() = Some(Chiming {
            chime,
            generation,
            _playback: playback,
        });
    });
}

#[cfg(feature = "video")]
fn ended(generation: u64) {
    let finished = CHIMING.with(|cell| {
        cell.borrow_mut()
            .take_if(|chiming| chiming.generation == generation)
    });
    if let Some(chiming) = finished {
        tracing::debug!(chime = ?chiming.chime, "a call chime ended");
    }
}
