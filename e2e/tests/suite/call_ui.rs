use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{
    LIVE, call_dump, call_in, call_where, composer_hidden, join, notice_kind, staged, tile_says,
};
use u2dm_e2e::demo::{CALLS, Demo};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    ALEX, DESIGN, JORDAN, LINUX, NADIA, PRIYA, RUST, SARAH_DM, SPACE_RUST, demo_data_naming,
    word_longer_than_a_line,
};
use u2dm_e2e::key::{RIGHT, TAB, UP};
use u2dm_e2e::lookup::{listed, plain};
use u2dm_e2e::viewer::announced;
use u2dm_e2e::zoom::{Area, ZoomView};
use u2dm_probe::command::{JoinCall, OpenCallSheet, ProbeCommand as Op};
use u2dm_probe::timeline::call::CallTileDump;
use u2dm_probe::view::calls::ActiveCallDto;
use u2dm_probe::view::calls::sheet::CallSheetDto;

const NADIA_TILE: &str = "@nadia:matrix.org (DEMOCALLDEVICE) person";
const JORDAN_TILE: &str = "@jordan:matrix.org (DEMOCALLDEVICE) person";
const SARAH_TILE: &str = "@sarah:matrix.org (DEMOCALLDEVICE) person";
const NADIA_SCREEN: &str = "@nadia:matrix.org (DEMOCALLDEVICE) screen";
const JORDAN_SCREEN: &str = "@jordan:matrix.org (DEMOCALLDEVICE) screen";
const OWN_TILE: &str = "@alex:matrix.org (DEMODEVICE) person";
const OWN_SCREEN: &str = "@alex:matrix.org (DEMODEVICE) screen";
const TILE: &str = "CallTileView";
const UNAVAILABLE: &str = "unavailable";
const SAME_PLACE: f64 = 0.5;
const SMALLEST_GALLERY_TILE: f64 = 120.0;
const CHIME_PLAYS: &str = "a call chime plays";
const PANEL: &str = "CallDock";
const COMPOSER: &str = "ComposerField";
const HIDE_THE_CALL: &str = "Hide the call";
const SHOW_THE_CALL: &str = "Show the call";
const CALL_HEIGHT: &str = "Call height";
const CALL_WIDTH: &str = "Call width";
const SWIPE: f64 = 300.0;
const LINE_DOT: &str = "CallLine::dot";
const MUTE: &str = "Mute your microphone";
const UNMUTE: &str = "Unmute your microphone";
const LEAVE_WORD: &str = "Leave";
const CAMERA_ON: &str = "Turn your camera on";
const MONOLOGUE: u8 = 80;
const ZOOMED_SCREEN: &str = "CallTileView::zoomed-video";
const ZOOM_KEYS: &str = "CallTileView::keys";
const SCREEN_SOURCE: (f64, f64) = (2560.0, 1440.0);
const TILE_CAPTION: f64 = 24.0;
const WHEEL_NOTCH: f64 = 60.0;
const DEEPEST_SCREEN_ZOOM: f64 = 4.0;
const PAN_SHARE: f64 = 0.1;
const RING_OUTSET: f64 = 4.0;
const MOST_STOPS_TO_THE_STAGE: usize = 20;
const FOCUS_RING: &str = "FocusRing";
const ZOOM_IN: &str = "Zoom in";
const ZOOM_OUT: &str = "Zoom out";
const FIT_THE_SCREEN: &str = "Fit the whole screen";
const DIALOG: &str = "DialogCard";
const LINE_PARTS: [&str; 2] = ["Text", "LinkButton"];

fn call_app(flags: &str, width: u32, height: u32) -> Result<App, Failure> {
    App::launch(Demo::new().with(CALLS, flags).window(width, height))
}

fn call_app_naming(flags: &str, user_id: &str, name: &str) -> Result<App, Failure> {
    App::launch(
        Demo::new()
            .with(CALLS, flags)
            .window(900, 760)
            .fixture(demo_data_naming(user_id, name)?),
    )
}

fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

fn focus_on(name: &str) -> String {
    format!("Focus on {}", isolated(name))
}

fn right(element: &Element) -> f64 {
    element.x + element.width
}

fn bottom(element: &Element) -> f64 {
    element.y + element.height
}

fn middle(element: &Element) -> f64 {
    element.x + element.width / 2.0
}

fn beside_chat(panel: &Element, composer: &Element) -> bool {
    right(panel) <= composer.x + SAME_PLACE
}

fn under_chat(panel: &Element, composer: &Element) -> bool {
    bottom(composer) <= panel.y + SAME_PLACE
}

fn tile_keys(call: &ActiveCallDto) -> Vec<&str> {
    call.tiles.iter().map(|tile| tile.key.as_str()).collect()
}

fn framed<'a>(tiles: &'a [CallTileDump], key: &str) -> Option<&'a CallTileDump> {
    tiles.iter().find(|tile| tile.key == key && tile.has_frame)
}

fn says(app: &App, words: &str) -> Outcome {
    app.until_inspected(&format!("the words {words:?} on screen"), |app| {
        let shown = app
            .labelled(words)?
            .iter()
            .any(|element| element.is("Text") && element.shown());
        Ok(shown.then_some(()))
    })
}

fn shown_tiles(app: &App, count: usize) -> Result<Vec<Element>, Failure> {
    app.until_inspected(&format!("{count} call tiles on screen"), |app| {
        let tiles: Vec<Element> = app
            .elements(TILE)?
            .into_iter()
            .filter(Element::shown)
            .collect();
        Ok((tiles.len() == count).then_some(tiles))
    })
}

fn tile_labelled(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the tile {label:?}"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.is(TILE) && element.shown()))
    })
}

fn press_tile(app: &App, name: &str) -> Outcome {
    let label = focus_on(name);
    let target = app
        .until_labelled(&label)?
        .into_iter()
        .find(|element| element.is("ClickArea") && !element.is(TILE))
        .ok_or_else(|| Failure::new(format!("nothing to press on {label:?}")))?;
    app.click_element(&target)
}

fn sheet_for(app: &App, room_id: &str) -> Result<CallSheetDto, Failure> {
    app.until(&format!("the call sheet for {room_id}"), |view| {
        view.call
            .sheet
            .clone()
            .filter(|sheet| sheet.room_id == room_id)
    })
}

fn proposal(sheet: &CallSheetDto) -> (&str, bool, bool, bool) {
    (
        sheet.offer.as_str(),
        sheet.video,
        sheet.microphone,
        sheet.camera,
    )
}

fn edge(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the call's {label} edge"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.is("ResizeHandle") && element.shown()))
    })
}

fn leave_button(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the call's Leave", |app| {
        Ok(app
            .labelled("Leave the call")?
            .into_iter()
            .find(Element::shown))
    })
}

fn shown_control(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the bar's {label:?}"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.is("ClickArea") && element.shown()))
    })
}

fn leave_worded(app: &App) -> Result<bool, Failure> {
    Ok(app
        .labelled(LEAVE_WORD)?
        .iter()
        .any(|element| element.is("Text") && element.shown()))
}

fn panel_where(
    app: &App,
    what: &str,
    check: impl Fn(&Element) -> bool,
) -> Result<Element, Failure> {
    app.until_inspected(what, |app| {
        let panel = app.element(PANEL)?;
        Ok(check(&panel).then_some(panel))
    })
}

fn swipe(app: &App, over: &Element, dy: f64) -> Outcome {
    app.scroll_over(over, 0.0, dy)?;
    app.until_inspected("the swipe over the call ended", |app| {
        Ok((!app.call_swiping()?).then_some(()))
    })
}

fn view_button(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the stage's View", |app| {
        Ok(app
            .labelled("View")?
            .into_iter()
            .find(|element| element.is("ClickArea") && element.shown()))
    })
}

fn settled(app: &App) -> Outcome {
    call_where(app, "your hand and reactions ready", |call| {
        call.hand != UNAVAILABLE && call.reaction != UNAVAILABLE
    })?;
    call_dump(app, "every face drawn", |call| {
        call.people.iter().all(|person| person.has_avatar)
            && call.compact_self.iter().all(|tile| tile.has_avatar)
    })
    .map(drop)
}

fn voice_where(
    app: &App,
    what: &str,
    holds: impl Fn(Option<u8>, &ActiveCallDto) -> bool,
) -> Result<(Option<u8>, ActiveCallDto), Failure> {
    app.until(what, |view| {
        let call = view.call.active.as_ref()?;
        holds(view.call.voice, call).then(|| (view.call.voice, call.clone()))
    })
}

fn chimed(app: &App, sound: &str) -> Outcome {
    app.until_logged_where(&format!("the {sound} chime"), CHIME_PLAYS, |fields| {
        fields.get("chime").and_then(Value::as_str) == Some(sound)
    })
    .map(drop)
}

fn chimes(app: &App) -> Vec<String> {
    app.logged_fields(CHIME_PLAYS)
        .iter()
        .filter_map(|fields| fields.get("chime").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

#[test]
fn in_another_rooms_chat_the_open_call_sits_under_it_and_its_bar_leads_back() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    app.select_room(SARAH_DM)?;
    call_dump(&app, "the call open under Sarah's chat", |call| {
        call.media_shown && call.dock
    })?;
    app.until_labelled(HIDE_THE_CALL)?;
    let panel = app.element(PANEL)?;
    let composer = app.element(COMPOSER)?;
    assert!(under_chat(&panel, &composer));
    assert!((panel.x - composer.x).abs() < SAME_PLACE);
    assert!((right(&panel) - right(&composer)).abs() < SAME_PLACE);
    says(&app, "Call in Design Team")?;
    app.focus_composer()?;
    settled(&app)?;
    app.golden("elsewhere")?;
    app.click("Open the chat of Design Team")?;
    app.until_timeline("Design Team open again", |timeline| {
        (timeline.selected_room_id == DESIGN).then_some(())
    })?;
    Ok(())
}

#[test]
fn below_the_compact_breakpoint_the_open_call_stacks_its_tiles_under_the_chat() -> Outcome {
    let app = call_app("active", 420, 760)?;
    join(&app, DESIGN)?;
    shown_tiles(&app, 2)?;
    let nadia = tile_labelled(&app, &focus_on("Nadia"))?;
    let jordan = tile_labelled(&app, &focus_on("Jordan"))?;
    assert!((nadia.x - jordan.x).abs() < SAME_PLACE);
    assert!(jordan.y >= bottom(&nadia));
    let composer = app.element(COMPOSER)?;
    assert!(nadia.y >= bottom(&composer));
    app.focus_composer()?;
    settled(&app)?;
    app.golden("compact")?;
    Ok(())
}

#[test]
fn with_no_room_open_on_a_narrow_window_the_room_list_ends_above_the_dock() -> Outcome {
    let app = call_app("active", 420, 760)?;
    app.until("Design Team listed", |view| {
        listed(view, DESIGN).then_some(())
    })?;
    app.op(Op::JoinCall(JoinCall {
        room_id: Some(DESIGN.to_owned()),
        ..JoinCall::default()
    }))?;
    call_in(&app, DESIGN, LIVE)?;
    app.until_labelled("Show the call")?;
    let dock = app.element("CallDock")?;
    let list = app.element("Sidebar")?;
    assert!(bottom(&list) <= dock.y + SAME_PLACE);
    assert_eq!(app.timeline()?.selected_room_id, "");
    app.until_shown("FocusRing")?;
    settled(&app)?;
    app.golden("room-list")?;
    Ok(())
}

#[test]
fn a_space_index_over_the_call_ends_above_the_dock_which_offers_the_call() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, RUST)?;
    app.focus_composer()?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_RUST.to_owned()),
    })?;
    app.op(Op::OpenSpaceIndex)?;
    app.until("the Rust index with its avatars", |view| {
        let index = &view.space_index;
        let pictured = index.rows.iter().filter(|row| row.has_avatar_mxc).count();
        (index.status == "complete" && pictured > 0 && index.avatars_ready >= pictured)
            .then_some(())
    })?;
    app.until_labelled("Show the call")?;
    let index = app.element("SpaceIndexPane")?;
    let dock = app.element("CallDock")?;
    assert!(bottom(&index) <= dock.y + SAME_PLACE);
    call_dump(&app, "no stage under the index", |call| !call.media_shown)?;
    settled(&app)?;
    app.golden("index")?;
    Ok(())
}

#[test]
fn on_a_window_too_short_for_both_the_call_takes_the_column_until_it_is_hidden() -> Outcome {
    let app = call_app("active,cameras", 360, 420)?;
    app.select_room(DESIGN)?;
    app.focus_composer()?;
    app.op(Op::JoinCall(JoinCall::default()))?;
    call_in(&app, DESIGN, LIVE)?;
    app.until_labelled(HIDE_THE_CALL)?;
    composer_hidden(&app)?;
    call_dump(&app, "both cameras on the stage", |call| {
        call.media_shown && call.tiles.len() == 2 && call.tiles.iter().all(|tile| tile.has_frame)
    })?;
    assert!(
        app.labelled("Call only")?
            .iter()
            .all(|element| !element.shown())
    );
    settled(&app)?;
    app.golden("call-only")?;
    app.click(HIDE_THE_CALL)?;
    app.until_shown(COMPOSER)?;
    app.until_labelled(SHOW_THE_CALL)?;
    call_dump(&app, "the stage hidden for the chat", |call| {
        !call.media_shown && call.attached.is_empty()
    })?;
    app.click(SHOW_THE_CALL)?;
    composer_hidden(&app)?;
    app.key("\u{1b}")?;
    app.until_shown(COMPOSER)?;
    app.until_labelled(SHOW_THE_CALL)?;
    Ok(())
}

#[test]
fn on_a_wide_column_the_open_call_stands_beside_the_chat_with_its_bar_under_its_stage() -> Outcome {
    let app = call_app("active,cameras", 1440, 900)?;
    join(&app, DESIGN)?;
    call_dump(&app, "both cameras on the stage", |call| {
        call.media_shown && call.tiles.len() == 2 && call.tiles.iter().all(|tile| tile.has_frame)
    })?;
    let panel = app.element(PANEL)?;
    let chat = app.element("TimelineContent")?;
    let composer = app.element(COMPOSER)?;
    assert!(right(&panel) <= chat.x + SAME_PLACE);
    assert!(beside_chat(&panel, &composer));
    let inset = panel.y;
    assert!(inset > SAME_PLACE);
    assert!((bottom(&chat) - bottom(&panel) - inset).abs() < SAME_PLACE);
    assert!((bottom(&composer) - bottom(&panel)).abs() < SAME_PLACE);
    let leave = leave_button(&app)?;
    assert!(right(&leave) <= right(&panel) && bottom(&leave) <= bottom(&panel) + SAME_PLACE);
    let divider = edge(&app, CALL_WIDTH)?;
    assert!(divider.x >= right(&panel) - SAME_PLACE && right(&divider) <= chat.x + SAME_PLACE);
    app.focus_composer()?;
    settled(&app)?;
    app.golden("split")?;
    Ok(())
}

#[test]
fn the_chevron_folds_the_open_call_into_its_bar_and_opens_it_again() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    call_dump(&app, "the call open", |call| call.media_shown)?;
    let open = app.element(PANEL)?;
    let leave = leave_button(&app)?;
    app.click(HIDE_THE_CALL)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown && call.attached.is_empty()
    })?;
    let folded = panel_where(&app, "the panel down to its bar", |panel| {
        panel.height < open.height
    })?;
    assert!((leave_button(&app)?.y - leave.y).abs() < SAME_PLACE);
    assert!(under_chat(&folded, &app.element(COMPOSER)?));
    app.click(SHOW_THE_CALL)?;
    call_dump(&app, "the call open again", |call| call.media_shown)?;
    panel_where(&app, "the panel at its height again", |panel| {
        (panel.y - open.y).abs() < SAME_PLACE
    })?;
    assert!((leave_button(&app)?.y - leave.y).abs() < SAME_PLACE);
    Ok(())
}

#[test]
fn the_fill_button_gives_the_call_the_whole_column_and_takes_it_back() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let open = panel_where(&app, "the call open", |panel| panel.height > 0.0)?;
    app.click("Call only")?;
    composer_hidden(&app)?;
    panel_where(&app, "the call over the whole column", |panel| {
        panel.y < open.y && panel.height > open.height
    })?;
    app.click("Call and chat")?;
    app.until_shown(COMPOSER)?;
    panel_where(&app, "the call back at its height", |panel| {
        (panel.y - open.y).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn dragging_the_calls_top_edge_sets_its_height_and_folds_or_fills_past_its_ends() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let open = panel_where(&app, "the call open", |panel| panel.height > 0.0)?;
    app.drag(&edge(&app, CALL_HEIGHT)?, 0.0, -80.0)?;
    let taller = panel_where(&app, "the call taller", |panel| panel.y < open.y - 40.0)?;
    let composer = app.element(COMPOSER)?;
    assert!(bottom(&composer) <= taller.y + SAME_PLACE);
    app.drag(&edge(&app, CALL_HEIGHT)?, 0.0, 600.0)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    app.until_labelled(SHOW_THE_CALL)?;
    app.drag(&edge(&app, CALL_HEIGHT)?, 0.0, -700.0)?;
    composer_hidden(&app)?;
    call_dump(&app, "the call over the whole column", |call| {
        call.media_shown
    })?;
    app.drag(&edge(&app, CALL_HEIGHT)?, 0.0, 260.0)?;
    app.until_shown(COMPOSER)?;
    panel_where(
        &app,
        "the call open at the height it was dropped at",
        |panel| panel.y > open.y - 300.0 && panel.height > 0.0,
    )?;
    Ok(())
}

#[test]
fn the_call_height_edge_steps_by_keys_and_folds_past_its_floor() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let open = panel_where(&app, "the call open", |panel| panel.height > 0.0)?;
    app.increment(&edge(&app, CALL_HEIGHT)?)?;
    panel_where(&app, "the call a step taller", |panel| {
        panel.y < open.y - SAME_PLACE
    })?;
    for _ in 0..16 {
        app.decrement(&edge(&app, CALL_HEIGHT)?)?;
        if app.labelled(SHOW_THE_CALL)?.iter().any(Element::shown) {
            break;
        }
    }
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    Ok(())
}

#[test]
fn on_a_wide_column_the_edges_fold_the_call_into_its_bar_and_open_it_beside_the_chat() -> Outcome {
    let app = call_app("active", 1440, 900)?;
    join(&app, DESIGN)?;
    let composer = app.element(COMPOSER)?;
    let beside = panel_where(&app, "the call beside the chat", |panel| {
        beside_chat(panel, &composer)
    })?;
    app.drag(&edge(&app, CALL_WIDTH)?, -700.0, 0.0)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    let composer = app.element(COMPOSER)?;
    panel_where(&app, "the bar under the chat", |panel| {
        under_chat(panel, &composer)
    })?;
    app.drag(&edge(&app, CALL_HEIGHT)?, 0.0, -300.0)?;
    call_dump(&app, "the call open again", |call| call.media_shown)?;
    let composer = app.element(COMPOSER)?;
    panel_where(&app, "the call beside the chat again", |panel| {
        beside_chat(panel, &composer) && (panel.width - beside.width).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn the_separate_window_button_moves_the_call_into_its_own_window_and_back() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let windows = app.window_count()?;
    app.click("Open the call in a separate window")?;
    app.until_labelled("Back to the main window")?;
    app.until_labelled("Show the call window")?;
    app.until_inspected("a second window", |app| {
        Ok((app.window_count()? > windows).then_some(()))
    })?;
    app.until_shown(COMPOSER)?;
    app.click("Back to the main window")?;
    app.until_labelled(HIDE_THE_CALL)?;
    app.until_labelled("Open the call in a separate window")?;
    Ok(())
}

#[test]
fn a_swipe_over_the_calls_bar_moves_it_one_step_at_a_time() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let open = panel_where(&app, "the call open", |panel| panel.height > 0.0)?;
    let leave = leave_button(&app)?;
    swipe(&app, &leave, -SWIPE)?;
    composer_hidden(&app)?;
    panel_where(&app, "the call over the whole column", |panel| {
        panel.y < open.y && panel.height > open.height
    })?;
    swipe(&app, &leave, SWIPE)?;
    app.until_shown(COMPOSER)?;
    panel_where(&app, "the call back at its height", |panel| {
        (panel.y - open.y).abs() < SAME_PLACE
    })?;
    swipe(&app, &leave, SWIPE)?;
    app.until_labelled(SHOW_THE_CALL)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    swipe(&app, &leave, SWIPE)?;
    swipe(&app, &leave, -SWIPE)?;
    app.until_labelled(HIDE_THE_CALL)?;
    panel_where(&app, "the call open again, one step up", |panel| {
        (panel.y - open.y).abs() < SAME_PLACE
    })?;
    app.until_shown(COMPOSER)?;
    Ok(())
}

#[test]
fn a_swipe_over_the_stages_toolbar_moves_the_call_but_one_over_its_tiles_does_not() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let tiles = shown_tiles(&app, 2)?;
    let tile = tiles
        .first()
        .ok_or_else(|| Failure::new("no tile to scroll over"))?;
    let view = view_button(&app)?;
    swipe(&app, tile, SWIPE)?;
    swipe(&app, &view, -SWIPE)?;
    composer_hidden(&app)?;
    call_dump(&app, "the call still shown", |call| call.media_shown)?;
    Ok(())
}

#[test]
fn on_a_wide_column_a_swipe_folds_the_call_beside_the_chat_into_its_bar() -> Outcome {
    let app = call_app("active", 1440, 900)?;
    join(&app, DESIGN)?;
    let composer = app.element(COMPOSER)?;
    let beside = panel_where(&app, "the call beside the chat", |panel| {
        beside_chat(panel, &composer)
    })?;
    let leave = leave_button(&app)?;
    swipe(&app, &leave, SWIPE)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    let composer = app.element(COMPOSER)?;
    panel_where(&app, "the bar under the chat", |panel| {
        under_chat(panel, &composer)
    })?;
    let leave = leave_button(&app)?;
    swipe(&app, &leave, -SWIPE)?;
    let composer = app.element(COMPOSER)?;
    panel_where(&app, "the call beside the chat again", |panel| {
        beside_chat(panel, &composer) && (panel.width - beside.width).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn pulling_the_calls_bar_opens_the_call_to_where_it_is_let_go_and_folds_it() -> Outcome {
    let app = call_app("active,speaking", 900, 760)?;
    join(&app, RUST)?;
    app.until_labelled(SHOW_THE_CALL)?;
    let folded = panel_where(&app, "the call folded into its bar", |panel| {
        panel.height > 0.0
    })?;
    app.drag(&app.by_id(LINE_DOT)?, 0.0, -250.0)?;
    call_dump(&app, "the call open", |call| call.media_shown)?;
    panel_where(&app, "the call opened by the pull", |panel| {
        (folded.y - panel.y - 250.0).abs() < SAME_PLACE
    })?;
    app.until_shown(COMPOSER)?;
    app.drag(&app.by_id(LINE_DOT)?, 0.0, 400.0)?;
    call_dump(&app, "the call folded again", |call| !call.media_shown)?;
    panel_where(&app, "the call down to its bar", |panel| {
        (panel.y - folded.y).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn a_click_on_the_calls_grip_folds_the_call_and_opens_it_again() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    let open = panel_where(&app, "the call open", |panel| panel.height > 0.0)?;
    app.click_element(&edge(&app, CALL_HEIGHT)?)?;
    app.until_labelled(SHOW_THE_CALL)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    app.click_element(&edge(&app, CALL_HEIGHT)?)?;
    app.until_labelled(HIDE_THE_CALL)?;
    panel_where(&app, "the call open again", |panel| {
        (panel.y - open.y).abs() < SAME_PLACE
    })?;
    Ok(())
}

#[test]
fn over_another_rooms_chat_the_call_keeps_that_rooms_header_and_names_itself() -> Outcome {
    let app = call_app("active", 420, 760)?;
    join(&app, DESIGN)?;
    app.select_room(SARAH_DM)?;
    app.click("Call only")?;
    composer_hidden(&app)?;
    says(&app, "Sarah Chen")?;
    says(&app, "Call in Design Team")?;
    let back = app
        .labelled("Back to the room list")?
        .into_iter()
        .find(|element| element.is("ClickArea") && element.shown())
        .ok_or_else(|| Failure::new("no back button in the header"))?;
    let header_bottom = 2.0 * back.y + back.height;
    panel_where(
        &app,
        "the card settled a gutter under the header",
        |panel| (panel.y - header_bottom - panel.x).abs() < SAME_PLACE,
    )?;
    app.click_element(&back)?;
    app.until_shown("Sidebar")?;
    Ok(())
}

#[test]
fn over_the_whole_column_the_call_leaves_the_rooms_header_its_clicks() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, DESIGN)?;
    app.click("Call only")?;
    composer_hidden(&app)?;
    let column = app.element("TimelineView")?;
    let options = app
        .labelled("Room options")?
        .into_iter()
        .find(|element| element.is("ClickArea") && element.shown())
        .ok_or_else(|| Failure::new("no Room options in the header"))?;
    let header_bottom = 2.0 * options.y + options.height;
    panel_where(
        &app,
        "the card settled a gutter under the header",
        |panel| (panel.y - header_bottom - (panel.x - column.x)).abs() < SAME_PLACE,
    )?;
    app.click_element(&options)?;
    app.until("Design Team's room menu", |view| {
        view.room_menu
            .as_ref()
            .filter(|menu| menu.room_id == DESIGN)
            .map(drop)
    })?;
    Ok(())
}

#[test]
fn on_a_wide_column_the_folded_call_is_a_bar_centred_under_the_chat_narrower_than_it() -> Outcome {
    let app = call_app("active", 1440, 900)?;
    join(&app, DESIGN)?;
    app.click(HIDE_THE_CALL)?;
    call_dump(&app, "the call folded into its bar", |call| {
        !call.media_shown
    })?;
    let composer = app.element(COMPOSER)?;
    let folded = panel_where(&app, "the bar under the chat", |panel| {
        under_chat(panel, &composer)
    })?;
    assert!(folded.width < composer.width - SAME_PLACE);
    assert!((middle(&folded) - middle(&composer)).abs() < SAME_PLACE);
    app.click(SHOW_THE_CALL)?;
    let composer = app.element(COMPOSER)?;
    panel_where(&app, "the call beside the chat", |panel| {
        beside_chat(panel, &composer)
    })?;
    Ok(())
}

#[test]
fn the_docks_people_open_one_row_per_person_with_their_devices_and_share() -> Outcome {
    let app = call_app("active,cameras,second-device,screen-share", 900, 760)?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "Nadia on two devices, sharing", |call| {
        call.people
            .iter()
            .any(|person| person.user_id == NADIA && person.devices == 2 && person.sharing)
    })?;
    let rows: Vec<(&str, usize, bool)> = call
        .people
        .iter()
        .map(|person| (person.user_id.as_str(), person.devices, person.sharing))
        .collect();
    assert_eq!(
        rows,
        [(ALEX, 1, false), (NADIA, 2, true), (JORDAN, 1, false)]
    );
    app.click("3 in the call")?;
    app.until_labelled("You")?;
    app.until_labelled(&format!(
        "{}, Sharing their screen · 2 devices",
        isolated("Nadia")
    ))?;
    app.until_labelled(&isolated("Jordan"))?;
    settled(&app)?;
    app.golden_of("people", "CallPeopleMenu")?;
    Ok(())
}

#[test]
fn nine_people_fill_the_gallery_in_rows_with_a_short_last_row_centred() -> Outcome {
    let app = call_app("active,crowd", 900, 760)?;
    join(&app, DESIGN)?;
    app.until_labelled("9 in the call")?;
    let tiles = shown_tiles(&app, 8)?;
    let mut rows: Vec<Vec<&Element>> = Vec::new();
    for tile in &tiles {
        match rows.iter_mut().find(|row| {
            row.first()
                .is_some_and(|first| (first.y - tile.y).abs() < SAME_PLACE)
        }) {
            Some(row) => row.push(tile),
            None => rows.push(vec![tile]),
        }
    }
    let lengths: Vec<usize> = rows.iter().map(Vec::len).collect();
    assert_eq!(lengths, [3, 3, 2]);
    assert!(tiles.iter().all(|tile| tile.width >= SMALLEST_GALLERY_TILE));
    let row_centre = |row: &[&Element]| match (row.first(), row.last()) {
        (Some(first), Some(last)) => f64::midpoint(first.x, right(last)),
        _ => 0.0,
    };
    let first_centre = rows.first().map_or(0.0, |row| row_centre(row));
    let last_centre = rows.last().map_or(0.0, |row| row_centre(row));
    assert!((first_centre - last_centre).abs() < 1.0);
    settled(&app)?;
    app.golden_of("crowd", "CallBand")?;
    Ok(())
}

#[test]
fn everyones_camera_fills_their_tile_and_yours_is_mirrored() -> Outcome {
    let app = call_app("active,cameras", 900, 760)?;
    app.select_room(DESIGN)?;
    app.op(Op::JoinCall(JoinCall {
        camera: true,
        ..JoinCall::default()
    }))?;
    call_in(&app, DESIGN, LIVE)?;
    let call = call_dump(&app, "three pictures, yours after the others", |call| {
        call.tiles
            .iter()
            .map(|tile| tile.key.as_str())
            .eq([NADIA_TILE, JORDAN_TILE, OWN_TILE])
            && call.tiles.iter().all(|tile| tile.has_frame)
    })?;
    let mirrored: Vec<(&str, bool, bool)> = call
        .tiles
        .iter()
        .map(|tile| (tile.key.as_str(), tile.own, tile.mirrored))
        .collect();
    assert_eq!(
        mirrored,
        [
            (NADIA_TILE, false, false),
            (JORDAN_TILE, false, false),
            (OWN_TILE, true, true)
        ]
    );
    tile_says(&app, "Focus on You", "Camera on")?;
    tile_says(&app, &focus_on("Nadia"), "Camera on")?;
    settled(&app)?;
    app.golden_of("cameras", "CallBand")?;
    app.golden_of("camera-on", "CallCameraButton")?;
    Ok(())
}

#[test]
fn a_camera_turned_on_in_a_voice_call_shows_only_once_the_call_is_shown() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, RUST)?;
    app.click("Turn your camera on")?;
    call_where(&app, "your camera on", |call| call.camera == "on")?;
    let hidden = call_dump(&app, "your camera kept off screen", |call| {
        call.tiles
            .iter()
            .any(|tile| tile.own && !tile.feed.is_empty())
    })?;
    assert!(!hidden.media_shown);
    assert!(hidden.attached.is_empty());
    app.click("Show the call")?;
    call_dump(&app, "your camera on the stage", |call| {
        call.media_shown && call.tiles.iter().any(|tile| tile.own && tile.has_frame)
    })?;
    tile_says(&app, "Focus on You", "Camera on")?;
    Ok(())
}

#[test]
fn a_shared_screen_takes_the_stage_fitted_and_named_with_the_cameras_in_a_rail() -> Outcome {
    let app = call_app("active,cameras,screen-share", 900, 760)?;
    join(&app, DESIGN)?;
    call_where(&app, "Nadia's screen staged", |call| {
        staged(call) == Some(NADIA_SCREEN)
    })?;
    let call = call_dump(&app, "the screen and both cameras drawn", |call| {
        framed(&call.stage, NADIA_SCREEN).is_some()
            && framed(&call.tiles, NADIA_TILE).is_some()
            && framed(&call.tiles, JORDAN_TILE).is_some()
    })?;
    let screen = framed(&call.stage, NADIA_SCREEN)
        .ok_or_else(|| Failure::new("Nadia's screen is gone from the stage"))?;
    assert!(screen.screen);
    assert_eq!((screen.source_width, screen.source_height), (2560, 1440));
    assert!(
        screen.frame_width <= screen.wanted_width && screen.frame_height <= screen.wanted_height
    );
    let title = format!("{}'s screen", isolated("Nadia"));
    tile_says(&app, &title, "Screen share")?;
    let staged_tile = tile_labelled(&app, &title)?;
    for name in ["Nadia", "Jordan"] {
        let camera = tile_labelled(&app, &focus_on(name))?;
        assert!(camera.x >= right(&staged_tile));
    }
    settled(&app)?;
    app.golden_of("screen", "CallBand")?;
    Ok(())
}

fn staged_screen(app: &App) -> Result<ZoomView, Failure> {
    join(app, DESIGN)?;
    call_dump(app, "Nadia's screen drawn on the stage", |call| {
        framed(&call.stage, NADIA_SCREEN).is_some()
    })?;
    let tile = tile_labelled(app, &format!("{}'s screen", isolated("Nadia")))?;
    let area = Area::of(&tile);
    let view = ZoomView {
        area: Area {
            height: area.height - TILE_CAPTION,
            ..area
        },
        source: SCREEN_SOURCE,
    };
    app.until_placed(ZOOMED_SCREEN, &view.centred(view.whole()))?;
    Ok(view)
}

fn screen_zoom(app: &App) -> Result<String, Failure> {
    app.by_id(ZOOM_KEYS)?
        .description
        .ok_or_else(|| Failure::new("the staged screen does not say its zoom"))
}

fn percent_of(scale: f64) -> String {
    format!("{:.0}%", scale * 100.0)
}

fn focus_the_staged_screen(app: &App, view: &ZoomView) -> Outcome {
    let ringed = Area {
        x: view.area.x - RING_OUTSET,
        y: view.area.y - RING_OUTSET,
        width: view.area.width + 2.0 * RING_OUTSET,
        height: view.area.height + 2.0 * RING_OUTSET,
    };
    app.focus_composer()?;
    for _ in 0..MOST_STOPS_TO_THE_STAGE {
        app.key(TAB)?;
        let on_it = app
            .elements(FOCUS_RING)?
            .iter()
            .any(|ring| ring.shown() && Area::of(ring).near(&ringed));
        if on_it {
            return Ok(());
        }
    }
    Err(Failure::new("Tab never reached the staged screen"))
}

#[test]
fn the_wheel_zooms_a_staged_screen_at_the_pointer_and_back_to_the_whole_of_it() -> Outcome {
    let app = call_app("active,cameras,screen-share", 1200, 800)?;
    let view = staged_screen(&app)?;
    let whole = view.whole();
    let fitted = view.centred(whole);
    assert!(screen_zoom(&app)?.contains(&percent_of(whole)));

    let at = view.area.at(0.3, 0.7);
    app.wheel_at(at, 0.0, WHEEL_NOTCH)?;
    let closer = view.zoomed(&fitted, at, whole * 2_f64.sqrt());
    app.until_placed(ZOOMED_SCREEN, &closer)?;
    app.wheel_at(at, 0.0, WHEEL_NOTCH)?;
    let closest = view.zoomed(&closer, at, whole * 2.0);
    app.until_placed(ZOOMED_SCREEN, &closest)?;
    call_dump(&app, "the zoomed screen asked for at its size", |call| {
        framed(&call.stage, NADIA_SCREEN)
            .is_some_and(|tile| (f64::from(tile.wanted_width) - closest.width).abs() <= 1.0)
    })?;

    app.wheel_at(at, WHEEL_NOTCH, 0.0)?;
    app.until_placed(ZOOMED_SCREEN, &closest)?;

    app.wheel_at(at, 0.0, -2.0 * WHEEL_NOTCH)?;
    app.until_placed(ZOOMED_SCREEN, &fitted)?;
    assert!(screen_zoom(&app)?.starts_with("The whole screen"));

    app.wheel_at(at, 0.0, 20.0 * WHEEL_NOTCH)?;
    assert!(screen_zoom(&app)?.contains(&percent_of(DEEPEST_SCREEN_ZOOM)));
    Ok(())
}

#[test]
fn a_staged_screens_buttons_and_keys_zoom_by_half_powers_of_two_around_the_middle() -> Outcome {
    let app = call_app("active,cameras,screen-share", 1200, 800)?;
    let view = staged_screen(&app)?;
    let fitted = view.centred(view.whole());
    let quarter = view.centred(0.25);
    let deeper = view.centred(0.25 * 2_f64.sqrt());

    app.click(ZOOM_IN)?;
    app.until_placed(ZOOMED_SCREEN, &quarter)?;
    app.click(ZOOM_IN)?;
    app.until_placed(ZOOMED_SCREEN, &deeper)?;
    app.click(ZOOM_OUT)?;
    app.until_placed(ZOOMED_SCREEN, &quarter)?;
    app.click(ZOOM_OUT)?;
    app.until_placed(ZOOMED_SCREEN, &fitted)?;

    focus_the_staged_screen(&app, &view)?;
    app.key("+")?;
    app.key("=")?;
    app.until_placed(ZOOMED_SCREEN, &deeper)?;
    app.key("-")?;
    app.until_placed(ZOOMED_SCREEN, &quarter)?;
    for _ in 0..4 {
        app.key("+")?;
    }
    let whole_size = view.centred(1.0);
    app.until_placed(ZOOMED_SCREEN, &whole_size)?;
    app.key(RIGHT)?;
    app.key(UP)?;
    app.until_placed(
        ZOOMED_SCREEN,
        &whole_size.moved(-view.area.width * PAN_SHARE, view.area.height * PAN_SHARE),
    )?;
    app.key("0")?;
    app.until_placed(ZOOMED_SCREEN, &fitted)?;

    app.key("+")?;
    app.click(FIT_THE_SCREEN)?;
    app.until_placed(ZOOMED_SCREEN, &fitted)
}

#[test]
fn a_drag_pans_a_zoomed_screen_up_to_its_edges() -> Outcome {
    let app = call_app("active,cameras,screen-share", 1200, 800)?;
    let view = staged_screen(&app)?;
    let tile = tile_labelled(&app, &format!("{}'s screen", isolated("Nadia")))?;
    let middle = view.area.at(0.5, 0.5);
    app.wheel_at(middle, 0.0, 2.0 * WHEEL_NOTCH)?;
    let zoomed = view.centred(view.whole() * 2.0);
    app.until_placed(ZOOMED_SCREEN, &zoomed)?;

    app.drag(&tile, 60.0, -45.0)?;
    app.until_placed(ZOOMED_SCREEN, &zoomed.moved(60.0, -45.0))?;

    app.drag(&tile, view.area.width, view.area.height)?;
    app.until_placed(
        ZOOMED_SCREEN,
        &Area {
            x: view.area.x,
            y: view.area.y,
            ..zoomed
        },
    )
}

#[test]
fn a_touchpad_pinch_over_a_staged_screen_zooms_it_from_where_it_began() -> Outcome {
    let app = call_app("active,cameras,screen-share", 1200, 800)?;
    let view = staged_screen(&app)?;
    let whole = view.whole();
    let fitted = view.centred(whole);
    let pinch = |permille: i32| app.op(Op::TouchpadPinch { permille }).map(drop);

    let off_the_screen = (4.0, 4.0);
    app.point_at(off_the_screen)?;
    for permille in [1000, 2000, 0] {
        pinch(permille)?;
    }
    app.until_placed(ZOOMED_SCREEN, &fitted)?;

    let at = view.area.at(0.7, 0.4);
    app.point_at(at)?;
    pinch(1000)?;
    pinch(1600)?;
    app.until_placed(ZOOMED_SCREEN, &view.zoomed(&fitted, at, whole * 1.6))?;
    pinch(2000)?;
    let doubled = view.zoomed(&fitted, at, whole * 2.0);
    app.until_placed(ZOOMED_SCREEN, &doubled)?;
    pinch(0)?;
    app.until_placed(ZOOMED_SCREEN, &doubled)?;

    pinch(1500)?;
    app.until_placed(ZOOMED_SCREEN, &doubled)?;
    pinch(3000)?;
    app.until_placed(ZOOMED_SCREEN, &view.zoomed(&doubled, at, whole * 4.0))?;
    pinch(100)?;
    app.until_placed(ZOOMED_SCREEN, &fitted)
}

#[test]
fn sharing_your_screen_is_said_in_the_dock_whose_toggle_stops_it() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, RUST)?;
    app.click("Share your screen")?;
    let call = call_where(&app, "your screen shared", |call| {
        call.screen == "on" && tile_keys(call).contains(&OWN_SCREEN)
    })?;
    assert_eq!(
        call.compact_self.as_ref().map(|tile| tile.key.as_str()),
        Some(OWN_TILE)
    );
    says(&app, "· Sharing your screen")?;
    app.click("Stop sharing your screen")?;
    call_where(&app, "your share stopped", |call| {
        call.screen == "off" && !tile_keys(call).contains(&OWN_SCREEN)
    })?;
    app.until_labelled("Share your screen")?;
    Ok(())
}

#[test]
fn join_opens_the_sheet_for_the_video_call_with_the_microphone_and_camera_off() -> Outcome {
    let app = call_app("active", 900, 760)?;
    app.select_room(DESIGN)?;
    app.click(&format!(
        "Join the call with {} and {}",
        isolated("Nadia"),
        isolated("Jordan")
    ))?;
    let sheet = sheet_for(&app, DESIGN)?;
    assert_eq!(proposal(&sheet), ("join", true, false, false));
    assert_eq!(sheet.people, 2);
    says(&app, "Join the video call in Design Team")?;
    says(
        &app,
        &format!(
            "{} and {} are in the call",
            isolated("Nadia"),
            isolated("Jordan")
        ),
    )?;
    app.until_labelled("Join call")?;
    app.golden_of("join", "DialogCard")?;
    Ok(())
}

#[test]
fn start_in_a_chat_opens_the_sheet_for_a_voice_call_with_the_microphone_on() -> Outcome {
    let app = call_app("answers", 900, 760)?;
    app.select_room(SARAH_DM)?;
    app.click("Start a call")?;
    let sheet = sheet_for(&app, SARAH_DM)?;
    assert_eq!(proposal(&sheet), ("start", false, true, false));
    assert!(sheet.direct);
    says(&app, "Start a voice call with Sarah Chen")?;
    app.until_labelled("Start call")?;
    Ok(())
}

#[test]
fn the_room_menus_video_call_opens_a_sheet_for_a_video_call_with_the_camera_off() -> Outcome {
    let app = call_app("active", 900, 760)?;
    app.select_room(LINUX)?;
    app.click("Room options")?;
    app.click("Video call")?;
    let sheet = sheet_for(&app, LINUX)?;
    assert_eq!(proposal(&sheet), ("start", true, true, false));
    says(&app, "Start a video call in linux ricing")?;
    Ok(())
}

#[test]
fn a_video_ring_offers_to_answer_without_or_with_the_camera() -> Outcome {
    let app = call_app("ring,ring-video", 900, 760)?;
    let ring = app.until("Sarah's video ring", |view| {
        view.call
            .ring
            .clone()
            .filter(|ring| ring.room_id == SARAH_DM)
    })?;
    assert!(ring.video && ring.answerable);
    says(&app, "Incoming video call")?;
    app.until_labelled("Answer without camera")?;
    app.until_labelled("Answer with camera")?;
    Ok(())
}

#[test]
fn a_camera_that_stops_turns_its_toggle_to_try_again_and_the_status_row_offers_it() -> Outcome {
    let app = call_app("active,camera-lost", 900, 760)?;
    join(&app, RUST)?;
    app.click("Turn your camera on")?;
    call_where(&app, "your camera on", |call| call.camera == "on")?;
    let call = call_where(&app, "your camera stopped", |call| call.camera == "failed")?;
    assert_eq!(
        call.notice.as_ref().map(|notice| notice.kind.as_str()),
        Some("camera-failed")
    );
    says(&app, "Your camera did not start")?;
    let toggle = app
        .until_labelled("Try your camera again")?
        .into_iter()
        .find(|element| element.is("CallCameraButton"))
        .ok_or_else(|| Failure::new("the camera toggle does not offer Try again"))?;
    assert_eq!(
        toggle.description.as_deref(),
        Some("Your camera did not start. Shortcut: Ctrl+E")
    );
    settled(&app)?;
    app.golden_of("camera-failed", "CallDock")?;
    let retry = app
        .until_labelled("Try your camera again")?
        .into_iter()
        .find(|element| element.is("LinkButton"))
        .ok_or_else(|| Failure::new("the status row offers no Try again"))?;
    app.click_element(&retry)?;
    call_where(&app, "your camera on again", |call| {
        call.camera == "on" && call.notice.is_none()
    })?;
    Ok(())
}

#[test]
fn a_picker_closed_twice_says_sharing_did_not_start_and_offers_the_room_logs() -> Outcome {
    let app = call_app("active,share-cancelled", 900, 760)?;
    join(&app, RUST)?;
    app.click("Share your screen")?;
    call_where(&app, "the first picker open", |call| {
        call.screen == "choosing"
    })?;
    let first = call_where(&app, "the first picker closed", |call| call.screen == "off")?;
    assert_eq!(first.notice, None);
    app.click("Share your screen")?;
    call_where(&app, "the second picker closed", |call| {
        call.screen == "off"
            && call
                .notice
                .as_ref()
                .is_some_and(|notice| notice.kind == "sharing-never-started")
    })?;
    says(&app, "Screen sharing did not start")?;
    app.until_labelled("Show the room logs of Rust Programming")?;
    Ok(())
}

#[test]
fn a_long_name_wraps_in_the_calls_status_beside_its_buttons() -> Outcome {
    let name = word_longer_than_a_line();
    let app = call_app_naming("active,unreceived-media", NADIA, &name)?;
    join(&app, DESIGN)?;
    call_where(&app, "Nadia and Jordan not received", |call| {
        notice_kind(call) == Some("audio-not-received")
    })?;
    says(
        &app,
        &format!(
            "Media from {} and 1 other person could not be received",
            isolated(&name)
        ),
    )?;
    app.holding_inside("CallStatus", &LINE_PARTS)?;

    app.click("Show the connection details")?;
    app.until_labelled("Connection details")?;
    Ok(())
}

#[test]
fn a_long_name_wraps_beside_view_when_the_call_with_a_share_is_folded() -> Outcome {
    let name = word_longer_than_a_line();
    let app = call_app_naming("active,screen-share", NADIA, &name)?;
    join(&app, DESIGN)?;
    call_where(&app, "Nadia's screen on the stage", |call| {
        staged(call) == Some(NADIA_SCREEN)
    })?;
    app.click(HIDE_THE_CALL)?;
    says(
        &app,
        &format!("{} is sharing their screen", isolated(&name)),
    )?;
    app.holding_inside("ShareStatus", &LINE_PARTS)?;

    app.click(&format!("View {}'s screen", isolated(&name)))?;
    call_dump(&app, "the stage open again", |call| call.media_shown)?;
    Ok(())
}

#[test]
fn a_long_name_wraps_where_the_call_says_who_bridges_it() -> Outcome {
    let name = word_longer_than_a_line();
    let bridges = format!(
        "{} bridges the call outside end-to-end encryption",
        isolated(&name)
    );
    let app = call_app_naming("active,bridge", PRIYA, &name)?;
    app.select_room(DESIGN)?;
    app.op(Op::OpenCallSheet(OpenCallSheet {
        join: true,
        ..OpenCallSheet::default()
    }))?;
    says(&app, &bridges)?;
    app.holding_inside(DIALOG, &["Text"])?;

    app.click("Join call")?;
    call_in(&app, DESIGN, LIVE)?;
    app.click("More call options")?;
    app.click("Connection details...")?;
    says(
        &app,
        &format!("The call is end-to-end encrypted, but {bridges}"),
    )?;
    app.holding_inside(DIALOG, &["Text"])?;
    Ok(())
}

#[test]
fn a_voice_call_starts_folded_into_its_bar_which_offers_the_call_first() -> Outcome {
    let app = call_app("active", 900, 760)?;
    join(&app, RUST)?;
    app.until_labelled("Show the call")?;
    let call = call_dump(&app, "the dock without a stage", |call| {
        call.dock && !call.media_shown
    })?;
    assert!(call.attached.is_empty());
    says(&app, "Rust Programming")?;
    says(&app, "3 people")?;
    for control in [
        "Mute your microphone",
        "Turn your camera on",
        "Share your screen",
        "More call options",
        "Leave the call",
    ] {
        app.until_labelled(control)?;
    }
    settled(&app)?;
    app.golden_of("voice", "CallDock")?;
    Ok(())
}

#[test]
fn in_a_bar_of_two_rows_leave_is_a_circle_beside_the_controls() -> Outcome {
    let app = call_app("active,speaking", 900, 760)?;
    join(&app, RUST)?;
    let chevron = shown_control(&app, SHOW_THE_CALL)?;
    let mic = shown_control(&app, MUTE)?;
    let leave = leave_button(&app)?;
    assert!(bottom(&chevron) < mic.y);
    assert!((leave.y - mic.y).abs() < SAME_PLACE);
    assert!((leave.width - mic.width).abs() < SAME_PLACE);
    assert!((leave.height - mic.height).abs() < SAME_PLACE);
    assert!(!leave_worded(&app)?);
    Ok(())
}

#[test]
fn in_a_bar_of_one_row_leave_is_a_pill_two_controls_wide() -> Outcome {
    let app = call_app("active,speaking", 1100, 800)?;
    join(&app, RUST)?;
    let mic = shown_control(&app, MUTE)?;
    let camera = shown_control(&app, CAMERA_ON)?;
    let leave = leave_button(&app)?;
    let gap = camera.x - right(&mic);
    assert!((leave.y - mic.y).abs() < SAME_PLACE);
    assert!((leave.height - mic.height).abs() < SAME_PLACE);
    assert!((leave.width - (2.0 * mic.width + gap)).abs() < SAME_PLACE);
    assert!(!leave_worded(&app)?);
    Ok(())
}

#[test]
fn your_microphone_fills_while_you_speak_and_never_while_it_is_off() -> Outcome {
    let app = call_app("active,monologue", 900, 760)?;
    join(&app, RUST)?;
    let (voice, call) = voice_where(&app, "your voice heard", |voice, _| voice.is_some())?;
    assert_eq!(voice, Some(MONOLOGUE));
    assert_eq!(call.microphone, "on");
    assert!(call.compact_self.is_some_and(|tile| tile.speaking));
    call_dump(&app, "the microphone told your voice", |call| {
        call.speaking && call.voice_level == i32::from(MONOLOGUE)
    })?;
    settled(&app)?;
    app.golden_of("speaking", "CallMicButton")?;
    app.click(MUTE)?;
    let (voice, call) = voice_where(&app, "your microphone off", |_, call| {
        call.microphone == "off"
    })?;
    assert_eq!(voice, None);
    assert!(call.compact_self.is_some_and(|tile| !tile.speaking));
    call_dump(&app, "the microphone told you are not heard", |call| {
        !call.speaking
    })?;
    app.click(UNMUTE)?;
    voice_where(&app, "your voice heard again", |voice, call| {
        call.microphone == "on" && voice.is_some()
    })?;
    call_dump(&app, "the microphone told your voice again", |call| {
        call.speaking
    })?;
    Ok(())
}

#[test]
fn answering_a_video_ring_with_your_camera_stages_theirs_and_puts_yours_in_the_rail() -> Outcome {
    let app = call_app("ring,ring-video,cameras", 900, 760)?;
    app.until("Sarah's video ring", |view| {
        view.call
            .ring
            .as_ref()
            .filter(|ring| ring.room_id == SARAH_DM && ring.video)
            .map(|_| ())
    })?;
    app.click("Answer with camera")?;
    call_where(&app, "Sarah staged and you beside her", |call| {
        call.phase == LIVE && staged(call) == Some(SARAH_TILE) && tile_keys(call) == [OWN_TILE]
    })?;
    let dump = call_dump(&app, "both cameras drawn", |call| {
        framed(&call.stage, SARAH_TILE).is_some() && framed(&call.tiles, OWN_TILE).is_some()
    })?;
    assert!(framed(&dump.tiles, OWN_TILE).is_some_and(|tile| tile.mirrored));
    let sarah = tile_labelled(&app, &isolated("Sarah Chen"))?;
    let you = tile_labelled(&app, "Focus on You")?;
    assert!(you.x >= right(&sarah) && you.width < sarah.width);
    settled(&app)?;
    app.golden_of("one-to-one", "CallBand")?;
    Ok(())
}

#[test]
fn a_second_share_waits_in_the_rail_and_the_header_offers_to_view_it() -> Outcome {
    let app = call_app("active,cameras,screen-share,second-share", 900, 760)?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "Jordan's share offered", |call| {
        call.offered_share.is_some() && tile_keys(call).first() == Some(&JORDAN_SCREEN)
    })?;
    assert_eq!(staged(&call), Some(NADIA_SCREEN));
    assert_eq!(
        call.offered_share.as_deref().map(plain).as_deref(),
        Some("Jordan")
    );
    says(
        &app,
        &format!("{} is sharing their screen", isolated("Jordan")),
    )?;
    app.until_labelled(&format!("View {}'s screen", isolated("Jordan")))?;
    tile_labelled(&app, &format!("Focus on {}'s screen", isolated("Jordan")))?;
    call_dump(&app, "both screens drawn", |call| {
        framed(&call.stage, NADIA_SCREEN).is_some() && framed(&call.tiles, JORDAN_SCREEN).is_some()
    })?;
    settled(&app)?;
    app.golden_of("second-share", "CallBand")?;
    Ok(())
}

#[test]
fn a_share_that_ends_gives_the_stage_back_and_says_so_until_it_returns() -> Outcome {
    let app = call_app(
        "active,cameras,screen-share,screen-share-ends,screen-share-restarts",
        900,
        760,
    )?;
    join(&app, DESIGN)?;
    call_where(&app, "Nadia's screen staged", |call| {
        staged(call) == Some(NADIA_SCREEN)
    })?;
    let ended = call_where(&app, "Nadia's share ended", |call| {
        staged(call).is_none() && call.ended_share.is_some()
    })?;
    assert_eq!(
        ended
            .ended_share
            .as_ref()
            .map(|news| (news.serial, plain(&news.who))),
        Some((1, "Nadia".to_owned()))
    );
    assert_eq!(tile_keys(&ended), [NADIA_TILE, JORDAN_TILE]);
    says(
        &app,
        &format!("{} stopped sharing their screen", isolated("Nadia")),
    )?;
    let restarted = call_where(&app, "Nadia's share back on the stage", |call| {
        staged(call) == Some(NADIA_SCREEN)
            && call
                .started_share
                .as_ref()
                .is_some_and(|news| news.serial == 2)
    })?;
    assert_eq!(
        restarted
            .shares
            .iter()
            .map(|who| plain(who))
            .collect::<Vec<_>>(),
        ["Nadia"]
    );
    Ok(())
}

#[test]
fn a_pinned_member_who_leaves_hands_the_stage_back_to_the_rule() -> Outcome {
    let app = call_app("active,cameras,member-leaves", 900, 760)?;
    join(&app, DESIGN)?;
    press_tile(&app, "Jordan")?;
    call_where(&app, "Jordan pinned", |call| {
        staged(call) == Some(JORDAN_TILE) && call.stage_chosen
    })?;
    app.until_labelled(&format!("Unpin {}", isolated("Jordan")))?;
    let call = call_where(&app, "Nadia staged by the rule", |call| {
        staged(call) == Some(NADIA_TILE) && !call.stage_chosen
    })?;
    assert!(tile_keys(&call).is_empty());
    let news = call.people_news.as_ref().map(|news| {
        (
            news.change.as_str(),
            news.left.iter().map(|who| plain(who)).collect::<Vec<_>>(),
        )
    });
    assert_eq!(news, Some(("left", vec!["Jordan".to_owned()])));
    app.until_labelled("Show the gallery")?;
    Ok(())
}

#[test]
fn someone_leaving_the_call_chimes_and_is_announced_by_name() -> Outcome {
    let app = call_app("active,member-leaves", 900, 760)?;
    join(&app, DESIGN)?;
    let left = call_where(&app, "Jordan gone", |call| {
        call.people_news
            .as_ref()
            .is_some_and(|news| news.change == "left")
    })?;
    let news = left.people_news.as_ref().map(|news| {
        (
            news.serial,
            news.left.iter().map(|who| plain(who)).collect::<Vec<_>>(),
            news.sounds,
        )
    });
    assert_eq!(news, Some((1, vec!["Jordan".to_owned()], true)));
    chimed(&app, "Left")?;
    announced(&app, "Jordan left the call")?;
    Ok(())
}

#[test]
fn someone_leaving_and_joining_again_chimes_and_is_announced_by_name() -> Outcome {
    let app = call_app("active,member-leaves,member-returns", 900, 760)?;
    join(&app, DESIGN)?;
    let back = call_where(&app, "Jordan back", |call| {
        call.people_news
            .as_ref()
            .is_some_and(|news| news.change == "joined")
    })?;
    let joined = back.people_news.as_ref().map(|news| {
        (
            news.serial,
            news.joined.iter().map(|who| plain(who)).collect::<Vec<_>>(),
        )
    });
    assert_eq!(joined, Some((2, vec!["Jordan".to_owned()])));
    chimed(&app, "Joined")?;
    assert_eq!(chimes(&app), ["Left", "Joined"]);
    announced(&app, "Jordan joined the call")?;
    Ok(())
}

#[test]
fn a_portrait_camera_fills_the_stage_cropped_until_fit_whole_videos() -> Outcome {
    let app = call_app("active,cameras,portrait", 900, 760)?;
    join(&app, DESIGN)?;
    press_tile(&app, "Jordan")?;
    let cropped = call_dump(
        &app,
        "Jordan's portrait camera cropped to its box",
        |call| {
            framed(&call.stage, JORDAN_TILE).is_some_and(|tile| {
                tile.source_height > tile.source_width && tile.frame_height > tile.wanted_height
            })
        },
    )?;
    let boxed = framed(&cropped.stage, JORDAN_TILE)
        .map(|tile| tile.wanted_height)
        .ok_or_else(|| Failure::new("Jordan's camera left the stage"))?;
    app.click("View")?;
    app.click("Fit whole videos")?;
    call_dump(&app, "Jordan's camera given the whole stage", |call| {
        framed(&call.stage, JORDAN_TILE).is_some_and(|tile| tile.wanted_height > boxed)
    })?;
    app.click("View")?;
    app.until_labelled("Fill tiles with video")?;
    Ok(())
}

#[test]
fn a_pinned_camera_that_goes_off_keeps_the_stage_on_their_avatar() -> Outcome {
    let app = call_app("active,cameras,camera-toggles", 900, 760)?;
    join(&app, DESIGN)?;
    press_tile(&app, "Nadia")?;
    call_where(&app, "Nadia pinned", |call| {
        staged(call) == Some(NADIA_TILE) && call.stage_chosen
    })?;
    call_where(&app, "Nadia's camera off on the stage", |call| {
        staged(call) == Some(NADIA_TILE)
            && call.stage.as_ref().is_some_and(|tile| tile.video.is_none())
    })?;
    call_dump(&app, "her avatar on the stage", |call| {
        call.stage
            .iter()
            .any(|tile| tile.key == NADIA_TILE && tile.has_avatar && tile.feed.is_empty())
    })?;
    call_where(&app, "Nadia's camera back on the stage", |call| {
        staged(call) == Some(NADIA_TILE)
            && call.stage.as_ref().is_some_and(|tile| tile.video.is_some())
    })?;
    Ok(())
}

#[test]
fn reactions_show_on_their_tiles_and_send_a_reaction_opens_the_menu() -> Outcome {
    let app = call_app("active,reactions", 1024, 768)?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "both reactions on their tiles", |call| {
        call.tiles.iter().all(|tile| tile.reaction.is_some())
    })?;
    let reactions: Vec<(&str, &str, &str)> = call
        .tiles
        .iter()
        .filter_map(|tile| {
            tile.reaction.as_ref().map(|reaction| {
                (
                    tile.key.as_str(),
                    reaction.emoji.as_str(),
                    reaction.name.as_str(),
                )
            })
        })
        .collect();
    assert_eq!(
        reactions,
        [(NADIA_TILE, "👍", "thumbsup"), (JORDAN_TILE, "🎉", "party")]
    );
    app.click("Send a reaction")?;
    app.until_labelled("Thumbs up")?;
    let cells = app.until_inspected("the reactions menu's cells", |app| {
        let cells = app
            .elements("ReactionCell")?
            .into_iter()
            .filter(Element::shown)
            .count();
        Ok((cells > 0).then_some(cells))
    })?;
    assert_eq!(cells, 17);
    settled(&app)?;
    app.golden_of("reactions", "CallReactionsMenu")?;
    Ok(())
}
