use std::fs;
use std::path::Path;

use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, VIEWER};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::SARAH_DM;
use u2dm_e2e::key::{ESCAPE, F11};
use u2dm_e2e::lookup::row;
use u2dm_probe::command::ProbeCommand as Op;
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
    let early = viewer_where(&app, "the viewer open on the desk photo", |viewer| {
        viewer.visible && viewer.event_id == DESK
    })?;
    assert_eq!(early.shows, "preview");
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
    let app = App::launch(Demo::new())?;
    jump_to(&app, DESK)?;
    open(&app, DESK)?;
    viewer_where(&app, "the desk photo shown whole", |viewer| {
        shows_whole(viewer, DESK)
    })?;
    shown_stage(&app)?;
    app.golden("viewer-photo")
}
