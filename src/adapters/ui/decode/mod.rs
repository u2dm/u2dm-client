mod animation;
mod cache;
mod picture;
mod requests;
mod slots;
mod waiters;
mod workers;

use std::sync::atomic::{AtomicU64, Ordering};

use animation::AnimationState;
#[cfg(feature = "demo")]
pub use animation::playing_animations;
pub use animation::{
    advance_animations, animates, hold_animations, is_animatable, load_thumbnail,
    set_animation_tick, set_animations_paused,
};
use cache::ImageCache;
pub use cache::{
    DecodeFailure, Decoded, forget_failed_decodes, load_attachment_preview, load_avatar_async,
    peek_avatar, peek_thumbnail, picture_dimensions,
};
pub use picture::{Picture, decode_picture};
use requests::{Needs, Request};
pub use requests::{
    ShownAvatar, forget_all_media_needs, forget_viewed, record_avatar_need,
    record_custom_emoji_need, record_media_need, record_pack_cell_need, request_avatar,
    request_custom_emoji, request_media, request_pack_cell, rows_showing_custom_emoji,
};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
pub use slots::{AvatarSlot, MediaSlot, TimelineItemKey};
use waiters::Waiters;
pub use waiters::{DecodeOutcome, set_avatar_ready, set_image_ready};

use super::session::{active_generation, with_session};

const DISPLAY_MAX_DIMENSION: u32 = 512;
const PROFILE_BANNER_MAX_DIMENSION: u32 = 800;
const VIEWER_MAX_DIMENSION: u32 = 4096;

static LATEST_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Epoch(u64);

impl Epoch {
    fn begin() -> Self {
        Self(LATEST_EPOCH.fetch_add(1, Ordering::Relaxed).wrapping_add(1))
    }

    fn is_current(self) -> bool {
        self.0 == LATEST_EPOCH.load(Ordering::Relaxed)
    }
}

pub struct MediaSession {
    epoch: Epoch,
    images: ImageCache,
    animations: AnimationState,
    needs: Needs,
    pending: Vec<Request>,
    waiters: Waiters,
}

impl Default for MediaSession {
    fn default() -> Self {
        Self {
            epoch: Epoch::begin(),
            images: ImageCache::default(),
            animations: AnimationState::default(),
            needs: Needs::default(),
            pending: Vec::new(),
            waiters: Waiters::default(),
        }
    }
}

fn with_media<R>(f: impl FnOnce(&mut MediaSession) -> R) -> R {
    with_session(|session| f(&mut session.media))
}

fn image_from_rgba(rgba: &[u8], width: u32, height: u32) -> Image {
    let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, width, height);
    Image::from_rgba8(pixels)
}
