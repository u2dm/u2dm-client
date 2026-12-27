use serde_json::{Value, json};
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, MOTION};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    DESIGN, FRONTEND, MATRIX_HQ, RUST, SPACE_RUST, SPACE_RUST_INFRA, SPACE_RUST_WEB,
    SPACE_RUST_WEB_A11Y, SPACE_RUST_WEB_A11Y_READERS, SPACE_SOCIAL, demo_data,
};
use u2dm_e2e::key::{ALT, BACKSPACE, DOWN, END, ENTER, LEFT, RIGHT, SHIFT, TAB, UP};
use u2dm_e2e::sidebar::{
    back_to, guards_presses, list_space, listed_names, open_row, open_space, rows, subspace_ids,
    until_level, until_row, until_row_ringed, until_rows,
};
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::{OpenRoomLink, ProbeCommand as Op};
use u2dm_probe::view::rooms::{DirectoryDto, SpaceRowDto};

const WINDOW: (u32, u32) = (900, 760);
const SHORT_WINDOW: (u32, u32) = (900, 420);
const LAST_MESSAGES: [(&str, &str); 4] = [
    ("Sarah Chen", "11:"),
    ("Design Team", "Fri"),
    ("devops on-call", "Sun"),
    ("Retro Gaming", "12/11/26"),
];
const SIDEBAR: &str = "Sidebar";
const SIDEBAR_WIDTH: &str = "Sidebar width";
const FOLDED_SIDEBAR: f64 = 140.0;
const LEEWAY: f64 = 0.5;
const LEVEL_SLIDE: f64 = 24.0;
const COLUMN_HEADER: &str = "RoomColumnHeader";
const SELECTION_JOINT: &str = "SelectionJoint";
const FOCUS_RING: &str = "FocusRing";
const RECTANGLE: &str = "Rectangle";
const CLICK_AREA: &str = "ClickArea";
const HEADING: &str = "RowHeading";
const TEXT: &str = "Text";
const INVITES_ROW: &str = "1 invite";
const RUST_ROW: &str = "Rust Programming";
const WEB_ROW: &str = "Web, subspace, 2 rooms, 1 subspace, mentions you";
const INFRA_ROW: &str = "Infra, subspace, 2 rooms, new activity";
const A11Y_ROW: &str = "Web Accessibility, subspace, 1 room, 1 subspace";
const READERS_ROW: &str = "Screen Readers, subspace, no joined rooms";
const DESIGN_ROW: &str = "Design Team, mentions you";
const DESIGN_TEAM_READ: &str = "Design Team";
const FRONTEND_ROW: &str = "Frontend Guild";
const LINUX_ROW: &str = "linux ricing, muted, new activity";
const TRIP_ROW: &str = "weekend-trip 🏔️, unread";
const TOPICS: usize = 8;
const LAST_TOPIC: &str = "!space-topic-8:demo.local";
const LAST_TOPIC_ROW: &str = "Topic 8, subspace, no joined rooms";
const COMPASS: &str = "Browse rooms in this space";
const BROWSE_ROOMS: &str = "Browse rooms";
const NO_JOINED_ROOMS: &str = "You have not joined any rooms in Screen Readers.";
const CLOSE_THE_INDEX: &str = "Close the room index";
const DOUBLE_CLICK_TRIES: usize = 5;
const STOPS_FROM_THE_COMPASS_TO_THE_STRIP: usize = 4;
const OPEN_SPACE: &str = "OpenSpace";
const OPEN_PARENT_SPACE: &str = "OpenParentSpace";
const DISMISS_TOAST: &str = "DismissToast";

fn launch() -> Result<App, Failure> {
    let (width, height) = WINDOW;
    App::launch(Demo::new().window(width, height))
}

fn launch_with_a_long_list_in_web() -> Result<App, Failure> {
    let (width, height) = SHORT_WINDOW;
    App::launch(
        Demo::new()
            .window(width, height)
            .fixture(web_with_topics()?),
    )
}

fn web_with_topics() -> Result<Value, Failure> {
    let mut data = demo_data()?;
    let ids: Vec<Value> = (1..=TOPICS)
        .map(|topic| json!(format!("!space-topic-{topic}:demo.local")))
        .collect();
    let topics = ids.iter().zip(1..).map(|(id, topic)| {
        json!({ "id": id, "name": format!("Topic {topic}"), "members": 1, "rooms": [] })
    });
    let spaces = data
        .get_mut("spaces")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| Failure::new("the demo data lists no spaces"))?;
    spaces.extend(topics);
    spaces
        .iter_mut()
        .find(|space| space.get("id") == Some(&json!(SPACE_RUST_WEB)))
        .and_then(|web| web.get_mut("spaces"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| Failure::new("the demo data gives Web no subspaces"))?
        .extend(ids);
    Ok(data)
}

fn until_wholly_in_view(app: &App, label: &str) -> Outcome {
    let bottom = f64::from(SHORT_WINDOW.1);
    app.until_inspected(&format!("the whole row {label:?} in view"), |app| {
        let header = app.element(COLUMN_HEADER)?;
        Ok(rows(app)?
            .iter()
            .any(|row| {
                row.label.as_deref() == Some(label)
                    && row.y >= header.y + header.height - LEEWAY
                    && row.y + row.height <= bottom + LEEWAY
            })
            .then_some(()))
    })
}

fn launch_in_slow_motion() -> Result<App, Failure> {
    let (width, height) = WINDOW;
    App::launch(Demo::new().window(width, height).slow_motion())
}

fn beside_the_middle_of_the_column(element: &Element, column: &Element) -> f64 {
    element.centre().0 - column.centre().0
}

fn way_into_place(app: &App, element: &Element) -> Result<Vec<f64>, Failure> {
    let column = app.element(COLUMN_HEADER)?;
    let readings = app.readings_until("the level in its place", element, |reading| {
        beside_the_middle_of_the_column(reading, &column).abs() < LEEWAY
    })?;
    Ok(readings
        .iter()
        .map(|reading| beside_the_middle_of_the_column(reading, &column))
        .collect())
}

fn way_of_row(app: &App, label: &str) -> Result<Vec<f64>, Failure> {
    way_into_place(app, &until_row(app, label)?)
}

fn browse_button(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the button of the empty level", |app| {
        Ok(app
            .labelled(BROWSE_ROOMS)?
            .into_iter()
            .find(|element| element.is(CLICK_AREA) && element.shown()))
    })
}

fn ring_and_what_it_draws(app: &App) -> Result<(Element, Element), Failure> {
    app.until_inspected("the focus ring drawn", |app| {
        let Some(ring) = app.elements(FOCUS_RING)?.into_iter().find(Element::shown) else {
            return Ok(None);
        };
        let drawn = app.descendants(&ring, RECTANGLE)?.into_iter().next();
        Ok(drawn.map(|drawn| (ring, drawn)))
    })
}

fn comes_from_the_right(way: &[f64]) -> bool {
    way.first()
        .is_some_and(|start| (LEEWAY..=LEVEL_SLIDE).contains(start))
        && way.is_sorted_by(|earlier, later| earlier >= later)
}

fn comes_from_the_left(way: &[f64]) -> bool {
    let mirrored: Vec<f64> = way.iter().map(|beside| -beside).collect();
    comes_from_the_right(&mirrored)
}

fn texts_of_rows(app: &App) -> Result<Vec<Vec<String>>, Failure> {
    app.elements("RoomRow")?
        .iter()
        .map(|row| texts_of(app, row))
        .collect()
}

fn texts_of(app: &App, element: &Element) -> Result<Vec<String>, Failure> {
    let texts = app.descendants(element, TEXT)?;
    Ok(texts.into_iter().filter_map(|text| text.label).collect())
}

fn sidebar_handle(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the sidebar's resize handle", |app| {
        Ok(app
            .labelled(SIDEBAR_WIDTH)?
            .into_iter()
            .find(|element| element.is("ResizeHandle") && element.shown()))
    })
}

fn fold_the_sidebar(app: &App) -> Result<Element, Failure> {
    app.click_element(&sidebar_handle(app)?)?;
    app.until_inspected("the sidebar folded", |app| {
        let sidebar = app.element(SIDEBAR)?;
        Ok(((sidebar.width - FOLDED_SIDEBAR).abs() < LEEWAY).then_some(sidebar))
    })
}

fn until_commands_so_far_are_handled(app: &App) -> Outcome {
    app.op(Op::DismissToast)?;
    app.until_handled("the command after the keys", DISMISS_TOAST)
}

fn summary(space: &SpaceRowDto) -> (&str, usize, usize) {
    (space.id.as_str(), space.rooms, space.subspaces)
}

fn above(directory: &DirectoryDto) -> (Option<&str>, usize) {
    let listed = &directory.listed_space;
    (listed.parent.as_deref(), listed.depth)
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
fn a_space_lists_its_subspaces_then_the_rooms_directly_in_it() -> Outcome {
    let app = launch()?;
    let rust = list_space(&app, SPACE_RUST)?;
    assert_eq!(rust.space_id, SPACE_RUST);
    assert_eq!(rust.listed_space.name, "Rust");
    assert_eq!(above(&rust), (None, 0));
    let subspaces: Vec<_> = rust.space_rows.iter().map(summary).collect();
    assert_eq!(
        subspaces,
        [(SPACE_RUST_WEB, 2, 1), (SPACE_RUST_INFRA, 2, 0)]
    );
    assert_eq!(listed_names(&app.view()?), ["Rust Programming"]);

    let rows = until_rows(&app, &[INVITES_ROW, WEB_ROW, INFRA_ROW, RUST_ROW])?;
    let headings: Vec<Element> = app
        .elements(HEADING)?
        .into_iter()
        .filter(Element::shown)
        .collect();
    let [heading] = headings.as_slice() else {
        return Err(Failure::new(format!(
            "{} headings are shown",
            headings.len()
        )));
    };
    assert_eq!(texts_of(&app, heading)?, ["Rooms"]);
    let bounds: Vec<f64> = rows.iter().map(|row| row.y).collect();
    assert!(
        bounds.get(2) < Some(&heading.y) && Some(&heading.y) < bounds.get(3),
        "the heading at {} is not between the subspaces and the rooms at {bounds:?}",
        heading.y
    );
    app.golden_of("top-level", SIDEBAR)
}

#[test]
fn a_row_opens_each_subspace_down_to_the_fourth_level_and_the_strip_leads_back_up() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    assert!(app.elements("ParentStrip")?.is_empty());

    open_row(&app, WEB_ROW)?;
    let web = until_level(&app, SPACE_RUST_WEB)?;
    assert_eq!(web.space_id, SPACE_RUST);
    assert_eq!(above(&web), (Some("Rust"), 1));
    let subspaces: Vec<_> = web.space_rows.iter().map(summary).collect();
    assert_eq!(subspaces, [(SPACE_RUST_WEB_A11Y, 1, 1)]);
    until_rows(&app, &[A11Y_ROW, DESIGN_ROW, FRONTEND_ROW])?;
    app.golden_of("nested", SIDEBAR)?;

    open_row(&app, A11Y_ROW)?;
    let accessibility = until_level(&app, SPACE_RUST_WEB_A11Y)?;
    assert_eq!(above(&accessibility), (Some("Web"), 2));
    until_rows(&app, &[READERS_ROW, FRONTEND_ROW])?;

    open_row(&app, READERS_ROW)?;
    let readers = until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    assert_eq!(readers.space_id, SPACE_RUST);
    assert_eq!(above(&readers), (Some("Web Accessibility"), 3));
    assert!(readers.rooms.is_empty() && readers.space_rows.is_empty());

    back_to(&app, "Web Accessibility")?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    back_to(&app, "Web")?;
    until_level(&app, SPACE_RUST_WEB)?;
    back_to(&app, "Rust")?;
    let rust = until_level(&app, SPACE_RUST)?;
    assert_eq!(above(&rust), (None, 0));
    app.until_inspected("no strip over the top level", |app| {
        Ok(app.elements("ParentStrip")?.is_empty().then_some(()))
    })
}

#[test]
fn a_level_slides_in_from_the_right_when_opened_and_from_the_left_on_the_way_up() -> Outcome {
    let app = launch_in_slow_motion()?;
    list_space(&app, SPACE_RUST)?;
    until_row(&app, WEB_ROW)?;
    open_space(&app, SPACE_RUST_WEB)?;
    let opened = way_of_row(&app, A11Y_ROW)?;
    assert!(comes_from_the_right(&opened), "{opened:?}");

    open_space(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    let notice = way_into_place(&app, &browse_button(&app)?)?;
    assert!(comes_from_the_right(&notice), "{notice:?}");

    app.op(Op::OpenParentSpace)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    let above = way_of_row(&app, READERS_ROW)?;
    assert!(comes_from_the_left(&above), "{above:?}");

    app.op(Op::SelectSpace {
        space_id: Some(SPACE_RUST.to_owned()),
    })?;
    until_level(&app, SPACE_RUST)?;
    let top = way_of_row(&app, WEB_ROW)?;
    assert!(comes_from_the_left(&top), "{top:?}");
    Ok(())
}

#[test]
fn a_level_beside_the_one_listed_or_in_another_space_does_not_slide() -> Outcome {
    let app = launch_in_slow_motion()?;
    list_space(&app, SPACE_RUST)?;
    let first = way_of_row(&app, WEB_ROW)?;
    assert_eq!(first.len(), 1, "{first:?}");

    open_space(&app, SPACE_RUST_WEB)?;
    way_of_row(&app, A11Y_ROW)?;
    open_space(&app, SPACE_RUST_INFRA)?;
    let beside = way_of_row(&app, LINUX_ROW)?;
    assert_eq!(beside.len(), 1, "{beside:?}");

    list_space(&app, SPACE_SOCIAL)?;
    let elsewhere = way_of_row(&app, TRIP_ROW)?;
    assert_eq!(elsewhere.len(), 1, "{elsewhere:?}");
    Ok(())
}

#[test]
fn with_reduced_motion_a_level_is_in_its_place_at_once() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(MOTION, "reduced")
            .window(width, height)
            .slow_motion(),
    )?;
    app.until_logged(
        "the desktop's preference followed",
        "the UI follows the desktop's motion preference",
    )?;
    list_space(&app, SPACE_RUST)?;
    until_row(&app, WEB_ROW)?;
    open_space(&app, SPACE_RUST_WEB)?;
    let opened = way_of_row(&app, A11Y_ROW)?;
    assert_eq!(opened.len(), 1, "{opened:?}");
    app.op(Op::OpenParentSpace)?;
    until_level(&app, SPACE_RUST)?;
    let above = way_of_row(&app, WEB_ROW)?;
    assert_eq!(above.len(), 1, "{above:?}");
    Ok(())
}

#[test]
fn the_open_rooms_tab_stays_joined_to_the_timeline_while_its_level_slides_in() -> Outcome {
    let app = launch_in_slow_motion()?;
    app.select_room(RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    way_of_row(&app, A11Y_ROW)?;
    app.op(Op::OpenParentSpace)?;
    until_level(&app, SPACE_RUST)?;

    let row = until_row(&app, RUST_ROW)?;
    let column = app.element(COLUMN_HEADER)?;
    let joint = app.element(SELECTION_JOINT)?;
    let row = app.reread(&row)?;
    assert!(
        beside_the_middle_of_the_column(&row, &column) < -LEEWAY,
        "{row:?} is in its place already"
    );
    assert!(
        ((joint.x + joint.width) - (column.x + column.width)).abs() < LEEWAY,
        "{joint:?} does not reach the end of {column:?}"
    );
    assert!(
        joint.x < row.x + row.width,
        "{joint:?} does not meet {row:?}"
    );

    way_into_place(&app, &row)?;
    app.until_inspected("the row at the timeline by itself", |app| {
        Ok(app.elements(SELECTION_JOINT)?.is_empty().then_some(()))
    })
}

#[test]
fn the_ring_goes_straight_down_from_a_row_that_slid_in() -> Outcome {
    let app = launch_in_slow_motion()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.key(DOWN)?;
    until_row_ringed(&app, WEB_ROW)?;
    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    let slid = way_of_row(&app, A11Y_ROW)?;
    assert!(comes_from_the_right(&slid), "{slid:?}");

    app.key(DOWN)?;
    until_row_ringed(&app, DESIGN_ROW)?;
    let (ring, drawn) = ring_and_what_it_draws(&app)?;
    assert!(
        (drawn.x - ring.x).abs() < LEEWAY,
        "the ring travels {} px beside its row",
        drawn.x - ring.x
    );
    Ok(())
}

#[test]
fn a_double_click_on_a_subspace_opens_one_level() -> Outcome {
    let app = launch()?;
    for opened in 1..=DOUBLE_CLICK_TRIES {
        list_space(&app, SPACE_RUST)?;
        open_row(&app, WEB_ROW)?;
        until_level(&app, SPACE_RUST_WEB)?;
        app.click_element(&until_row(&app, A11Y_ROW)?)?;
        if !guards_presses(&app)? {
            continue;
        }
        until_commands_so_far_are_handled(&app)?;
        assert_eq!(app.handled_times(OPEN_SPACE), opened);

        open_row(&app, A11Y_ROW)?;
        until_level(&app, SPACE_RUST_WEB_A11Y)?;
        return Ok(());
    }
    Err(Failure::new(format!(
        "none of {DOUBLE_CLICK_TRIES} second presses came soon enough after the first"
    )))
}

#[test]
fn a_room_opened_by_its_link_shows_the_level_that_holds_it() -> Outcome {
    let app = launch()?;
    let follow_link_to = |room_id: &str| {
        app.op(Op::OpenRoomLink(OpenRoomLink {
            room_id: Some(room_id.to_owned()),
            ..OpenRoomLink::default()
        }))?;
        app.until_timeline(&format!("{room_id} open"), |timeline| {
            (timeline.selected_room_id == room_id).then_some(())
        })
    };

    list_space(&app, SPACE_RUST)?;
    follow_link_to(DESIGN)?;
    until_level(&app, SPACE_RUST_WEB)?;

    open_space(&app, SPACE_RUST_WEB_A11Y)?;
    follow_link_to(FRONTEND)?;
    assert_eq!(app.view()?.directory.listed_space.id, SPACE_RUST_WEB_A11Y);

    follow_link_to(RUST)?;
    until_level(&app, SPACE_RUST)?;

    follow_link_to(MATRIX_HQ)?;
    app.until("all rooms listed around a room outside Rust", |view| {
        (view.directory.scope == "all").then_some(())
    })
}

#[test]
fn the_next_unread_room_key_opens_the_level_of_an_unread_room_the_list_does_not_show() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    app.select_room(RUST)?;
    let elsewhere = app.until("Rust read, and Design Team unread in Web", |view| {
        let others = &view.directory.other_levels;
        (others.unread_room_id.as_deref() == Some(DESIGN)
            && view.directory.rooms.iter().all(|room| !room.alert))
        .then(|| others.clone())
    })?;
    assert_eq!(elsewhere.unread_room_name.as_deref(), Some("Design Team"));
    assert!(!elsewhere.behind_alert && !elsewhere.behind_mention && !elsewhere.behind_hint);

    app.chord(&[ALT, SHIFT], DOWN)?;
    app.until_timeline("Design Team open", |timeline| {
        (timeline.selected_room_id == DESIGN).then_some(())
    })?;
    until_level(&app, SPACE_RUST_WEB)?;
    Ok(())
}

#[test]
fn leaving_the_subspace_you_are_in_shows_the_space_above_it() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    open_space(&app, SPACE_RUST_WEB_A11Y)?;
    app.op(Op::OpenLeaveSpace {
        space_id: SPACE_RUST_WEB_A11Y.to_owned(),
    })?;
    app.until("the leave offered", |view| {
        view.leave_space.standing.is_some().then_some(())
    })?;
    app.op(Op::LeaveSpace {
        space_id: SPACE_RUST_WEB_A11Y.to_owned(),
        with_rooms: false,
    })?;
    let web = until_level(&app, SPACE_RUST_WEB)?;
    assert_eq!(web.space_id, SPACE_RUST);
    assert_eq!(above(&web), (Some("Rust"), 1));
    assert!(!subspace_ids(&web).contains(&SPACE_RUST_WEB_A11Y));
    Ok(())
}

fn from_the_list_onto_the_strip(app: &App, label: &str) -> Outcome {
    app.chord(&[SHIFT], TAB)?;
    ringed(app, COMPASS)?;
    for _ in 0..STOPS_FROM_THE_COMPASS_TO_THE_STRIP {
        app.chord(&[SHIFT], TAB)?;
    }
    ringed(app, label)
}

#[test]
fn enter_opens_a_subspace_on_its_first_row_and_the_strip_gives_back_the_row_it_left() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.key(DOWN)?;
    until_row_ringed(&app, WEB_ROW)?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    ringed(&app, BROWSE_ROOMS)?;

    from_the_list_onto_the_strip(&app, "Back to Web Accessibility")?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)?;

    from_the_list_onto_the_strip(&app, "Back to Web")?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)
}

#[test]
fn right_opens_a_subspace_and_left_or_backspace_goes_back_up_through_every_level() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.key(RIGHT)?;
    app.key(LEFT)?;
    app.key(BACKSPACE)?;
    app.key(DOWN)?;
    until_row_ringed(&app, WEB_ROW)?;

    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)?;
    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    ringed(&app, BROWSE_ROOMS)?;

    app.key(LEFT)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)?;
    app.key(BACKSPACE)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    from_the_list_onto_the_strip(&app, "Back to Rust")?;
    app.key(LEFT)?;
    until_level(&app, SPACE_RUST)?;
    until_row_ringed(&app, WEB_ROW)?;
    announced(&app, "Rust")?;

    until_commands_so_far_are_handled(&app)?;
    assert_eq!(app.handled_times(OPEN_SPACE), 3);
    assert_eq!(app.handled_times(OPEN_PARENT_SPACE), 3);
    Ok(())
}

#[test]
fn backspace_clears_the_letters_typed_to_find_a_row_before_it_goes_up() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.key(DOWN)?;
    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    app.key("f")?;
    app.key(BACKSPACE)?;
    until_row_ringed(&app, FRONTEND_ROW)?;
    until_commands_so_far_are_handled(&app)?;
    assert_eq!(app.handled_times(OPEN_PARENT_SPACE), 0);

    app.key(BACKSPACE)?;
    until_level(&app, SPACE_RUST)?;
    until_row_ringed(&app, WEB_ROW)
}

#[test]
fn a_level_without_joined_rooms_says_so_and_offers_to_browse_them() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    open_space(&app, SPACE_RUST_WEB)?;
    announced(&app, "Web")?;
    open_space(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    announced(&app, NO_JOINED_ROOMS)?;
    ringed(&app, BROWSE_ROOMS)?;
    app.golden_of("no-joined-rooms", SIDEBAR)?;

    app.key(ENTER)?;
    app.until("the rooms of Screen Readers", |view| {
        let index = &view.space_index;
        (index.space_name == "Screen Readers" && index.status == "complete").then_some(())
    })?;
    ringed(&app, CLOSE_THE_INDEX)?;
    app.key(ENTER)?;
    app.until("the index closed", |view| {
        (view.space_index.status == "closed").then_some(())
    })?;

    app.click(BROWSE_ROOMS)?;
    app.until("the index open again", |view| {
        (view.space_index.status == "complete").then_some(())
    })
}

#[test]
fn going_back_up_shows_the_row_it_left_however_far_down_the_list_that_is() -> Outcome {
    let app = launch_with_a_long_list_in_web()?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, A11Y_ROW)?;
    app.key(END)?;
    until_row_ringed(&app, FRONTEND_ROW)?;
    app.key(UP)?;
    until_row_ringed(&app, DESIGN_ROW)?;
    app.key(UP)?;
    until_row_ringed(&app, LAST_TOPIC_ROW)?;

    app.key(ENTER)?;
    until_level(&app, LAST_TOPIC)?;
    ringed(&app, BROWSE_ROOMS)?;
    from_the_list_onto_the_strip(&app, "Back to Web")?;
    app.key(ENTER)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, LAST_TOPIC_ROW)?;
    until_wholly_in_view(&app, LAST_TOPIC_ROW)?;

    app.select_room(FRONTEND)?;
    app.focus_composer()?;
    open_space(&app, LAST_TOPIC)?;
    app.op(Op::OpenParentSpace)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_wholly_in_view(&app, LAST_TOPIC_ROW)
}

#[test]
fn the_unread_room_key_keeps_the_keyboard_on_a_row_far_down_the_level_it_opens() -> Outcome {
    let app = launch_with_a_long_list_in_web()?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, INVITES_ROW)?;
    app.select_room(RUST)?;
    app.until("Rust read, and Design Team unread in Web", |view| {
        (view.directory.other_levels.unread_room_id.as_deref() == Some(DESIGN)
            && view.directory.rooms.iter().all(|room| !room.alert))
        .then_some(())
    })?;
    app.chord(&[ALT, SHIFT], DOWN)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_row_ringed(&app, DESIGN_TEAM_READ)?;
    until_wholly_in_view(&app, DESIGN_TEAM_READ)
}

#[test]
fn the_folded_sidebar_keeps_the_subspaces_and_the_way_back() -> Outcome {
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    let open = app.element(SIDEBAR)?;
    let folded = fold_the_sidebar(&app)?;
    assert!(folded.width < open.width);

    open_row(&app, WEB_ROW)?;
    until_level(&app, SPACE_RUST_WEB)?;
    until_rows(&app, &[A11Y_ROW, DESIGN_ROW, FRONTEND_ROW])?;
    app.golden_of("nested", SIDEBAR)?;

    back_to(&app, "Rust")?;
    until_level(&app, SPACE_RUST)?;
    until_rows(&app, &[INVITES_ROW, WEB_ROW, INFRA_ROW, RUST_ROW])?;
    Ok(())
}

#[test]
fn the_folded_sidebar_gives_the_keyboard_to_its_compass_on_a_level_without_joined_rooms() -> Outcome
{
    let app = launch()?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)?;
    fold_the_sidebar(&app)?;

    app.key(RIGHT)?;
    until_level(&app, SPACE_RUST_WEB_A11Y_READERS)?;
    ringed(&app, COMPASS)?;
    assert!(app.labelled(NO_JOINED_ROOMS)?.is_empty());
    announced(&app, "Screen Readers")?;

    app.key(LEFT)?;
    until_level(&app, SPACE_RUST_WEB_A11Y)?;
    until_row_ringed(&app, READERS_ROW)
}
