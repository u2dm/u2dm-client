use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, TIMELINE};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{CATS, RUST};
use u2dm_e2e::key::{ALT, DOWN, ESCAPE, F6, LEFT};
use u2dm_e2e::sidebar::until_row_ringed;
use u2dm_probe::command::ProbeCommand as Op;

const BELOW_THE_COMPACT_BREAKPOINT: (u32, u32) = (700, 900);
const WIDE: (u32, u32) = (1440, 900);
const NARROWEST: (u32, u32) = (360, 760);
const BACK_TO_THE_ROOM_LIST: &str = "Back to the room list";
const SIDEBAR_WIDTH: &str = "Sidebar width";
const EMOJI_PICKER: &str = "Emoji, emotes and stickers";
const GRIP: &str = "ResizeHandle::grip";
const WIDENED_BY: f64 = 80.0;
const SAME_PLACE: f64 = 0.5;
const CHART: &str = "demo-rust-chart";
const LONG_FILE_NAME: &str =
    "IMG_20261229_123456_HDR_edited_final_version_for_the_family_album_2.jpg";
const FILE_SAVED: &str = "file-saved";
const TOAST: &str = "Toast";
const TOAST_PARTS: [&str; 2] = ["Text", "IconButton"];
const DISMISS: &str = "Dismiss";
const COMPOSER_INPUT: &str = "ComposerField::text-input";
const ROOM_SEARCH: &str = "Search rooms and spaces";
const EMOJI_SEARCH: &str = "Search emoji";
const EMOJI: &str = "PickerCell";
const BELOW_CATS: &str = "ohio gang";
const DRAFT: &str = "hello world";
const LETTERS_BEHIND_THE_CARET: usize = 3;
const REGIONS: usize = 6;

fn sidebar(app: &App) -> Result<Element, Failure> {
    app.element("Sidebar")
}

fn sidebar_handle(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the sidebar's resize handle", |app| {
        Ok(app
            .labelled(SIDEBAR_WIDTH)?
            .into_iter()
            .find(|element| element.is("ResizeHandle") && element.shown()))
    })
}

fn shown_grip(app: &App, handle: &Element) -> Result<Option<Element>, Failure> {
    Ok(app
        .descendants(handle, "Rectangle")?
        .into_iter()
        .find(|element| element.ids.iter().any(|id| id == GRIP) && element.shown()))
}

fn sidebar_settles(app: &App, what: &str, width: impl Fn(f64) -> bool) -> Result<f64, Failure> {
    app.until_inspected(what, |app| {
        let settled = sidebar(app)?.width;
        Ok(width(settled).then_some(settled))
    })
}

#[test]
fn below_the_compact_breakpoint_a_room_fills_the_window_and_back_shows_the_list() -> Outcome {
    let (width, height) = BELOW_THE_COMPACT_BREAKPOINT;
    let app = App::launch(Demo::new().window(width, height).with(TIMELINE, "deep"))?;
    app.select_room(RUST)?;
    app.until_scroll("the view held on the unread anchor", |scroll| {
        (!scroll.is("anchor-held")
            && !scroll.is("settling")
            && scroll.value("anchor-scrolls") >= Some(1))
        .then_some(())
    })?;
    assert!(!app.elements("Sidebar")?.iter().any(Element::shown));
    app.focus_composer()?;
    app.golden("room")?;

    app.click(BACK_TO_THE_ROOM_LIST)?;
    app.until_shown("RoomRow")?;
    app.golden_of("room-list", "Sidebar")
}

#[test]
fn the_sidebars_grip_sits_on_its_edge_drags_it_and_a_tap_folds_and_opens_it() -> Outcome {
    let (width, height) = WIDE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    let open = sidebar(&app)?;
    let handle = sidebar_handle(&app)?;
    let grip = shown_grip(&app, &handle)?
        .ok_or_else(|| Failure::new("the sidebar's resize handle shows no grip"))?;
    let (grip_x, grip_y) = grip.centre();
    assert!((grip_x - (open.x + open.width)).abs() < SAME_PLACE);
    assert!((grip_y - (open.y + open.height / 2.0)).abs() < SAME_PLACE);

    app.drag(&handle, WIDENED_BY, 0.0)?;
    let widened = sidebar_settles(&app, "the sidebar widened by the drag", |width| {
        (width - (open.width + WIDENED_BY)).abs() < SAME_PLACE
    })?;

    app.click_element(&sidebar_handle(&app)?)?;
    sidebar_settles(&app, "the sidebar folded to its rail", |width| {
        width < open.width
    })?;

    app.click_element(&sidebar_handle(&app)?)?;
    sidebar_settles(&app, "the sidebar open at the width it had", |width| {
        (width - widened).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn the_sidebars_grip_hides_while_a_popup_floats_over_the_chat() -> Outcome {
    let (width, height) = WIDE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    let handle = sidebar_handle(&app)?;
    assert!(shown_grip(&app, &handle)?.is_some());

    app.click(EMOJI_PICKER)?;
    app.until_inspected("the grip hidden under the emoji picker", |app| {
        Ok(shown_grip(app, &handle)?.is_none().then_some(()))
    })?;

    app.key(ESCAPE)?;
    app.until_inspected("the grip back once the picker closed", |app| {
        Ok(shown_grip(app, &handle)?.map(|_| ()))
    })
}

#[test]
fn a_long_file_name_wraps_in_the_toast_beside_a_dismiss_button_in_reach() -> Outcome {
    const RUN: &str = "a_long_file_name_wraps_in_the_toast_beside_a_dismiss_button_in_reach";
    let (width, height) = NARROWEST;
    let app = App::launch(
        Demo::new()
            .with(ATTACHMENTS, &format!("save-to=target/e2e/ui_shell/{RUN}"))
            .window(width, height),
    )?;
    app.select_room(RUST)?;
    app.op(Op::SaveFile {
        event_id: CHART.to_owned(),
        filename: LONG_FILE_NAME.to_owned(),
        mimetype: None,
    })?;
    app.until("the file saved", |view| {
        (view.toast.kind == FILE_SAVED).then_some(())
    })?;
    app.holding_inside(TOAST, &TOAST_PARTS)?;

    app.click(DISMISS)?;
    app.until("the toast dismissed", |view| {
        (view.toast.kind == "none").then_some(())
    })
}

fn input(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {label:?} field"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.is("TextInput") && element.shown()))
    })
}

fn composer(app: &App) -> Result<Element, Failure> {
    app.by_id(COMPOSER_INPUT)
}

fn until_draft(app: &App, wanted: &str) -> Outcome {
    app.until_inspected(&format!("the draft {wanted:?}"), |app| {
        let draft = composer(app)?.value.unwrap_or_default();
        Ok((draft == wanted).then_some(()))
    })
}

fn bring_the_keyboard_to_the_composer(app: &App) -> Outcome {
    for _ in 0..REGIONS {
        app.key(F6)?;
        if app.composer_focused()? {
            return Ok(());
        }
    }
    Err(Failure::new("F6 never reached the composer"))
}

#[test]
fn only_the_field_with_the_keyboard_shows_a_caret() -> Outcome {
    let app = App::launch(Demo::new())?;
    let search = input(&app, ROOM_SEARCH)?;
    app.until_caret_in(&search)?;
    app.select_room(CATS)?;
    app.until_caret_in(&search)?;
    app.until_no_caret_in(&composer(&app)?)?;

    app.chord(&[ALT], DOWN)?;
    until_row_ringed(&app, BELOW_CATS)?;
    app.until_no_caret_in(&search)?;
    app.until_no_caret_in(&composer(&app)?)?;

    app.focus_composer()?;
    app.until_caret_in(&composer(&app)?)
}

#[test]
fn a_draft_comes_back_without_a_caret_and_keeps_its_place() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(CATS)?;
    app.focus_composer()?;
    app.type_text(DRAFT)?;
    for _ in 0..LETTERS_BEHIND_THE_CARET {
        app.key(LEFT)?;
    }
    app.select_room(RUST)?;
    until_draft(&app, "")?;
    let search = input(&app, ROOM_SEARCH)?;
    app.click_element(&search)?;
    app.until_caret_in(&search)?;
    app.select_room(CATS)?;
    until_draft(&app, DRAFT)?;
    app.until_no_caret_in(&composer(&app)?)?;

    bring_the_keyboard_to_the_composer(&app)?;
    app.until_caret_in(&composer(&app)?)?;
    app.key("X")?;
    until_draft(&app, "hello woXrld")
}

#[test]
fn a_picked_emoji_leaves_the_caret_in_the_pickers_search() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(CATS)?;
    app.focus_composer()?;
    app.type_text("hi")?;
    app.click(EMOJI_PICKER)?;
    let cells = app.until_shown(EMOJI)?;
    let cell = cells.first().ok_or_else(|| Failure::new("no emoji"))?;
    app.click_element(cell)?;
    let picked = app.until_inspected("the emoji in the draft", |app| {
        Ok(composer(app)?
            .value
            .filter(|draft| draft.starts_with("hi") && draft.len() > "hi".len()))
    })?;
    app.until_caret_in(&input(&app, EMOJI_SEARCH)?)?;
    app.until_no_caret_in(&composer(&app)?)?;

    app.key(ESCAPE)?;
    app.until_caret_in(&composer(&app)?)?;
    app.key("!")?;
    until_draft(&app, &format!("{picked}!"))
}
