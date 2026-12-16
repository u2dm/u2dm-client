use u2dm_e2e::app::App;
use u2dm_e2e::demo::Demo;
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{SPACE_DESIGN, SPACE_RUST, SPACE_RUST_WEB};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;

const WEB_ROOMS: [&str; 2] = ["Design Team", "Frontend Guild"];
const ROW: &str = "RoomRow";

fn listed_names(view: &ViewDto) -> Vec<&str> {
    view.directory
        .rooms
        .iter()
        .map(|room| room.name.as_str())
        .collect()
}

fn row_labels(app: &App) -> Result<Vec<String>, Failure> {
    let mut rows: Vec<Element> = app
        .elements(ROW)?
        .into_iter()
        .filter(Element::shown)
        .collect();
    rows.sort_by(|above, below| above.y.total_cmp(&below.y));
    Ok(rows.into_iter().filter_map(|row| row.label).collect())
}

fn search(app: &App, query: &str) -> Outcome {
    app.until("the room list", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::FilterRooms {
        query: query.to_owned(),
    })
    .map(drop)
}

#[test]
fn a_search_lists_the_matching_rooms_then_the_matching_spaces() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    search(&app, "design")?;
    let found = app.until("the rooms and spaces named design", |view| {
        (listed_names(view) == ["Design Team"] && !view.directory.space_matches.is_empty())
            .then(|| view.directory.space_matches.clone())
    })?;
    let spaces: Vec<(&str, Option<&str>, usize)> = found
        .iter()
        .map(|space| (space.id.as_str(), space.parent.as_deref(), space.rooms))
        .collect();
    assert_eq!(spaces, [(SPACE_DESIGN, None, 2)]);
    let labels = app.until_inspected("both rows on screen", |app| {
        let labels = row_labels(app)?;
        Ok((labels.len() == 2).then_some(labels))
    })?;
    assert_eq!(labels, ["Design Team, mentions you", "Design, space"]);
    Ok(())
}

#[test]
fn a_search_finds_a_subspace_under_its_space_and_opening_it_selects_both() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    search(&app, "web")?;
    let found = app.until("the spaces named web", |view| {
        (!view.directory.space_matches.is_empty()).then(|| view.clone())
    })?;
    assert!(listed_names(&found).is_empty());
    let spaces: Vec<(&str, Option<&str>)> = found
        .directory
        .space_matches
        .iter()
        .map(|space| (space.id.as_str(), space.parent.as_deref()))
        .collect();
    assert_eq!(spaces, [(SPACE_RUST_WEB, Some("Rust"))]);
    app.until_labelled("Web, space in Rust")?;

    app.op(Op::OpenSpace {
        space_id: SPACE_RUST_WEB.to_owned(),
    })?;
    let opened = app.until("Web's rooms listed", |view| {
        let directory = &view.directory;
        let rooms: Vec<&str> = directory
            .rooms
            .iter()
            .map(|room| room.name.as_str())
            .collect();
        (directory.subspace_id == SPACE_RUST_WEB
            && directory.listed_space.id == SPACE_RUST_WEB
            && rooms == WEB_ROOMS)
            .then(|| directory.clone())
    })?;
    assert_eq!(opened.scope, "space");
    assert_eq!(opened.space_id, SPACE_RUST);
    assert_eq!(opened.listed_space.name, "Web");
    assert!(opened.space_matches.is_empty());
    Ok(())
}
