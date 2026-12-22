use std::cell::RefCell;
use std::mem;
use std::path::{Path, PathBuf};

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::event::WindowEvent as WinitEvent;
use slint::{ComponentHandle, Image, Window};

use super::backend::UiBackend;
use super::decode::{
    self, AvatarSlot, DecodeFailure, Decoded, MediaSlot, Picture, load_avatar_async,
};
use super::dto::{MediaFailureKind, decode_failure_kind, failure_kind};
use super::present::message_sent_at_label;
use super::props::{BoolProp, ImageProp, IntProp, StringProp, UiProps};
use super::standby::keep_size_before_stretching;
use super::touchpad_pinch::{self, PinchUse};
use super::{audio, video};
use crate::commands::view::{ViewerFile, ViewerView};
use crate::domain::timeline::{MediaPlace, ViewedKind, ViewedMedia};
use crate::ports::media::MediaCache;
use crate::util::saturating_i32;

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::new(Shown::default());
}

#[derive(Default)]
struct Shown {
    generation: u64,
    item: String,
    path: Option<PathBuf>,
    has_picture: bool,
    entered_full_screen: bool,
}

pub fn apply<B: UiBackend>(w: &B::Window, view: &ViewerView, media: &dyn MediaCache) {
    w.set_bool(BoolProp::ViewerVisible, view.visible);
    follow_pinches::<B>(w, w.window().is_visible());
    if !view.visible {
        close::<B>(w);
        return;
    }
    w.set_bool(BoolProp::ViewerFullScreen, w.window().is_fullscreen());
    let kind = view
        .place
        .as_ref()
        .map_or(ViewedKind::Photo, |place| place.media.kind);
    show_item(w, &view.event_id);
    show_place(w, view.place.as_ref(), media);
    w.set_viewer_kind(kind);
    w.set_bool(
        BoolProp::ViewerPlaysElsewhere,
        view.file == ViewerFile::PlaysElsewhere,
    );
    match &view.file {
        ViewerFile::Fetching | ViewerFile::PlaysElsewhere => {
            w.set_viewer_failure(MediaFailureKind::None);
        }
        ViewerFile::Failed(reason) => {
            forget_file(w);
            w.set_viewer_failure(failure_kind(*reason));
        }
        ViewerFile::Ready(path) => show_file::<B>(w, kind, path),
    }
}

#[cfg(feature = "demo")]
pub fn shows(w: &impl UiProps) -> &'static str {
    if w.get_bool(BoolProp::VideoHasFrame) {
        "video"
    } else if SHOWN.with_borrow(|shown| shown.has_picture) {
        "picture"
    } else if w.get_bool(BoolProp::ViewerHasPreview) {
        "preview"
    } else {
        "nothing"
    }
}

pub fn follow_pinches<B: UiBackend>(w: &B::Window, on_screen: bool) {
    let wanted = on_screen && w.get_bool(BoolProp::ViewerVisible);
    touchpad_pinch::follow::<B>(w, PinchUse::Viewer, wanted);
}

pub fn toggle_full_screen<W: UiProps + ComponentHandle>(w: &W) {
    let window = w.window();
    let full = !window.is_fullscreen();
    if full {
        keep_size_before_stretching(window);
    }
    window.set_fullscreen(full);
    SHOWN.with_borrow_mut(|shown| shown.entered_full_screen = full);
    w.set_bool(BoolProp::ViewerFullScreen, window.is_fullscreen());
}

pub fn follow_full_screen<B: UiBackend>(
    main: &slint::Weak<B::Window>,
    window: &Window,
    event: &WinitEvent,
) {
    if !matches!(event, WinitEvent::Resized(_)) {
        return;
    }
    let Some(w) = main.upgrade() else {
        return;
    };
    let full = window
        .with_winit_window(|winit| winit.fullscreen().is_some())
        .unwrap_or_else(|| window.is_fullscreen());
    w.set_bool(BoolProp::ViewerFullScreen, full);
}

pub fn place_frame<B: UiBackend>(weak: &slint::Weak<B::Window>, frame: Image) -> Option<usize> {
    let w = weak.upgrade()?;
    if !w.get_bool(BoolProp::ViewerVisible) {
        return None;
    }
    show_frame(&w, frame);
    Some(0)
}

pub fn frame_decoded<B: UiBackend>(
    weak: &slint::Weak<B::Window>,
    decoded: Result<&Image, DecodeFailure>,
) {
    let Some(w) = weak.upgrade() else {
        return;
    };
    match decoded {
        Ok(frame) => show_frame(&w, frame.clone()),
        Err(failure) => w.set_viewer_failure(decode_failure_kind(failure)),
    }
}

fn show_item(w: &impl UiProps, event_id: &str) {
    if SHOWN.with_borrow(|shown| shown.item == event_id) {
        return;
    }
    SHOWN.with_borrow_mut(|shown| event_id.clone_into(&mut shown.item));
    w.set_text(StringProp::ViewerEventId, event_id);
    forget_file(w);
    forget_preview(w);
    w.set_int(IntProp::ViewerSourceWidth, 0);
    w.set_int(IntProp::ViewerSourceHeight, 0);
}

fn show_place(w: &impl UiProps, place: Option<&MediaPlace>, cache: &dyn MediaCache) {
    w.set_bool(
        BoolProp::ViewerEarlier,
        place.is_some_and(|place| place.earlier),
    );
    w.set_bool(
        BoolProp::ViewerLater,
        place.is_some_and(|place| place.later),
    );
    let Some(media) = place.map(|place| &place.media) else {
        for prop in [
            StringProp::ViewerTitle,
            StringProp::ViewerProfile,
            StringProp::ViewerSubtitle,
            StringProp::ViewerCaption,
        ] {
            w.set_text(prop, "");
        }
        return;
    };
    w.set_text(StringProp::ViewerTitle, &media.sender);
    w.set_text(StringProp::ViewerProfile, &media.profile);
    w.set_text(
        StringProp::ViewerSubtitle,
        message_sent_at_label(media.timestamp),
    );
    w.set_text(
        StringProp::ViewerCaption,
        media.caption.as_deref().unwrap_or_default(),
    );
    if !draws_the_file(w) {
        show_declared_size(w, media);
        show_preview(w, media, cache);
    }
}

fn draws_the_file(w: &impl UiProps) -> bool {
    w.get_bool(BoolProp::VideoHasFrame) || SHOWN.with_borrow(|shown| shown.has_picture)
}

fn show_declared_size(w: &impl UiProps, media: &ViewedMedia) {
    if let (Some(width), Some(height)) = (media.width, media.height) {
        show_source_size(w, width, height);
    }
}

pub fn show_source_size(w: &impl UiProps, width: u32, height: u32) {
    w.set_int(IntProp::ViewerSourceWidth, saturating_i32(width));
    w.set_int(IntProp::ViewerSourceHeight, saturating_i32(height));
}

fn show_preview(w: &impl UiProps, media: &ViewedMedia, cache: &dyn MediaCache) {
    let path = media
        .thumbnail
        .as_ref()
        .and_then(|content| cache.thumbnail_path(content));
    if let Some(preview) = load_avatar_async(path.as_deref(), AvatarSlot::ViewerPreview) {
        w.set_image(ImageProp::ViewerPreview, Some(preview));
    }
}

fn forget_preview(w: &impl UiProps) {
    load_avatar_async(None, AvatarSlot::ViewerPreview);
    w.forget_image(ImageProp::ViewerPreview);
}

fn show_file<B: UiBackend>(w: &B::Window, kind: ViewedKind, path: &Path) {
    let generation = SHOWN.with_borrow_mut(|shown| {
        if shown.path.as_deref() == Some(path) {
            return None;
        }
        shown.path = Some(path.to_path_buf());
        shown.generation = shown.generation.wrapping_add(1);
        Some(shown.generation)
    });
    let Some(generation) = generation else {
        return;
    };
    w.set_viewer_failure(MediaFailureKind::None);
    match kind {
        ViewedKind::Photo => show_photo::<B>(w, path, generation),
        ViewedKind::Video => {
            audio::pause(w);
            video::open(w, &w.as_weak(), path);
        }
    }
}

fn show_photo<B: UiBackend>(w: &B::Window, path: &Path, generation: u64) {
    if decode::animates(path) {
        if let Some((width, height)) = decode::picture_dimensions(path) {
            show_source_size(w, width, height);
        }
        match decode::load_thumbnail(path, &MediaSlot::Viewer) {
            Decoded::Ready(frame) => show_frame(w, frame),
            Decoded::Failed(failure) => w.set_viewer_failure(decode_failure_kind(failure)),
            Decoded::Pending => {}
        }
        return;
    }
    decode::forget_viewed();
    let weak = w.as_weak();
    decode::decode_picture(path.to_path_buf(), move |decoded| {
        let landed = weak.upgrade_in_event_loop(move |w| picture_decoded(&w, generation, decoded));
        if landed.is_err() {
            tracing::debug!("the event loop is gone, dropping a decoded picture");
        }
    });
}

fn picture_decoded(w: &impl UiProps, generation: u64, decoded: Result<Picture, DecodeFailure>) {
    if SHOWN.with_borrow(|shown| shown.generation != generation || shown.path.is_none()) {
        tracing::debug!("dropping a picture decoded for an item no longer viewed");
        return;
    }
    match decoded {
        Ok(picture) => {
            show_source_size(w, picture.source_width, picture.source_height);
            let sizes = picture.sizes.into_iter().map(Image::from_rgba8);
            show_sizes(w, sizes.collect());
        }
        Err(failure) => w.set_viewer_failure(decode_failure_kind(failure)),
    }
}

fn show_frame(w: &impl UiProps, frame: Image) {
    show_sizes(w, vec![frame]);
}

fn show_sizes(w: &impl UiProps, sizes: Vec<Image>) {
    w.show_viewed_sizes(sizes);
    SHOWN.with_borrow_mut(|shown| shown.has_picture = true);
}

fn forget_file(w: &impl UiProps) {
    SHOWN.with_borrow_mut(|shown| {
        shown.path = None;
        shown.has_picture = false;
        shown.generation = shown.generation.wrapping_add(1);
    });
    decode::forget_viewed();
    w.show_viewed_sizes(Vec::new());
    video::leave(w);
}

fn close<B: UiBackend>(w: &B::Window) {
    show_item(w, "");
    video::close(w);
    let entered_full_screen =
        SHOWN.with_borrow_mut(|shown| mem::take(&mut shown.entered_full_screen));
    if entered_full_screen {
        w.window().set_fullscreen(false);
    }
    w.set_bool(BoolProp::ViewerFullScreen, w.window().is_fullscreen());
}
