use u2dm_e2e::app::App;
use u2dm_e2e::demo::Demo;
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{
    SPACE_DESIGN, SPACE_RUST, SPACE_RUST_INFRA, SPACE_RUST_WEB, SPACE_RUST_WEB_A11Y,
    SPACE_RUST_WEB_A11Y_READERS,
};
use u2dm_e2e::key::{CONTROL, ENTER};
use u2dm_e2e::sidebar::{
    back_to, listed_names, open_row, until_level, until_row_ringed, until_rows,
};
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::{DirectoryDto, SpaceRowDto};

const WEB_ROOMS: [&str; 2] = ["Design Team", "Frontend Guild"];
const ROOM_SEARCH: &str = "Room search";
const BROWSE_ROOMS: &str = "Browse rooms in this space";

fn search(app: &App, query: &str) -> Outcome {
    app.until("the room list", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::FilterRooms {
        query: query.to_owned(),
    })
    .map(drop)
}

fn found(directory: &DirectoryDto) -> Vec<(&str, Option<&str>)> {
    directory
        .space_rows
        .iter()
        .map(|space| (space.id.as_str(), space.parent.as_deref()))
        .collect()
}

fn contents(space: &SpaceRowDto) -> (usize, usize) {
    (space.rooms, space.subspaces)
}

#[test]
fn a_search_lists_the_matching_rooms_then_the_matching_spaces() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    search(&app, "design")?;
    let design = app.until("the rooms and spaces named design", |view| {
        (listed_names(view) == ["Design Team"] && !view.directory.space_rows.is_empty())
            .then(|| view.directory.clone())
    })?;
    assert_eq!(found(&design), [(SPACE_DESIGN, None)]);
    let counts: Vec<_> = design.space_rows.iter().map(contents).collect();
    assert_eq!(counts, [(2, 0)]);
    until_rows(
        &app,
        &["Design Team, mentions you", "Design, space, mentions you"],
    )?;
    Ok(())
}

#[test]
fn a_search_finds_a_subspace_under_its_space_and_opening_it_selects_both() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    search(&app, "web")?;
    let web = app.until("the spaces named web", |view| {
        (!view.directory.space_rows.is_empty()).then(|| view.clone())
    })?;
    assert!(listed_names(&web).is_empty());
    assert_eq!(
        found(&web.directory),
        [
            (SPACE_RUST_WEB, Some("Rust")),
            (SPACE_RUST_WEB_A11Y, Some("Web"))
        ]
    );
    until_rows(
        &app,
        &[
            "Web, space in Rust, mentions you",
            "Web Accessibility, space in Web",
        ],
    )?;

    open_row(&app, "Web, space in Rust, mentions you")?;
    let opened = app.until("Web's rooms listed", |view| {
        (view.directory.listed_space.id == SPACE_RUST_WEB && listed_names(view) == WEB_ROOMS)
            .then(|| view.directory.clone())
    })?;
    assert_eq!(opened.scope, "space");
    assert_eq!(opened.space_id, SPACE_RUST);
    assert_eq!(opened.listed_space.name, "Web");
    assert_eq!(found(&opened), [(SPACE_RUST_WEB_A11Y, None)]);
    Ok(())
}

#[test]
fn a_search_reaches_a_subspace_three_levels_down_and_opens_it_with_its_way_back() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    search(&app, "screen readers")?;
    until_rows(&app, &["Screen Readers, space in Web Accessibility"])?;
    open_row(&app, "Screen Readers, space in Web Accessibility")?;
    let opened = until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    assert_eq!(opened.space_id, SPACE_RUST);
    assert_eq!(
        opened.listed_space.parent.as_deref(),
        Some("Web Accessibility")
    );
    assert_eq!(opened.listed_space.depth, 3);

    back_to(&app, "Web Accessibility")?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    Ok(())
}

fn type_and_open_the_first_match(app: &App, query: &str, match_row: &str) -> Outcome {
    ringed(app, ROOM_SEARCH)?;
    app.type_text(query)?;
    until_rows(app, &[match_row])?;
    app.key(ENTER)
}

#[test]
fn enter_in_the_search_opens_a_level_and_gives_it_the_keyboard_with_or_without_rows() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    type_and_open_the_first_match(&app, "infra", "Infra, space in Rust, new activity")?;
    until_level(&app, SPACE_RUST_INFRA)?;
    until_row_ringed(&app, "linux ricing, muted, new activity")?;

    app.chord(&[CONTROL], "k")?;
    type_and_open_the_first_match(
        &app,
        "screen readers",
        "Screen Readers, space in Web Accessibility",
    )?;
    until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    ringed(&app, BROWSE_ROOMS)
}
