use std::fs;
use std::ops::RangeInclusive;
use std::path::Path;

use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{LIVE, call_in, composer_hidden};
use u2dm_e2e::demo::{ATTACHMENTS, CALLS, Demo, VIDEO, VIEWER};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, MATRIX_HQ, MUSIC, RUST, SARAH, SARAH_DM, TRIP, VERA};
use u2dm_e2e::key::{CONTROL, DOWN, ENTER, ESCAPE, F11, LEFT, RIGHT, TAB};
use u2dm_e2e::lookup::{plain, row};
use u2dm_e2e::viewer::{
    VIEW_AVATAR, VIEW_BANNER, closed, past_the_opening_double_click, ringed, viewed, viewer_where,
    views_picture,
};
use u2dm_e2e::zoom::{Area, Point, ZoomView};
use u2dm_probe::command::{ClickTray, PickAttachment, ProbeCommand as Op, SendAttachment};
use u2dm_probe::timeline::ViewerDump;

const DESK: &str = "demo-sarah-desk";
const DESK_ASSET: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../assets/demo/thumbnail-demo-sarah-desk.png"
);
const DESK_SIZE: (i32, i32) = (1040, 780);
const PHONE: &str = "demo-sarah-iphone-encoded-heic";
const PHONE_CAPTION: &str = "straight off my phone";
const OPEN_PHONE: &str = "Open image: straight off my phone";
const GARDEN: &str = "demo-sarah-garden-encoded-avif";
const MISSING: &str = "demo-sarah-view-missing-download";
const WITHOUT_A_FILE: &str = "demo-sarah-thumb-missing";
const PHOTOS_AFTER_THE_DESK: [(&str, &str); 11] = [
    (PHONE, "none"),
    (GARDEN, "none"),
    ("demo-sarah-sketch-encoded-jxl", "none"),
    ("demo-sarah-pixels-encoded-qoi", "none"),
    ("demo-sarah-pano-missing-large", "too-large"),
    (
        "demo-sarah-camera-undecodable-oversized",
        "too-large-to-display",
    ),
    (
        "demo-sarah-poster-undecodable-drawing",
        "too-large-to-display",
    ),
    ("demo-sarah-hdr-undecodable-format", "unsupported-format"),
    ("demo-sarah-receipt-undecodable-truncated", "damaged"),
    (WITHOUT_A_FILE, "no-source"),
    (MISSING, "download"),
];
const TEXT_MESSAGE: &str = "demo-sarah-3";
const NO_MEDIA: &str = "the viewed message is no photo or video in the timeline";
const SARAH_NAME: &str = "\u{2068}Sarah Chen\u{2069}";
const FETCHED: &str = "demo: the viewer fetches a picture";
const CLIP: &str = "demo-trip-clip";
const PLAY_CLIP: &str = "Play video: the ferry coming in, finally";
const CLIP_CAPTION: &str = "the ferry coming in, finally";
const CLIP_SIZE: (i32, i32) = (1280, 720);
const CLIP_LENGTH_MS: RangeInclusive<i32> = 41_000..=43_000;
const CLIP_WITHOUT_A_FILE: &str = "demo-trip-clip-noposter-missing";
const TRACK: &str = "demo-music-interlude";
const PICK_A_PHOTO: &str = "pick=assets/demo/thumbnail-demo-sarah-desk.png";
const SAVE_CHOSEN: &str = "demo: choosing where to save without a dialog";
const MORE_OPTIONS: &str = "More options";
const COPY_IMAGE: &str = "Copy image";
const COPY_KEYS: &str = "Ctrl+C";
const SAVE_AS: &str = "Save as...";
const SAVE_KEYS: &str = "Ctrl+S";
const SHOW_IN_CHAT: &str = "Show in chat";
const MENU_CARD: &str = "ViewerMenuCard";
const IMAGE_COPIED: &str = "demo: an image is copied, but not to the clipboard";
const COPYING_NOTICE: &str = "Copying the image...";
const COPIED_NOTICE: &str = "Image copied";
const COPY_REFUSED: &str = "image-copy-failed";
const COPY_REFUSED_NOTICE: &str = "Could not copy the image";
const FULL_SCREEN: &str = "Full screen";
const LEAVE_FULL_SCREEN: &str = "Leave full screen";
const OPEN_EXTERNALLY: &str = "Try opening this image in another application";
const PHOTO_LABEL: &str = "Photo from \u{2068}Sarah Chen\u{2069}";
const STAGE: &str = "ViewerStage";
const COMPOSER: &str = "ComposerField";
const FOCUS_RING: &str = "FocusRing";
const PICTURE: &str = "ViewerStage::picture";
const SIZED_PICTURE: &str = "SizedPicture";
const ZOOM_IN: &str = "Zoom in";
const ZOOM_OUT: &str = "Zoom out";
const WINDOW: (u32, u32) = (560, 700);
const NARROW: (u32, u32) = (420, 700);
const BAR: f64 = 60.0;
const INSET: f64 = 24.0;
const WHEEL_NOTCH: f64 = 60.0;
const PAN_SHARE: f64 = 0.1;
const DEEPEST_ZOOM: f64 = 8.0;
const PINCH_USE: &str = "a use of touchpad pinches changed";
const PREVIOUS: &str = "Previous";
const NEXT: &str = "Next";
const PLAY: &str = "Play";
const PAUSE: &str = "Pause";
const MUTE: &str = "Mute";
const UNMUTE: &str = "Unmute";
const SEEK: &str = "Seek";
const SPACE: &str = " ";
const ANNOUNCER: &str = "Announcer";
const CONTROLS: &str = "VideoControls";
const OPEN_VIDEO_EXTERNALLY: &str = "Try opening this video in another application";
const VIEW_EARLIER: &str = "ViewEarlier";
const VIEW_LATER: &str = "ViewLater";
const CLOSE_VIEWER: &str = "CloseViewer";
const COPY_VIEWED: &str = "CopyViewed";
const DISMISS_TOAST: &str = "DismissToast";
const SARAH_AVATAR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../assets/demo/avatar-sarah.png"
);
const NINA_BANNER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../assets/demo/profile-banner-nina.png"
);
const ADD_A_BANNER: &str = "Add a banner...";
const CHOSEN_BANNER: &str = "chosen.png";
const PROGRAM: &[u8] = b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff\0\0";
const AVATAR_SIZE: f64 = 256.0;
const VERA_NAME: &str = "Vera \u{1F3F3}\u{FE0F}\u{200D}\u{26A7}\u{FE0F}";
const SHEET_WINDOW: (u32, u32) = (900, 760);
const SHEET_BANNER_WIDTH: f64 = 800.0;
const BANNER_WIDTH: f64 = 1500.0;
const STEPS_TO_THE_DEEPEST: usize = 8;
const TABS_FROM_THE_STAGE_TO_NEXT: usize = 5;
const TABS_FROM_THE_STAGE_TO_MORE: usize = 3;
const ROWS_FROM_COPY_TO_SHOW_IN_CHAT: usize = 3;
const CHAT_HEADER: f64 = 52.0;
const RING_OUTSET: f64 = 4.0;
const TOO_SHORT_FOR_A_CALL_AND_THE_CHAT: (u32, u32) = (360, 420);
const DOUBLE_CLICKS_TRIED: usize = 5;

fn jump_to(app: &App, event_id: &str) -> Outcome {
    app.select_room(SARAH_DM)?;
    app.op(Op::JumpToEvent {
        event_id: event_id.to_owned(),
    })?;
    app.until_timeline("the photo's thumbnail", |timeline| {
        row(timeline, event_id)
            .filter(|row| row.media_state == "ready")
            .map(drop)
    })
}

fn open(app: &App, event_id: &str) -> Outcome {
    app.op(Op::OpenViewer {
        event_id: event_id.to_owned(),
    })
    .map(drop)
}

fn shows_whole(viewer: &ViewerDump, event_id: &str) -> bool {
    viewer.visible && viewer.event_id == event_id && viewer.shows == "picture"
}

fn composer_ringed(app: &App) -> Result<bool, Failure> {
    let Some(field) = app.elements(COMPOSER)?.into_iter().find(Element::shown) else {
        return Ok(false);
    };
    Ok(app
        .elements(FOCUS_RING)?
        .iter()
        .any(|ring| ring.shown() && ring.covers(&field)))
}

fn shown_stage(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the viewer's stage", |app| {
        Ok(app.elements(STAGE)?.into_iter().find(Element::shown))
    })
}

fn desk_in_a_small_window(app: &App) -> Result<ZoomView, Failure> {
    jump_to(app, DESK)?;
    open(app, DESK)?;
    viewer_where(app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    let (width, height) = (f64::from(WINDOW.0), f64::from(WINDOW.1));
    let view = ZoomView {
        area: Area {
            x: INSET,
            y: BAR,
            width: width - 2.0 * INSET,
            height: height - BAR - INSET,
        },
        source: (f64::from(DESK_SIZE.0), f64::from(DESK_SIZE.1)),
    };
    app.until_placed(PICTURE, &view.centred(view.whole()))?;
    past_the_opening_double_click(app)?;
    Ok(view)
}

fn scroll(app: &App, at: Point, dx: f64, dy: f64) -> Outcome {
    app.wheel_at(at, dx, dy)?;
    app.until_inspected("the end of the scroll over the viewer", |app| {
        Ok((!app.viewer_scrolling()?).then_some(()))
    })
}

fn views_whole(app: &App, event_id: &str) -> Outcome {
    viewer_where(app, &format!("{event_id} shown whole"), |viewer| {
        shows_whole(viewer, event_id)
    })
    .map(drop)
}

fn every_command_so_far_handled(app: &App) -> Outcome {
    app.op(Op::DismissToast)?;
    app.until_handled("the commands before this one", DISMISS_TOAST)
}

fn announced(app: &App, words: &str) -> Outcome {
    app.until_inspected(&format!("the viewer saying {words:?}"), |app| {
        let said = app.elements(ANNOUNCER)?.iter().any(|announcer| {
            announcer
                .label
                .as_deref()
                .is_some_and(|label| plain(label.trim()) == words)
        });
        Ok(said.then_some(()))
    })
}

fn clip_playing(app: &App) -> Result<ViewerDump, Failure> {
    viewer_where(app, "the ferry video playing", |viewer| {
        viewer.event_id == CLIP && viewer.shows == "video" && viewer.playing
    })
}

fn clip_paused(app: &App) -> Result<ViewerDump, Failure> {
    viewer_where(app, "the ferry video paused", |viewer| {
        viewer.event_id == CLIP && viewer.shows == "video" && !viewer.playing
    })
}

fn open_the_clip(app: &App) -> Result<ViewerDump, Failure> {
    app.select_room(TRIP)?;
    open(app, CLIP)?;
    let clip = clip_playing(app)?;
    past_the_opening_double_click(app)?;
    Ok(clip)
}

fn saves_into_the_run_directory_of(test: &str) -> String {
    format!("save-to=target/e2e/viewer/{test}")
}

fn choose(app: &App, option: &str) -> Outcome {
    app.click(MORE_OPTIONS)?;
    app.click(option)
}

fn save(app: &App) -> Result<(String, Vec<u8>), Failure> {
    choose(app, SAVE_AS)?;
    saved_file(app)
}

fn saved_file(app: &App) -> Result<(String, Vec<u8>), Failure> {
    let fields = app.until_logged("the save path chosen", SAVE_CHOSEN)?;
    let name = fields
        .get("path")
        .and_then(Value::as_str)
        .and_then(|path| Path::new(path).file_name()?.to_str())
        .ok_or_else(|| Failure::new("the save line names no file"))?
        .to_owned();
    let path = app.dir().join(&name);
    let saved = app.until_inspected("the saved file", |_| {
        Ok(fs::read(&path).ok().filter(|bytes| !bytes.is_empty()))
    })?;
    Ok((name, saved))
}

fn assert_copied_from(asset: &str, saved: &[u8]) -> Outcome {
    let whole = fs::read(asset).map_err(|e| Failure::new(format!("{asset}: {e}")))?;
    assert_eq!(saved.len(), whole.len());
    assert!(saved.iter().eq(&whole), "the saved bytes are not {asset}'s");
    Ok(())
}

fn copied(app: &App, copy: i32) -> Outcome {
    app.until(&format!("copy {copy} on the clipboard"), |view| {
        (view.image_copy.copied == copy && !view.image_copy.under_way).then_some(())
    })
}

fn sizes_copied(app: &App) -> Vec<(i32, i32)> {
    let side = |fields: &Value, name: &str| i32::try_from(fields.get(name)?.as_i64()?).ok();
    app.logged_fields(IMAGE_COPIED)
        .iter()
        .filter_map(|fields| Some((side(fields, "width")?, side(fields, "height")?)))
        .collect()
}

fn lands_on(app: &App, event_id: &str) -> Outcome {
    closed(app)?;
    app.until_timeline(&format!("the timeline at {event_id}"), |timeline| {
        (timeline.focus_event_id == event_id && timeline.anchor_index >= 0).then_some(())
    })
}

fn shown_in_the_chat(app: &App, label: &str) -> Outcome {
    app.until_inspected(
        &format!("{label:?} between the chat's header and its composer"),
        |app| {
            let composer = app.element(COMPOSER)?;
            let whole = app.labelled(label)?.iter().any(|message| {
                message.shown()
                    && message.y >= CHAT_HEADER
                    && message.y + message.height <= composer.y
            });
            Ok(whole.then_some(()))
        },
    )
}

fn message_ringed(app: &App, photo: &str) -> Outcome {
    app.until_inspected(
        &format!("the focus ring on the message of {photo:?}"),
        |app| {
            let rings = app.elements(FOCUS_RING)?;
            let ringed = app
                .labelled(photo)?
                .iter()
                .filter(|photo| photo.shown())
                .any(|photo| {
                    rings.iter().filter(|ring| ring.shown()).any(|ring| {
                        let message = Area {
                            height: ring.height,
                            ..Area::of(photo).grown(RING_OUTSET)
                        };
                        ring.height > photo.height && Area::of(ring).near(&message)
                    })
                });
            Ok(ringed.then_some(()))
        },
    )
}

fn open_sheet(app: &App, room_id: &str, user_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.op(Op::OpenUserInfo {
        user_id: user_id.to_owned(),
    })
    .map(drop)
}

fn small_window() -> Result<App, Failure> {
    App::launch(Demo::new().window(WINDOW.0, WINDOW.1))
}

fn percent_of(scale: f64) -> String {
    format!("{:.0}%", scale * 100.0)
}

fn says_zoom(app: &App, scale: f64) -> Outcome {
    let percent = percent_of(scale);
    app.until_inspected(
        &format!("the photo described as shown at {percent}"),
        |app| {
            let said = app.labelled(PHOTO_LABEL)?.iter().any(|photo| {
                photo
                    .description
                    .as_ref()
                    .is_some_and(|words| words.contains(&percent))
            });
            Ok(said.then_some(()))
        },
    )?;
    app.until_labelled(&format!("{percent}, fit to window"))
        .map(drop)
}

#[test]
fn a_click_on_a_photo_opens_it_whole_with_its_sender_date_and_caption() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, PHONE)?;
    let time = app
        .timeline()?
        .rows
        .iter()
        .find(|row| row.event_id == PHONE)
        .map(|row| row.timestamp.clone())
        .ok_or_else(|| Failure::new("the phone photo's row is gone"))?;

    app.click(OPEN_PHONE)?;
    let viewer = viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    assert_eq!(viewer.title, SARAH_NAME);
    assert!(viewer.sent_at.ends_with(&format!(", {time}")));
    assert_eq!(viewer.caption, PHONE_CAPTION);
    assert!(viewer.source_width > 0 && viewer.source_height > 0);
    assert_eq!(viewer.failure, "none");
    let in_view = viewed(&app)?;
    assert_eq!(in_view.file, "ready");
    assert_eq!(in_view.title, SARAH_NAME);
    assert!(!app.labelled(PHOTO_LABEL)?.is_empty());
    Ok(())
}

#[test]
fn the_photo_is_decoded_at_its_own_size() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    let viewer = viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    assert_eq!((viewer.source_width, viewer.source_height), DESK_SIZE);
    assert_eq!(app.logged_times(FETCHED), 1);
    Ok(())
}

#[test]
fn escape_closes_the_viewer_and_gives_the_keyboard_back_where_it_was() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, PHONE)?;
    app.focus_composer()?;
    let photo = app.until_inspected("the phone photo", |app| {
        Ok(app.labelled(OPEN_PHONE)?.into_iter().find(Element::shown))
    })?;
    app.activate(&photo)?;
    viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    app.until_inspected("the composer without its ring", |app| {
        Ok((!composer_ringed(app)?).then_some(()))
    })?;

    app.key(ESCAPE)?;
    closed(&app)?;
    app.until_inspected("the composer's ring back", |app| {
        Ok(composer_ringed(app)?.then_some(()))
    })
}

#[test]
fn a_click_beside_the_photo_closes_the_viewer() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    let viewer = viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    let date = app.until_inspected("the viewer's date", |app| {
        Ok(app
            .labelled(&viewer.sent_at)?
            .into_iter()
            .filter(Element::shown)
            .min_by(|above, below| above.y.total_cmp(&below.y)))
    })?;
    past_the_opening_double_click(&app)?;
    app.click_element(&date)?;
    closed(&app)
}

#[test]
fn a_slow_download_shows_the_thumbnail_until_the_whole_photo_arrives() -> Outcome {
    let app = App::launch(Demo::new().with(VIEWER, "slow"))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo's thumbnail", |viewer| {
        viewer.visible && viewer.event_id == DESK && viewer.shows == "preview"
    })?;
    assert_eq!(viewed(&app)?.file, "fetching");
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    assert_eq!(viewed(&app)?.file, "ready");
    Ok(())
}

#[test]
fn a_photo_that_cannot_be_downloaded_says_why_and_offers_another_application() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    open(&app, MISSING)?;
    let viewer = viewer_where(&app, "the missing photo's reason", |viewer| {
        viewer.visible && viewer.event_id == MISSING && viewer.failure != "none"
    })?;
    assert_eq!(viewer.failure, "download");
    assert_eq!(viewer.shows, "nothing");
    assert_eq!(viewed(&app)?.file, "download");
    app.until_labelled(OPEN_EXTERNALLY)?;
    assert!(app.labelled(ZOOM_IN)?.is_empty());
    let photo = app.until_inspected("the failed photo's place", |app| {
        Ok(app.labelled(PHOTO_LABEL)?.into_iter().next())
    })?;
    assert_eq!(photo.description.unwrap_or_default(), "");
    Ok(())
}

#[test]
fn a_message_that_is_no_photo_closes_the_viewer_it_opened() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    open(&app, TEXT_MESSAGE)?;
    app.until_logged("the lookup answered", NO_MEDIA)?;
    closed(&app)?;
    assert_eq!(app.logged_times(FETCHED), 0);
    Ok(())
}

#[test]
fn save_as_writes_the_file_the_viewer_holds_without_fetching_it_again() -> Outcome {
    let app = App::launch(Demo::new().with(
        ATTACHMENTS,
        &saves_into_the_run_directory_of(
            "save_as_writes_the_file_the_viewer_holds_without_fetching_it_again",
        ),
    ))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    let (_, saved) = save(&app)?;
    assert_copied_from(DESK_ASSET, &saved)?;
    assert_eq!(app.logged_times(FETCHED), 1);
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn full_screen_follows_the_button_and_f11_and_is_given_back_on_close() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;

    app.click(FULL_SCREEN)?;
    viewer_where(&app, "the window full screen", |viewer| viewer.full_screen)?;
    app.until_labelled(LEAVE_FULL_SCREEN)?;

    app.key(F11)?;
    viewer_where(&app, "the window back from full screen", |viewer| {
        !viewer.full_screen
    })?;

    app.key(F11)?;
    viewer_where(&app, "the window full screen again", |viewer| {
        viewer.full_screen
    })?;
    app.key(ESCAPE)?;
    let viewer = viewer_where(&app, "the viewer closed", |viewer| !viewer.visible)?;
    assert!(!viewer.full_screen);
    Ok(())
}

#[test]
fn the_viewer_draws_the_photo_fitted_under_its_bar() -> Outcome {
    let app = small_window()?;
    desk_in_a_small_window(&app)?;
    app.golden_inside("viewer-photo", SIZED_PICTURE)
}

#[test]
fn the_wheel_zooms_the_photo_at_the_pointer_and_back_to_the_fit() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let whole = view.whole();
    let fitted = view.centred(whole);
    says_zoom(&app, whole)?;

    let at = view.area.at(0.25, 0.6);
    scroll(&app, at, 0.0, WHEEL_NOTCH)?;
    let closer = view.zoomed(&fitted, at, whole * 2_f64.sqrt());
    app.until_placed(PICTURE, &closer)?;
    scroll(&app, at, 5.0, 3.0 * WHEEL_NOTCH)?;
    let closest = view.zoomed(&closer, at, whole * 4.0);
    app.until_placed(PICTURE, &closest)?;
    says_zoom(&app, whole * 4.0)?;

    scroll(&app, at, WHEEL_NOTCH, 0.0)?;
    scroll(&app, at, WHEEL_NOTCH, 5.0)?;
    app.until_placed(PICTURE, &closest)?;

    scroll(&app, at, 0.0, -4.0 * WHEEL_NOTCH)?;
    app.until_placed(PICTURE, &fitted)?;
    scroll(&app, at, 0.0, -WHEEL_NOTCH)?;
    app.until_placed(PICTURE, &fitted)?;

    scroll(&app, at, 0.0, 20.0 * WHEEL_NOTCH)?;
    says_zoom(&app, DEEPEST_ZOOM)
}

#[test]
fn a_much_larger_photo_is_drawn_at_the_fit_without_jagged_detail() -> Outcome {
    let app = small_window()?;
    jump_to(&app, PHONE)?;
    open(&app, PHONE)?;
    viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    app.golden_inside("viewer-shrunk", SIZED_PICTURE)
}

#[test]
fn a_drag_pans_the_zoomed_photo_up_to_its_edges_and_never_closes_the_viewer() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let fitted = view.centred(view.whole());
    let stage = shown_stage(&app)?;

    app.drag(&stage, 0.0, 300.0)?;
    app.until_placed(PICTURE, &fitted)?;
    assert!(app.view()?.viewer.is_some());

    app.wheel_at(view.area.at(0.5, 0.5), 0.0, 4.0 * WHEEL_NOTCH)?;
    let zoomed = view.centred(view.whole() * 4.0);
    app.until_placed(PICTURE, &zoomed)?;
    app.drag(&stage, 80.0, -60.0)?;
    app.until_placed(PICTURE, &zoomed.moved(80.0, -60.0))?;
    app.drag(&stage, 900.0, 700.0)?;
    app.until_placed(
        PICTURE,
        &Area {
            x: view.area.x,
            y: view.area.y,
            ..zoomed
        },
    )?;
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn the_buttons_step_the_zoom_and_hand_the_keyboard_on_at_the_deepest() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let fitted = view.centred(view.whole());

    app.click(ZOOM_IN)?;
    app.until_placed(PICTURE, &view.centred(0.5_f64.sqrt()))?;
    says_zoom(&app, 0.5_f64.sqrt())?;
    app.click(ZOOM_IN)?;
    app.until_placed(PICTURE, &view.centred(1.0))?;
    app.click(ZOOM_OUT)?;
    app.until_placed(PICTURE, &view.centred(0.5_f64.sqrt()))?;
    app.click("71%, fit to window")?;
    app.until_placed(PICTURE, &fitted)?;

    app.key(TAB)?;
    ringed(&app, ZOOM_IN)?;
    for _ in 0..STEPS_TO_THE_DEEPEST {
        app.key(ENTER)?;
    }
    says_zoom(&app, DEEPEST_ZOOM)?;
    ringed(&app, ZOOM_OUT)
}

#[test]
fn a_narrow_bar_leaves_the_zoom_to_the_keys_and_the_wheel() -> Outcome {
    let app = App::launch(Demo::new().window(NARROW.0, NARROW.1))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    app.until_labelled(FULL_SCREEN)?;
    assert!(app.labelled(ZOOM_IN)?.is_empty());
    let fitted = Area::of(&app.by_id(PICTURE)?);
    app.key("1")?;
    app.until_inspected("the photo at its own size", |app| {
        let shown = Area::of(&app.by_id(PICTURE)?);
        let own_size = (shown.width - f64::from(DESK_SIZE.0)).abs() < 1.0;
        Ok((own_size && shown.width > fitted.width).then_some(()))
    })
}

#[test]
fn keys_zoom_pan_and_fit_the_photo_wherever_the_focus_is() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let fitted = view.centred(view.whole());
    let whole_size = view.centred(1.0);

    app.key("+")?;
    app.until_placed(PICTURE, &view.centred(0.5_f64.sqrt()))?;
    app.key("1")?;
    app.until_placed(PICTURE, &whole_size)?;
    app.key(LEFT)?;
    app.until_placed(PICTURE, &whole_size.moved(view.area.width * PAN_SHARE, 0.0))?;
    app.key(DOWN)?;
    app.until_placed(
        PICTURE,
        &whole_size.moved(view.area.width * PAN_SHARE, -view.area.height * PAN_SHARE),
    )?;

    app.key(TAB)?;
    ringed(&app, ZOOM_OUT)?;
    app.key("0")?;
    app.until_placed(PICTURE, &fitted)?;
    app.key("-")?;
    app.until_placed(PICTURE, &fitted)
}

#[test]
fn a_double_click_shows_the_photo_at_its_own_size_and_again_fits_it() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let picture = app.by_id(PICTURE)?;
    app.double_click(&picture)?;
    app.until_placed(PICTURE, &view.centred(1.0))?;
    app.double_click(&picture)?;
    app.until_placed(PICTURE, &view.centred(view.whole()))?;
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn a_touchpad_pinch_zooms_around_the_middle_until_the_pointer_moves_then_at_it() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let whole = view.whole();
    let pinch = |permille: i32| app.op(Op::TouchpadPinch { permille }).map(drop);

    pinch(1000)?;
    pinch(2000)?;
    let doubled = view.centred(whole * 2.0);
    app.until_placed(PICTURE, &doubled)?;
    pinch(0)?;

    let at = view.area.at(0.8, 0.3);
    app.point_at(at)?;
    pinch(1000)?;
    pinch(1500)?;
    app.until_placed(PICTURE, &view.zoomed(&doubled, at, whole * 3.0))?;
    pinch(200)?;
    app.until_placed(PICTURE, &view.centred(whole))
}

#[test]
fn touchpad_pinches_are_read_only_while_the_viewer_is_open_in_a_shown_window() -> Outcome {
    let app = small_window()?;
    desk_in_a_small_window(&app)?;
    app.op(Op::CloseWindow)?;
    app.until_logged_times("the pinches let go with the window", PINCH_USE, 2)?;
    app.op(Op::ClickTray(ClickTray {
        action: Some("open".to_owned()),
        ..ClickTray::default()
    }))?;
    app.until_logged_times("the pinches read again", PINCH_USE, 3)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    app.until_logged_times("the pinches let go with the viewer", PINCH_USE, 4)?;
    let uses: Vec<(String, bool)> = app
        .logged_fields(PINCH_USE)
        .iter()
        .filter_map(|fields| {
            let by = fields.get("by")?.as_str()?.to_owned();
            Some((by, fields.get("wanted")?.as_bool()?))
        })
        .collect();
    let viewer = |wanted: bool| ("Viewer".to_owned(), wanted);
    assert_eq!(
        uses,
        [viewer(true), viewer(false), viewer(true), viewer(false)]
    );
    Ok(())
}

#[test]
fn another_photo_starts_at_its_fit_and_a_zoomed_one_runs_under_the_bar() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    app.wheel_at(view.area.at(0.5, 0.5), 0.0, 4.0 * WHEEL_NOTCH)?;
    app.until_placed(PICTURE, &view.centred(view.whole() * 4.0))?;
    app.golden("viewer-zoomed")?;

    open(&app, PHONE)?;
    viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    app.until_inspected("the phone photo fitted", |app| {
        let placed = Area::of(&app.by_id(PICTURE)?);
        Ok((placed.x >= view.area.x && placed.width <= view.area.width).then_some(()))
    })
}

#[test]
fn left_and_right_walk_the_rooms_photos_and_stop_at_the_first_and_the_last() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    let photos: Vec<String> = app
        .timeline()?
        .rows
        .iter()
        .filter(|row| row.message_type == "image")
        .map(|row| row.event_id.clone())
        .collect();
    let walked: Vec<&str> = [DESK]
        .into_iter()
        .chain(PHOTOS_AFTER_THE_DESK.map(|(photo, _)| photo))
        .collect();
    assert_eq!(photos, walked);

    open(&app, DESK)?;
    let first = viewer_where(&app, "the first photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    assert!(!first.earlier && first.later);
    app.key(LEFT)?;
    for (photo, failure) in PHOTOS_AFTER_THE_DESK {
        app.key(RIGHT)?;
        let viewer = viewer_where(&app, &format!("{photo} viewed"), |viewer| {
            viewer.event_id == photo && (viewer.shows == "picture" || viewer.failure != "none")
        })?;
        assert_eq!((photo, viewer.failure.as_str()), (photo, failure));
        assert!(viewer.earlier);
        assert_eq!(viewer.later, photo != MISSING);
    }
    app.key(RIGHT)?;
    app.key(LEFT)?;
    viewer_where(&app, "the photo before the last", |viewer| {
        viewer.event_id == WITHOUT_A_FILE
    })?;
    assert_eq!(app.handled_times(VIEW_EARLIER), 1);
    assert_eq!(app.handled_times(VIEW_LATER), PHOTOS_AFTER_THE_DESK.len());
    Ok(())
}

#[test]
fn a_step_is_announced_with_the_sender_the_date_and_the_caption() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    let desk = viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    app.key(RIGHT)?;
    let phone = viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    announced(
        &app,
        &format!("Photo from Sarah Chen, {}\n{PHONE_CAPTION}", phone.sent_at),
    )?;
    app.key(LEFT)?;
    announced(&app, &format!("Photo from Sarah Chen, {}", desk.sent_at))
}

#[test]
fn a_sideways_swipe_steps_once_and_only_while_the_photo_is_whole() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let at = view.area.at(0.5, 0.5);
    let swipe = 4.0 * WHEEL_NOTCH;

    scroll(&app, at, -swipe, 0.0)?;
    views_whole(&app, PHONE)?;
    scroll(&app, at, -swipe, 5.0)?;
    views_whole(&app, GARDEN)?;
    scroll(&app, at, swipe, 0.0)?;
    views_whole(&app, PHONE)?;

    scroll(&app, at, -swipe / 8.0, 0.0)?;
    scroll(&app, at, WHEEL_NOTCH - 1.0, -WHEEL_NOTCH)?;
    scroll(&app, at, 0.0, 4.0 * WHEEL_NOTCH)?;
    scroll(&app, at, swipe, 0.0)?;
    scroll(&app, at, -swipe, 0.0)?;
    every_command_so_far_handled(&app)?;
    assert_eq!(app.handled_times(VIEW_LATER), 2);
    assert_eq!(app.handled_times(VIEW_EARLIER), 1);

    app.key("0")?;
    app.wheel_at(at, -2.0, -6.0)?;
    scroll(&app, at, -WHEEL_NOTCH, -3.0)?;
    views_whole(&app, GARDEN)
}

#[test]
fn the_side_buttons_step_and_a_press_on_a_disabled_button_never_closes_the_viewer() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    app.click(NEXT)?;
    views_whole(&app, PHONE)?;
    app.click(PREVIOUS)?;
    views_whole(&app, DESK)?;

    app.click(PREVIOUS)?;
    app.click(ZOOM_OUT)?;
    app.click(&format!("{}, fit to window", percent_of(view.whole())))?;
    every_command_so_far_handled(&app)?;
    assert_eq!(app.handled_times(CLOSE_VIEWER), 0);
    assert_eq!(app.handled_times(VIEW_EARLIER), 1);
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn a_step_button_that_goes_out_under_the_keyboard_leaves_the_keys_to_the_photo() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    open(&app, WITHOUT_A_FILE)?;
    viewer_where(&app, "the photo before the last", |viewer| {
        viewer.event_id == WITHOUT_A_FILE && viewer.later
    })?;
    for _ in 0..TABS_FROM_THE_STAGE_TO_NEXT {
        app.key(TAB)?;
    }
    ringed(&app, NEXT)?;
    app.key(ENTER)?;
    viewer_where(&app, "the last photo", |viewer| {
        viewer.event_id == MISSING && !viewer.later
    })?;
    app.key(LEFT)?;
    viewer_where(&app, "the photo before the last again", |viewer| {
        viewer.event_id == WITHOUT_A_FILE
    })
    .map(drop)
}

#[test]
fn a_photo_that_arrives_becomes_the_next_one() -> Outcome {
    let app = App::launch(Demo::new().with(ATTACHMENTS, PICK_A_PHOTO))?;
    app.select_room(SARAH_DM)?;
    open(&app, MISSING)?;
    let last = viewer_where(&app, "the last photo's reason", |viewer| {
        viewer.event_id == MISSING && viewer.failure != "none"
    })?;
    assert!(!last.later);

    app.op(Op::PickAttachment(PickAttachment::default()))?;
    app.until("the photo picked", |view| {
        view.attachment.visible.then_some(())
    })?;
    app.op(Op::SendAttachment(SendAttachment::default()))?;
    viewer_where(&app, "a photo after the last one", |viewer| {
        viewer.event_id == MISSING && viewer.later
    })?;
    app.click(NEXT)?;
    let sent = viewer_where(&app, "the sent photo shown whole", |viewer| {
        viewer.event_id != MISSING && viewer.shows == "picture"
    })?;
    assert_eq!((sent.source_width, sent.source_height), DESK_SIZE);
    assert!(sent.earlier && !sent.later);
    Ok(())
}

#[test]
fn a_video_plays_in_the_viewer_and_pauses_by_a_click_a_key_or_its_button() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(TRIP)?;
    app.op(Op::JumpToEvent {
        event_id: CLIP.to_owned(),
    })?;
    app.click(PLAY_CLIP)?;
    let clip = clip_playing(&app)?;
    assert_eq!(clip.kind, "video");
    assert_eq!(clip.title, SARAH_NAME);
    assert_eq!(clip.caption, CLIP_CAPTION);
    assert_eq!((clip.source_width, clip.source_height), CLIP_SIZE);
    assert!(CLIP_LENGTH_MS.contains(&clip.duration_ms));
    assert!(app.labelled(ZOOM_IN)?.is_empty());

    let stage = shown_stage(&app)?;
    past_the_opening_double_click(&app)?;
    app.click_element(&stage)?;
    clip_paused(&app)?;
    app.key(SPACE)?;
    clip_playing(&app)?;
    app.click(PAUSE)?;
    clip_paused(&app)?;
    app.click(PLAY)?;
    clip_playing(&app)?;

    app.key(TAB)?;
    ringed(&app, PAUSE)?;
    app.key(SPACE)?;
    clip_paused(&app)?;

    app.key(ESCAPE)?;
    let viewer = viewer_where(&app, "the viewer closed", |viewer| !viewer.visible)?;
    assert_eq!((viewer.position_ms, viewer.duration_ms), (0, 0));
    assert_eq!(viewer.shows, "nothing");
    Ok(())
}

#[test]
fn the_seek_bar_moves_the_video_and_leaves_the_step_to_the_video_itself() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_the_clip(&app)?;
    app.key(SPACE)?;
    let paused = clip_paused(&app)?;

    app.key(TAB)?;
    app.key(TAB)?;
    let bar = app.until_inspected("the seek bar", |app| {
        Ok(app.labelled(SEEK)?.into_iter().find(Element::shown))
    })?;
    assert_eq!(bar.role.as_deref(), Some("Slider"));
    app.key(RIGHT)?;
    app.key(RIGHT)?;
    let further = viewer_where(&app, "the video ten seconds on", |viewer| {
        viewer.position_ms >= paused.position_ms + 9_000
    })?;
    assert_eq!(further.event_id, CLIP);
    app.key(LEFT)?;
    app.key(LEFT)?;
    app.key(LEFT)?;
    let started_over = viewer_where(&app, "the video at its start", |viewer| {
        viewer.position_ms < 1_000
    })?;
    assert_eq!(started_over.event_id, CLIP);
    assert_eq!(app.handled_times(VIEW_LATER), 0);
    app.golden_of("viewer-video-controls", CONTROLS)
}

#[test]
fn a_muted_video_stays_muted_across_a_step_and_the_viewer_forgets_it() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_the_clip(&app)?;
    app.click(MUTE)?;
    viewer_where(&app, "the video muted", |viewer| viewer.muted)?;

    app.key(RIGHT)?;
    let missing = viewer_where(&app, "the video without a file", |viewer| {
        viewer.event_id == CLIP_WITHOUT_A_FILE && viewer.failure != "none"
    })?;
    assert_eq!(missing.failure, "no-source");
    assert_eq!(missing.kind, "video");
    assert!(missing.earlier && !missing.later);
    assert_eq!(missing.shows, "nothing");
    assert!(app.labelled(OPEN_VIDEO_EXTERNALLY)?.is_empty());
    assert!(app.labelled(PAUSE)?.is_empty());

    app.key(LEFT)?;
    let back = clip_playing(&app)?;
    assert!(back.muted);
    app.until_labelled(UNMUTE)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    open(&app, CLIP)?;
    assert!(!clip_playing(&app)?.muted);
    Ok(())
}

#[test]
fn a_double_click_on_a_video_makes_the_window_full_screen_and_plays_on() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_the_clip(&app)?;
    let stage = shown_stage(&app)?;
    app.double_click(&stage)?;
    viewer_where(&app, "the window full screen", |viewer| {
        viewer.full_screen && viewer.playing
    })?;
    app.double_click(&stage)?;
    viewer_where(&app, "the window back from full screen", |viewer| {
        !viewer.full_screen && viewer.playing
    })?;
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn a_slow_video_shows_its_poster_until_it_plays_and_a_step_leaves_its_download() -> Outcome {
    let app = App::launch(Demo::new().with(VIDEO, "slow"))?;
    app.select_room(TRIP)?;
    open(&app, CLIP)?;
    viewer_where(&app, "the ferry video's poster", |viewer| {
        viewer.event_id == CLIP && viewer.shows == "preview"
    })?;
    app.key(RIGHT)?;
    viewer_where(&app, "the video without a file viewed", |viewer| {
        viewer.event_id == CLIP_WITHOUT_A_FILE
    })?;
    app.key(LEFT)?;
    let clip = clip_playing(&app)?;
    assert_eq!(viewed(&app)?.file, "ready");
    assert_eq!((clip.source_width, clip.source_height), CLIP_SIZE);
    Ok(())
}

#[test]
fn a_file_that_is_no_video_says_so_and_offers_another_application() -> Outcome {
    let app = App::launch(Demo::new().with(VIDEO, "unreadable"))?;
    app.select_room(TRIP)?;
    open(&app, CLIP)?;
    let viewer = viewer_where(&app, "why the video does not play", |viewer| {
        viewer.event_id == CLIP && viewer.failure != "none"
    })?;
    assert_eq!(viewer.failure, "unreadable");
    assert!(!viewer.playing);
    app.until_labelled(OPEN_VIDEO_EXTERNALLY)?;
    assert!(app.labelled(PAUSE)?.is_empty() && app.labelled(PLAY)?.is_empty());
    Ok(())
}

#[test]
fn another_room_closes_the_viewer_and_stops_its_video() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_the_clip(&app)?;
    app.select_room(RUST)?;
    let viewer = viewer_where(&app, "the viewer closed", |viewer| !viewer.visible)?;
    assert!(!viewer.playing);
    assert_eq!(viewer.shows, "nothing");
    Ok(())
}

#[test]
fn a_track_that_plays_pauses_for_a_video() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(MUSIC)?;
    app.op(Op::PlayAudio {
        event_id: TRACK.to_owned(),
    })?;
    app.until_timeline("the track playing", |timeline| {
        (timeline.audio.event_id == TRACK && timeline.audio.state == "playing").then_some(())
    })?;
    open_the_clip(&app)?;
    app.until_timeline("the track paused", |timeline| {
        (timeline.audio.event_id == TRACK && timeline.audio.state == "paused").then_some(())
    })
}

#[test]
fn an_avatar_steps_nowhere_and_saves_as_avatar_from_the_file_fetched_once() -> Outcome {
    let app = App::launch(Demo::new().with(
        ATTACHMENTS,
        &saves_into_the_run_directory_of(
            "an_avatar_steps_nowhere_and_saves_as_avatar_from_the_file_fetched_once",
        ),
    ))?;
    open_sheet(&app, SARAH_DM, SARAH)?;
    app.click(VIEW_AVATAR)?;
    views_picture(&app, "avatar", "Sarah Chen")?;
    assert!(app.labelled(NEXT)?.is_empty() && app.labelled(PREVIOUS)?.is_empty());
    app.key(RIGHT)?;
    app.key(LEFT)?;

    let (name, saved) = save(&app)?;
    assert_eq!(name, "avatar.png");
    assert_copied_from(SARAH_AVATAR, &saved)?;
    assert_eq!(app.logged_times(FETCHED), 1);
    assert_eq!(app.handled_times(VIEW_LATER), 0);
    assert_eq!(app.handled_times(VIEW_EARLIER), 0);
    Ok(())
}

#[test]
fn a_double_click_on_an_avatar_opens_it_once_and_leaves_it_at_its_fit() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_sheet(&app, SARAH_DM, SARAH)?;
    let avatar = app.until_inspected("Sarah's avatar", |app| {
        Ok(app.labelled(VIEW_AVATAR)?.into_iter().find(Element::shown))
    })?;
    app.double_click(&avatar)?;
    views_picture(&app, "avatar", "Sarah Chen")?;
    past_the_opening_double_click(&app)?;
    every_command_so_far_handled(&app)?;
    assert!(app.view()?.viewer.is_some());
    assert_eq!(app.handled_times(CLOSE_VIEWER), 0);
    let shown = Area::of(&app.by_id(PICTURE)?);
    assert!((shown.width - AVATAR_SIZE).abs() < 1.0, "{shown:?}");
    Ok(())
}

fn stays_through_the_second_press(
    app: &App,
    opener: &Element,
    shows: impl Fn(&ViewerDump) -> bool,
) -> Outcome {
    for _ in 0..DOUBLE_CLICKS_TRIED {
        app.click_element(opener)?;
        viewer_where(app, "what the first press opened", &shows)?;
        app.click_element(opener)?;
        every_command_so_far_handled(app)?;
        if app.view()?.viewer.is_some() && shows(&app.timeline()?.viewer) {
            return Ok(());
        }
        app.op(Op::CloseViewer)?;
        closed(app)?;
    }
    Err(Failure::new(
        "the second press of every double click did something in the viewer",
    ))
}

#[test]
fn the_second_press_of_a_double_click_beside_the_opened_avatar_leaves_the_viewer_open() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_sheet(&app, SARAH_DM, SARAH)?;
    let avatar = app.until_inspected("Sarah's avatar", |app| {
        Ok(app.labelled(VIEW_AVATAR)?.into_iter().find(Element::shown))
    })?;
    stays_through_the_second_press(&app, &avatar, |viewer| viewer.shows == "picture")
}

#[test]
fn the_second_press_of_a_double_click_on_the_opened_video_leaves_it_playing() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(TRIP)?;
    let clip = app.until_inspected("the ferry video's row", |app| {
        Ok(app.labelled(PLAY_CLIP)?.into_iter().find(Element::shown))
    })?;
    stays_through_the_second_press(&app, &clip, |viewer| {
        viewer.shows == "video" && viewer.playing
    })
}

#[test]
fn a_slow_banner_shows_the_sheets_smaller_copy_until_the_whole_one_arrives() -> Outcome {
    let app = App::launch(Demo::new().with(VIEWER, "slow").window(1800, 900))?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    app.click(VIEW_BANNER)?;
    app.until_inspected("the sheet's copy of the banner at its own size", |app| {
        if app.elements(SIZED_PICTURE)?.is_empty() {
            return Ok(None);
        }
        let shown = Area::of(&app.by_id(PICTURE)?);
        Ok(((shown.width - SHEET_BANNER_WIDTH).abs() < 1.0).then_some(()))
    })?;
    assert_eq!(viewed(&app)?.file, "fetching");
    views_picture(&app, "banner", VERA_NAME)?;
    assert_eq!(viewed(&app)?.file, "ready");
    app.until_inspected("the whole banner at its own size", |app| {
        let shown = Area::of(&app.by_id(PICTURE)?);
        Ok(((shown.width - BANNER_WIDTH).abs() < 1.0).then_some(()))
    })
}

#[test]
fn a_banner_that_cannot_be_downloaded_says_why_and_offers_another_application() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(VIEWER, "fetch-fails")
            .window(width, height),
    )?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    app.click(VIEW_BANNER)?;
    let viewer = viewer_where(&app, "the banner's reason", |viewer| {
        viewer.failure != "none"
    })?;
    assert_eq!(viewer.kind, "banner");
    assert_eq!(viewer.failure, "download");
    assert_eq!(viewer.shows, "nothing");
    app.click(OPEN_EXTERNALLY)?;
    app.until("the download refused again", |view| {
        (view.toast.kind == "media-download-failed").then_some(())
    })
}

#[test]
fn a_banner_whose_file_is_a_program_saves_without_an_extension() -> Outcome {
    const RUN: &str = "a_banner_whose_file_is_a_program_saves_without_an_extension";
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(
                ATTACHMENTS,
                &format!(
                    "pick=target/e2e/viewer/{RUN}/{CHOSEN_BANNER},{}",
                    saves_into_the_run_directory_of(RUN)
                ),
            )
            .window(width, height),
    )?;
    let chosen = app.dir().join(CHOSEN_BANNER);
    fs::copy(NINA_BANNER, &chosen).map_err(|e| Failure::new(format!("{NINA_BANNER}: {e}")))?;
    open_sheet(&app, MATRIX_HQ, ALEX)?;
    app.click(ADD_A_BANNER)?;
    app.until_labelled(VIEW_BANNER)?;
    fs::write(&chosen, PROGRAM).map_err(|e| Failure::new(format!("{CHOSEN_BANNER}: {e}")))?;

    app.click(VIEW_BANNER)?;
    viewer_where(&app, "why the banner does not show", |viewer| {
        viewer.failure != "none"
    })?;
    let (name, saved) = save(&app)?;
    assert_eq!(name, "banner");
    assert_eq!(saved, PROGRAM);
    Ok(())
}

#[test]
fn copy_image_copies_the_photo_at_its_own_size_and_says_so() -> Outcome {
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    views_whole(&app, DESK)?;
    app.click(MORE_OPTIONS)?;
    let keys_of = |option: &str| -> Result<Option<String>, Failure> {
        Ok(app
            .until_labelled(option)?
            .into_iter()
            .find_map(|row| row.description.filter(|keys| !keys.is_empty())))
    };
    assert_eq!(keys_of(COPY_IMAGE)?.as_deref(), Some(COPY_KEYS));
    assert_eq!(keys_of(SAVE_AS)?.as_deref(), Some(SAVE_KEYS));
    assert_eq!(keys_of(SHOW_IN_CHAT)?, None);
    app.golden_of("viewer-menu", MENU_CARD)?;

    app.click(COPY_IMAGE)?;
    app.until_labelled(COPIED_NOTICE)?;
    copied(&app, 1)?;
    assert_eq!(sizes_copied(&app), [DESK_SIZE]);
    assert_eq!(app.logged_times(FETCHED), 1);
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn control_c_copies_an_avatar_whose_menu_has_no_message_to_show() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_sheet(&app, SARAH_DM, SARAH)?;
    app.click(VIEW_AVATAR)?;
    let avatar = views_picture(&app, "avatar", "Sarah Chen")?;
    app.key(TAB)?;
    app.chord(&[CONTROL], "c")?;
    copied(&app, 1)?;
    assert_eq!(
        sizes_copied(&app),
        [(avatar.source_width, avatar.source_height)]
    );
    assert_eq!(app.logged_times(FETCHED), 1);
    app.click(MORE_OPTIONS)?;
    app.until_labelled(COPY_IMAGE)?;
    assert!(app.labelled(SHOW_IN_CHAT)?.is_empty());
    Ok(())
}

#[test]
fn a_refused_copy_is_said_until_the_next_one_begins() -> Outcome {
    let app = App::launch(Demo::new().with(VIEWER, "first-copy-fails"))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    views_whole(&app, DESK)?;
    app.chord(&[CONTROL], "c")?;
    app.until("the refused copy", |view| {
        (view.toast.kind == COPY_REFUSED && !view.image_copy.under_way).then_some(())
    })?;
    app.until_labelled(COPY_REFUSED_NOTICE)?;
    assert_eq!(app.view()?.image_copy.copied, 0);

    app.chord(&[CONTROL], "c")?;
    copied(&app, 2)?;
    assert_ne!(app.view()?.toast.kind, COPY_REFUSED);
    app.until_labelled(COPIED_NOTICE)?;
    assert_eq!(app.handled_times(DISMISS_TOAST), 0);
    assert_eq!(sizes_copied(&app), [DESK_SIZE]);
    Ok(())
}

#[test]
fn a_copy_under_way_is_made_once_and_ends_in_the_chat_when_the_viewer_closes() -> Outcome {
    let app = App::launch(Demo::new().with(VIEWER, "slow"))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    app.chord(&[CONTROL], "c")?;
    app.until_labelled(COPYING_NOTICE)?;
    app.chord(&[CONTROL], "c")?;
    app.key(ESCAPE)?;
    closed(&app)?;
    app.until_labelled(COPYING_NOTICE)?;
    app.until_labelled(COPIED_NOTICE)?;
    copied(&app, 1)?;
    assert_eq!(app.handled_times(COPY_VIEWED), 2);
    assert_eq!(sizes_copied(&app), [DESK_SIZE]);
    Ok(())
}

#[test]
fn of_two_photos_copied_at_once_the_later_one_is_kept() -> Outcome {
    let app = App::launch(Demo::new().with(VIEWER, "slow"))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    app.chord(&[CONTROL], "c")?;
    app.key(RIGHT)?;
    viewer_where(&app, "the phone photo's thumbnail", |viewer| {
        viewer.event_id == PHONE && viewer.shows == "preview"
    })?;
    app.chord(&[CONTROL], "c")?;
    let phone = viewer_where(&app, "the phone photo shown whole", |viewer| {
        shows_whole(viewer, PHONE)
    })?;
    copied(&app, 2)?;
    assert_eq!(
        sizes_copied(&app),
        [(phone.source_width, phone.source_height)]
    );
    Ok(())
}

#[test]
fn control_s_saves_the_photo_the_viewer_holds() -> Outcome {
    let app = App::launch(Demo::new().with(
        ATTACHMENTS,
        &saves_into_the_run_directory_of("control_s_saves_the_photo_the_viewer_holds"),
    ))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    views_whole(&app, DESK)?;
    app.chord(&[CONTROL], "s")?;
    let (_, saved) = saved_file(&app)?;
    assert_copied_from(DESK_ASSET, &saved)?;
    assert_eq!(app.logged_times(FETCHED), 1);
    assert!(app.view()?.viewer.is_some());
    Ok(())
}

#[test]
fn show_in_chat_takes_the_timeline_to_the_photo_stepped_to() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    app.focus_composer()?;
    open(&app, GARDEN)?;
    views_whole(&app, GARDEN)?;
    app.key(LEFT)?;
    views_whole(&app, PHONE)?;
    choose(&app, SHOW_IN_CHAT)?;
    lands_on(&app, PHONE)?;
    shown_in_the_chat(&app, OPEN_PHONE)?;
    app.until_inspected("the composer's ring back", |app| {
        Ok(composer_ringed(app)?.then_some(()))
    })
}

#[test]
fn show_in_chat_by_keys_puts_the_keyboard_on_the_photo() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    app.focus_composer()?;
    open(&app, PHONE)?;
    views_whole(&app, PHONE)?;
    for _ in 0..TABS_FROM_THE_STAGE_TO_MORE {
        app.key(TAB)?;
    }
    ringed(&app, MORE_OPTIONS)?;
    app.key(ENTER)?;
    ringed(&app, COPY_IMAGE)?;
    for _ in 0..ROWS_FROM_COPY_TO_SHOW_IN_CHAT {
        app.key(DOWN)?;
    }
    ringed(&app, SHOW_IN_CHAT)?;
    app.key(ENTER)?;
    lands_on(&app, PHONE)?;
    shown_in_the_chat(&app, OPEN_PHONE)?;
    message_ringed(&app, OPEN_PHONE)
}

#[test]
fn a_video_is_shown_in_the_chat_and_never_copied() -> Outcome {
    let app = App::launch(Demo::new())?;
    open_the_clip(&app)?;
    app.chord(&[CONTROL], "c")?;
    app.click(MORE_OPTIONS)?;
    app.until_labelled(SAVE_AS)?;
    assert!(app.labelled(COPY_IMAGE)?.is_empty());
    app.click(SHOW_IN_CHAT)?;
    lands_on(&app, CLIP)?;
    assert_eq!(app.handled_times(COPY_VIEWED), 0);
    Ok(())
}

#[test]
fn show_in_chat_brings_the_chat_back_from_under_the_call() -> Outcome {
    let (width, height) = TOO_SHORT_FOR_A_CALL_AND_THE_CHAT;
    let app = App::launch(
        Demo::new()
            .with(CALLS, "ring,ring-video")
            .window(width, height),
    )?;
    app.select_room(SARAH_DM)?;
    app.click("Answer without camera")?;
    call_in(&app, SARAH_DM, LIVE)?;
    composer_hidden(&app)?;
    open(&app, PHONE)?;
    views_whole(&app, PHONE)?;
    choose(&app, SHOW_IN_CHAT)?;
    lands_on(&app, PHONE)?;
    app.until_shown(COMPOSER).map(drop)
}
