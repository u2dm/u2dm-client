use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, SPACE_INDEX};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    SPACE_MATRIX, SPACE_RUST, SPACE_RUST_WEB, SPACE_RUST_WEB_A11Y, SPACE_RUST_WEB_A11Y_READERS,
};
use u2dm_e2e::lookup::listed;
use u2dm_e2e::sidebar::{list_space, until_level};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::SpaceIndexDto;

const MATRIX_DEV: &str = "!matrix-dev:demo.local";
const MATRIX_CHILDREN: usize = 17;
const PAGES: i32 = 3;
const PAGE_LOADED: &str = "loaded a space index page";
const JOINED_BEFORE_THE_ECHO: &str = "joined, waiting for sync to deliver the room";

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
