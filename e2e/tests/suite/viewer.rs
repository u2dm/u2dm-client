use std::fs;
use std::path::Path;

use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, VIEWER};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::SARAH_DM;
use u2dm_e2e::key::{DOWN, ENTER, ESCAPE, F11, LEFT, TAB};
use u2dm_e2e::lookup::row;
use u2dm_e2e::zoom::{Area, ZoomView};
use u2dm_probe::command::{ClickTray, ProbeCommand as Op};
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
const MISSING: &str = "demo-sarah-view-missing-download";
const TEXT_MESSAGE: &str = "demo-sarah-3";
const NO_PHOTO: &str = "the viewed message is no photo in the timeline";
const SARAH_NAME: &str = "\u{2068}Sarah Chen\u{2069}";
const FETCHED: &str = "demo: the viewer fetches a picture";
const SAVE_CHOSEN: &str = "demo: choosing where to save without a dialog";
const SAVES_INTO_THE_RUN_DIRECTORY: &str =
    "save-to=target/e2e/viewer/save_as_writes_the_file_the_viewer_holds_without_fetching_it_again";
const MORE_OPTIONS: &str = "More options";
const SAVE_AS: &str = "Save as...";
const FULL_SCREEN: &str = "Full screen";
const LEAVE_FULL_SCREEN: &str = "Leave full screen";
const OPEN_EXTERNALLY: &str = "Try opening this image in another application";
const PHOTO_LABEL: &str = "Photo from \u{2068}Sarah Chen\u{2069}";
const STAGE: &str = "ViewerStage";
const COMPOSER: &str = "ComposerField";
const FOCUS_RING: &str = "FocusRing";
const PICTURE: &str = "ViewerStage::picture";
const SIZED_PICTURE: &str = "SizedPicture";
const BUTTON: &str = "Button";
const ZOOM_IN: &str = "Zoom in";
const ZOOM_OUT: &str = "Zoom out";
const WINDOW: (u32, u32) = (560, 700);
const NARROW: (u32, u32) = (420, 700);
const BAR: f64 = 60.0;
const INSET: f64 = 24.0;
const RING_OUTSET: f64 = 4.0;
const WHEEL_NOTCH: f64 = 60.0;
const PAN_SHARE: f64 = 0.1;
const DEEPEST_ZOOM: f64 = 8.0;
const PINCH_USE: &str = "a use of touchpad pinches changed";
const STEPS_TO_THE_DEEPEST: usize = 8;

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

fn viewer_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&ViewerDump) -> bool,
) -> Result<ViewerDump, Failure> {
    app.until_timeline(what, |timeline| {
        holds(&timeline.viewer).then(|| timeline.viewer.clone())
    })
}

fn shows_whole(viewer: &ViewerDump, event_id: &str) -> bool {
    viewer.visible && viewer.event_id == event_id && viewer.shows == "picture"
}

fn closed(app: &App) -> Outcome {
    viewer_where(app, "the viewer closed", |viewer| !viewer.visible).map(drop)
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
    Ok(view)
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

fn ringed(app: &App, label: &str) -> Outcome {
    app.until_inspected(&format!("the focus ring on {label:?}"), |app| {
        let Some(button) = app
            .labelled(label)?
            .into_iter()
            .find(|element| element.shown() && element.role.as_deref() == Some(BUTTON))
        else {
            return Ok(None);
        };
        let around = Area {
            x: button.x - RING_OUTSET,
            y: button.y - RING_OUTSET,
            width: button.width + 2.0 * RING_OUTSET,
            height: button.height + 2.0 * RING_OUTSET,
        };
        let on_it = app
            .elements(FOCUS_RING)?
            .iter()
            .any(|ring| ring.shown() && Area::of(ring).near(&around));
        Ok(on_it.then_some(()))
    })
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
    assert!(viewer.subtitle.ends_with(&format!(", {time}")));
    assert_eq!(viewer.caption, PHONE_CAPTION);
    assert!(viewer.source_width > 0 && viewer.source_height > 0);
    assert_eq!(viewer.failure, "none");
    let view = app.view()?;
    assert_eq!(view.viewer.file, "ready");
    assert_eq!(view.viewer.sender, SARAH_NAME);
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
            .labelled(&viewer.subtitle)?
            .into_iter()
            .filter(Element::shown)
            .min_by(|above, below| above.y.total_cmp(&below.y)))
    })?;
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
    assert_eq!(app.view()?.viewer.file, "fetching");
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    assert_eq!(app.view()?.viewer.file, "ready");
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
    assert_eq!(app.view()?.viewer.file, "download");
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
    app.until_logged("the lookup answered", NO_PHOTO)?;
    closed(&app)?;
    assert_eq!(app.logged_times(FETCHED), 0);
    Ok(())
}

#[test]
fn save_as_writes_the_file_the_viewer_holds_without_fetching_it_again() -> Outcome {
    let app = App::launch(Demo::new().with(ATTACHMENTS, SAVES_INTO_THE_RUN_DIRECTORY))?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    app.click(MORE_OPTIONS)?;
    app.click(SAVE_AS)?;
    let fields = app.until_logged("the save path chosen", SAVE_CHOSEN)?;
    let name = fields
        .get("path")
        .and_then(serde_json::Value::as_str)
        .and_then(|path| Path::new(path).file_name())
        .ok_or_else(|| Failure::new("the save line names no file"))?
        .to_owned();
    let path = app.dir().join(name);
    let saved = app.until_inspected("the saved photo", |_| {
        Ok(fs::read(&path).ok().filter(|bytes| !bytes.is_empty()))
    })?;
    let asset = fs::read(DESK_ASSET).map_err(|e| Failure::new(format!("{DESK_ASSET}: {e}")))?;
    assert_eq!(saved.len(), asset.len());
    assert!(saved.iter().eq(&asset));
    assert_eq!(app.logged_times(FETCHED), 1);
    assert!(app.view()?.viewer.visible);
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
    app.golden_of("viewer-photo", SIZED_PICTURE)
}

#[test]
fn the_wheel_zooms_the_photo_at_the_pointer_and_back_to_the_fit() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let whole = view.whole();
    let fitted = view.centred(whole);
    says_zoom(&app, whole)?;

    let at = view.area.at(0.25, 0.6);
    app.wheel_at(at, 0.0, WHEEL_NOTCH)?;
    let closer = view.zoomed(&fitted, at, whole * 2_f64.sqrt());
    app.until_placed(PICTURE, &closer)?;
    app.wheel_at(at, 5.0, 3.0 * WHEEL_NOTCH)?;
    let closest = view.zoomed(&closer, at, whole * 4.0);
    app.until_placed(PICTURE, &closest)?;
    says_zoom(&app, whole * 4.0)?;

    app.wheel_at(at, WHEEL_NOTCH, 0.0)?;
    app.wheel_at(at, WHEEL_NOTCH, 5.0)?;
    app.until_placed(PICTURE, &closest)?;

    app.wheel_at(at, 0.0, -4.0 * WHEEL_NOTCH)?;
    app.until_placed(PICTURE, &fitted)?;
    app.wheel_at(at, 0.0, -WHEEL_NOTCH)?;
    app.until_placed(PICTURE, &fitted)?;

    app.wheel_at(at, 0.0, 20.0 * WHEEL_NOTCH)?;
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
    app.golden_of("viewer-shrunk", SIZED_PICTURE)
}

#[test]
fn a_drag_pans_the_zoomed_photo_up_to_its_edges_and_never_closes_the_viewer() -> Outcome {
    let app = small_window()?;
    let view = desk_in_a_small_window(&app)?;
    let fitted = view.centred(view.whole());
    let stage = shown_stage(&app)?;

    app.drag(&stage, 0.0, 300.0)?;
    app.until_placed(PICTURE, &fitted)?;
    assert!(app.view()?.viewer.visible);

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
    assert!(app.view()?.viewer.visible);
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
    assert!(app.view()?.viewer.visible);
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
