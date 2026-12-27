use serde_json::{Value, json};
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, SPACE_INDEX};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    SPACE_MATRIX, SPACE_RUST, SPACE_RUST_WEB, SPACE_RUST_WEB_A11Y, SPACE_RUST_WEB_A11Y_READERS,
    demo_data,
};
use u2dm_e2e::key::{BACKSPACE, ENTER, F6, LEFT, RIGHT, SHIFT, TAB};
use u2dm_e2e::lookup::listed;
use u2dm_e2e::sidebar::{guards_presses, list_space, open_space, until_level, until_row_ringed};
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::SpaceIndexDto;

const MATRIX_DEV: &str = "!matrix-dev:demo.local";
const MATRIX_CHILDREN: usize = 17;
const PAGES: i32 = 3;
const PAGE_LOADED: &str = "loaded a space index page";
const JOINED_BEFORE_THE_ECHO: &str = "joined, waiting for sync to deliver the room";
const WINDOW: (u32, u32) = (900, 760);
const PANE: &str = "SpaceIndexPane";
const PANE_HEADER: &str = "SpaceIndexHeader";
const CLICK_AREA: &str = "ClickArea";
const BROWSE_ROOMS: &str = "Browse rooms";
const CLOSE_THE_INDEX: &str = "Close the room index";
const WEB_CHILD: &str = "Web, joined space";
const A11Y_CHILD: &str = "Web Accessibility, joined space";
const READERS_CHILD: &str = "Screen Readers, joined space";
const READERS_ROOM: &str = "Accessibility, room you can join";
const FIRST_OF_RUST: &str = "Rust Programming, joined";
const FIRST_OF_WEB: &str = "Frontend Guild, joined";
const INVITES_ROW: &str = "1 invite";
const RETRY: &str = "Retry";
const NOT_LOADED: &str = "Could not load the rooms in this space.";
const NOTHING_TO_SEE: &str = "This space has no rooms you can see.";
const DOUBLE_CLICK_TRIES: usize = 5;
const OPEN_PARENT_SPACE: &str = "OpenParentSpace";
const JOIN_SPACE_CHILD: &str = "JoinSpaceChild";
const DISMISS_TOAST: &str = "DismissToast";

fn access_of<'a>(index: &'a SpaceIndexDto, room_id: &str) -> Option<&'a str> {
    index
        .rows
        .iter()
        .find(|child| child.id == room_id)
        .map(|child| child.access.as_str())
}

fn every_page(app: &App) -> Result<SpaceIndexDto, Failure> {
    app.until("every page", |view| {
        (view.space_index.status == "complete").then(|| view.space_index.clone())
    })
}

fn open_matrix_index(app: &App) -> Result<SpaceIndexDto, Failure> {
    app.until("the Matrix space in the rail", |view| {
        view.directory
            .spaces
            .iter()
            .any(|space| space.id == SPACE_MATRIX)
            .then_some(())
    })?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_MATRIX.to_owned()),
    })?;
    app.op(Op::OpenSpaceIndex)?;
    every_page(app)
}

fn landed_pages(app: &App) -> Vec<(u64, bool)> {
    app.logged_fields(PAGE_LOADED)
        .iter()
        .filter_map(|fields| {
            Some((
                fields.get("rows")?.as_u64()?,
                fields.get("more")?.as_bool()?,
            ))
        })
        .collect()
}

#[test]
fn the_space_index_lands_its_pages_slowly_and_a_joined_room_turns_to_open_on_the_echo() -> Outcome {
    let app = App::launch(Demo::new().with(SPACE_INDEX, "slow"))?;
    let index = open_matrix_index(&app)?;
    assert_eq!(index.space_name, "Matrix");
    assert_eq!(index.pages_landed, PAGES);
    assert_eq!(index.rows.len(), MATRIX_CHILDREN);
    assert_eq!(landed_pages(&app), [(6, true), (6, true), (5, false)]);
    assert_eq!(access_of(&index, "!matrixhq:demo.local"), Some("open"));
    assert_eq!(access_of(&index, MATRIX_DEV), Some("join"));
    assert_eq!(access_of(&index, "!matrix-e2ee:demo.local"), Some("join"));
    assert_eq!(
        access_of(&index, "!matrix-design:demo.local"),
        Some("knock")
    );
    assert_eq!(
        access_of(&index, "!matrix-core:demo.local"),
        Some("invite-only")
    );

    app.op(Op::JoinSpaceChild {
        room_id: MATRIX_DEV.to_owned(),
    })?;
    app.until("Matrix Dev open once sync lists it", |view| {
        (access_of(&view.space_index, MATRIX_DEV) == Some("open") && listed(view, MATRIX_DEV))
            .then_some(())
    })?;
    Ok(())
}

#[test]
fn a_joined_room_whose_echo_is_lost_stays_joining_until_the_index_closes() -> Outcome {
    let app = App::launch(Demo::new().with(SPACE_INDEX, "no-echo"))?;
    open_matrix_index(&app)?;
    app.op(Op::JoinSpaceChild {
        room_id: MATRIX_DEV.to_owned(),
    })?;
    app.until_logged_where(
        "Matrix Dev joined before its echo",
        JOINED_BEFORE_THE_ECHO,
        |fields| fields.get("room_id").and_then(Value::as_str) == Some(MATRIX_DEV),
    )?;
    let joined = app.view()?;
    assert_eq!(access_of(&joined.space_index, MATRIX_DEV), Some("joining"));
    assert!(!listed(&joined, MATRIX_DEV));

    app.op(Op::CloseSpaceIndex)?;
    app.op(Op::OpenSpaceIndex)?;
    app.until("Matrix Dev offered again", |view| {
        (view.space_index.status == "complete"
            && access_of(&view.space_index, MATRIX_DEV) == Some("join"))
        .then_some(())
    })?;
    Ok(())
}

fn index_of(app: &App, space_name: &str) -> Result<SpaceIndexDto, Failure> {
    app.until(&format!("every page of {space_name}'s index"), |view| {
        (view.space_index.space_name == space_name && view.space_index.status == "complete")
            .then(|| view.space_index.clone())
    })
}

#[test]
fn a_joined_subspace_opens_from_the_index_at_any_depth_and_the_index_follows() -> Outcome {
    let app = App::launch(Demo::new())?;
    list_space(&app, SPACE_RUST)?;
    app.op(Op::OpenSpaceIndex)?;
    for (space_name, subspace) in [
        ("Rust", SPACE_RUST_WEB),
        ("Web", SPACE_RUST_WEB_A11Y),
        ("Web Accessibility", SPACE_RUST_WEB_A11Y_READERS),
    ] {
        let index = index_of(&app, space_name)?;
        assert_eq!(access_of(&index, subspace), Some("open-subspace"));
        app.op(Op::OpenSpaceChild {
            room_id: subspace.to_owned(),
        })?;
        let opened = until_level(&app, subspace)?;
        assert_eq!(opened.space_id, SPACE_RUST);
        assert_eq!(opened.listed_space.parent.as_deref(), Some(space_name));
    }
    index_of(&app, "Screen Readers").map(drop)
}

fn launch() -> Result<App, Failure> {
    let (width, height) = WINDOW;
    App::launch(Demo::new().window(width, height))
}

fn ways_back(app: &App) -> Result<Vec<Element>, Failure> {
    let pane = app.element(PANE)?;
    let mut buttons = app.descendants(&pane, CLICK_AREA)?;
    buttons.retain(|button| {
        button.shown()
            && button
                .label
                .as_deref()
                .is_some_and(|label| label.starts_with("Back to "))
    });
    Ok(buttons)
}

fn way_back_to(app: &App, parent: &str) -> Result<Element, Failure> {
    let label = format!("Back to {parent}");
    app.until_inspected(&format!("{label:?} in the index"), |app| {
        Ok(ways_back(app)?
            .into_iter()
            .find(|button| button.label.as_deref() == Some(label.as_str())))
    })
}

fn until_commands_so_far_are_handled(app: &App) -> Outcome {
    app.op(Op::DismissToast)?;
    app.until_handled("the command after the presses", DISMISS_TOAST)
}

#[test]
fn the_index_goes_back_up_by_its_button_and_by_keys_to_the_row_it_left() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    app.op(Op::OpenSpaceIndex)?;
    index_of(&app, "Rust")?;
    assert!(ways_back(&app)?.is_empty());

    open_space(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    index_of(&app, "Screen Readers")?;
    ringed(&app, BROWSE_ROOMS)?;
    app.key(ENTER)?;
    ringed(&app, READERS_ROOM)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, CLOSE_THE_INDEX)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, "Back to Web Accessibility")?;
    app.key(ENTER)?;
    index_of(&app, "Web Accessibility")?;
    ringed(&app, READERS_CHILD)?;

    app.key(RIGHT)?;
    index_of(&app, "Screen Readers")?;
    ringed(&app, READERS_ROOM)?;
    app.key(LEFT)?;
    index_of(&app, "Web Accessibility")?;
    ringed(&app, READERS_CHILD)?;
    app.key(BACKSPACE)?;
    index_of(&app, "Web")?;
    ringed(&app, A11Y_CHILD)?;
    announced(&app, "Rooms in Web")?;
    app.golden_of("nested", PANE_HEADER)?;

    app.click_element(&way_back_to(&app, "Rust")?)?;
    index_of(&app, "Rust")?;
    ringed(&app, WEB_CHILD)?;
    app.until_inspected("no way back from the top level", |app| {
        Ok(ways_back(app)?.is_empty().then_some(()))
    })?;
    app.key(LEFT)?;
    until_commands_so_far_are_handled(&app)?;
    assert_eq!(app.handled_times(OPEN_PARENT_SPACE), 4);
    Ok(())
}

#[test]
fn a_double_click_on_the_way_back_of_the_index_goes_up_one_level() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    app.op(Op::OpenSpaceIndex)?;
    for left in 1..=DOUBLE_CLICK_TRIES {
        open_space(&app, SPACE_RUST_WEB_A11Y)?;
        index_of(&app, "Web Accessibility")?;
        app.until_inspected("the index taking presses", |app| {
            Ok((!guards_presses(app)?).then_some(()))
        })?;
        app.click_element(&way_back_to(&app, "Web")?)?;
        index_of(&app, "Web")?;
        app.click_element(&way_back_to(&app, "Rust")?)?;
        if !guards_presses(&app)? {
            continue;
        }
        until_commands_so_far_are_handled(&app)?;
        assert_eq!(app.handled_times(OPEN_PARENT_SPACE), left);
        return Ok(());
    }
    Err(Failure::new(format!(
        "none of {DOUBLE_CLICK_TRIES} second presses came soon enough after the first"
    )))
}

fn until_index_failed(app: &App, space_name: &str) -> Outcome {
    app.until(&format!("{space_name}'s index failed"), |view| {
        (view.space_index.space_name == space_name && view.space_index.status == "failed")
            .then_some(())
    })
}

#[test]
fn a_page_that_fails_gives_the_keyboard_to_retry_and_retry_to_the_rows_it_loads() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().with(SPACE_INDEX, "fail").window(width, height))?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.op(Op::OpenSpaceIndex)?;
    until_index_failed(&app, "Rust")?;
    app.key(F6)?;
    ringed(&app, RETRY)?;
    app.key(ENTER)?;
    index_of(&app, "Rust")?;
    ringed(&app, FIRST_OF_RUST)?;

    open_space(&app, SPACE_RUST_WEB)?;
    until_index_failed(&app, "Web")?;
    ringed(&app, RETRY)?;
    announced(&app, NOT_LOADED)?;
    app.key(ENTER)?;
    index_of(&app, "Web")?;
    ringed(&app, FIRST_OF_WEB)
}

fn emptied(space_id: &str, lists: &[&str]) -> Result<Value, Failure> {
    let mut data = demo_data()?;
    let space = data
        .get_mut("spaces")
        .and_then(Value::as_array_mut)
        .and_then(|spaces| {
            spaces
                .iter_mut()
                .find(|space| space.get("id") == Some(&json!(space_id)))
        })
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Failure::new(format!("the demo data has no {space_id}")))?;
    for list in lists {
        space.insert((*list).to_owned(), json!([]));
    }
    Ok(data)
}

#[test]
fn a_subspace_with_nothing_to_show_gives_the_keyboard_to_the_way_back() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .window(width, height)
            .fixture(emptied(SPACE_RUST_WEB, &["rooms", "spaces"])?),
    )?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.op(Op::OpenSpaceIndex)?;
    index_of(&app, "Rust")?;
    app.key(F6)?;
    ringed(&app, FIRST_OF_RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    let index = index_of(&app, "Web")?;
    assert!(index.rows.is_empty());
    ringed(&app, "Back to Rust")?;
    announced(&app, NOTHING_TO_SEE)?;
    app.key(ENTER)?;
    index_of(&app, "Rust")?;
    ringed(&app, WEB_CHILD)
}

#[test]
fn a_second_press_on_open_joins_nothing_on_the_level_it_opened() -> Outcome {
    let (width, height) = WINDOW;
    for _ in 0..DOUBLE_CLICK_TRIES {
        let app = App::launch(
            Demo::new()
                .window(width, height)
                .fixture(emptied(SPACE_RUST_WEB_A11Y, &["rooms"])?),
        )?;
        list_space(&app, SPACE_RUST)?;
        open_space(&app, SPACE_RUST_WEB_A11Y)?;
        app.op(Op::OpenSpaceIndex)?;
        let open = app
            .until_labelled("Open Screen Readers")?
            .into_iter()
            .next()
            .ok_or_else(|| Failure::new("nothing opens Screen Readers"))?;
        app.click("Open Screen Readers")?;
        let join = app
            .until_labelled("Join Accessibility")?
            .into_iter()
            .next()
            .ok_or_else(|| Failure::new("nothing joins Accessibility"))?;
        assert!(
            (join.y - open.y).abs() < join.height,
            "{} {}",
            join.y,
            open.y
        );
        let in_time = guards_presses(&app)?;
        app.click("Join Accessibility")?;
        if !in_time || !guards_presses(&app)? {
            continue;
        }
        until_commands_so_far_are_handled(&app)?;
        assert_eq!(app.handled_times(JOIN_SPACE_CHILD), 0);
        return Ok(());
    }
    Err(Failure::new(format!(
        "none of {DOUBLE_CLICK_TRIES} second presses came soon enough after the first"
    )))
}
