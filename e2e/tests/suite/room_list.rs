use u2dm_e2e::app::App;
use u2dm_e2e::demo::Demo;
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{SPACE_RUST, SPACE_RUST_INFRA, SPACE_RUST_WEB};
use u2dm_probe::command::ProbeCommand as Op;

const WEB_ROOMS: [&str; 2] = ["Design Team", "Frontend Guild"];
const TAB: &str = "SubspaceTab";
const LAST_MESSAGES: [(&str, &str); 4] = [
    ("Sarah Chen", "11:"),
    ("Design Team", "Fri"),
    ("devops on-call", "Sun"),
    ("Retro Gaming", "12/11/26"),
];

fn tab_labels(app: &App) -> Result<Vec<String>, Failure> {
    let mut tabs: Vec<Element> = app
        .elements(TAB)?
        .into_iter()
        .filter(Element::shown)
        .collect();
    tabs.sort_by(|left, right| left.x.total_cmp(&right.x));
    Ok(tabs.into_iter().filter_map(|tab| tab.label).collect())
}

fn texts_of_rows(app: &App) -> Result<Vec<Vec<String>>, Failure> {
    app.elements("RoomRow")?
        .iter()
        .map(|row| {
            let texts = app.descendants(row, "Text")?;
            Ok(texts.into_iter().filter_map(|text| text.label).collect())
        })
        .collect()
}

#[test]
fn a_row_dates_its_last_message_by_time_today_by_weekday_this_week_and_by_date_before() -> Outcome {
    let app = App::launch(Demo::new().window(900, 1600))?;
    for (room, when) in LAST_MESSAGES {
        let row = app.until_inspected(&format!("{room}'s row"), |app| {
            Ok(texts_of_rows(app)?
                .into_iter()
                .find(|texts| texts.iter().any(|text| text == room)))
        })?;
        assert!(
            row.iter().any(|text| text.starts_with(when)),
            "{room}'s row says {row:?}, not {when}"
        );
    }
    Ok(())
}

#[test]
fn a_space_lists_its_subspaces_as_tabs_and_a_picked_tab_lists_its_rooms() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.until("Rust in the rail", |view| {
        view.directory
            .spaces
            .iter()
            .any(|space| space.id == SPACE_RUST)
            .then_some(())
    })?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_RUST.to_owned()),
    })?;
    let rust = app.until("Rust's rooms and subspaces", |view| {
        (view.directory.space_id == SPACE_RUST && !view.directory.subspaces.is_empty())
            .then(|| view.directory.clone())
    })?;
    assert_eq!(rust.space_name, "Rust");
    assert_eq!(rust.subspace_id, "");
    let subspaces: Vec<&str> = rust
        .subspaces
        .iter()
        .map(|space| space.id.as_str())
        .collect();
    assert_eq!(subspaces, [SPACE_RUST_WEB, SPACE_RUST_INFRA]);
    let tabs = app.until_inspected("the tabs on screen", |app| {
        let tabs = tab_labels(app)?;
        Ok((tabs.len() == 3).then_some(tabs))
    })?;
    assert_eq!(
        tabs,
        ["All in Rust", "Web, mentions you", "Infra, new activity"]
    );

    app.op(Op::SelectSubspace {
        subspace_id: Some(SPACE_RUST_WEB.to_owned()),
    })?;
    let web = app.until("Web's rooms listed", |view| {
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
    assert_eq!(web.listed_space.name, "Web");
    app.until_shown("RoomRow")?;
    app.golden_of("web-picked", "Sidebar")
}
