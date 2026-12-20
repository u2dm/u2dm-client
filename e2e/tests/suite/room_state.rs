use u2dm_e2e::app::App;
use u2dm_e2e::demo::Demo;
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{RUST, SQUARE};
use u2dm_e2e::lookup::plain;
use u2dm_probe::command::ProbeCommand as Op;

const GLOBE: &str = "Anyone can read this room";
const INFO_LINE: &str = "Anyone can read this room, even without joining it.";
const LAST_CHANGE: &str = "demo-square-svc-39";
const CHANGES: [(&str, &str); 41] = [
    ("room-created", ""),
    ("join-invite", ""),
    ("history-joined", ""),
    ("guests-forbidden", ""),
    ("made-moderator", "Kai"),
    ("room-banner", ""),
    ("room-banner-removed", ""),
    ("join-knock", ""),
    ("knocked", ""),
    ("knock-retracted", ""),
    ("knocked", ""),
    ("knock-denied", "Leo"),
    ("invited", "n…@example.org"),
    ("invitation-revoked", "n…@example.org"),
    ("join-restricted", ""),
    ("join-knock-restricted", ""),
    ("join-rule", ""),
    ("history-invited", ""),
    ("history-shared", ""),
    ("history", ""),
    ("guests-allowed", ""),
    ("guest-access", ""),
    ("server-acl", ""),
    ("main-address", "#square:demo.local"),
    ("main-address-removed", ""),
    ("main-address", "#town-square:demo.local"),
    ("alt-addresses", ""),
    ("message-pinned", ""),
    ("pins-changed", ""),
    ("message-unpinned", ""),
    ("power-level", "Kai"),
    ("no-longer-moderator", "Kai"),
    ("made-admin", "Marcus"),
    ("no-longer-admin", "Marcus"),
    ("made-moderator", "Kai"),
    ("power-levels", ""),
    ("room-name", "Square"),
    ("room-name-removed", ""),
    ("room-name", "Town Square"),
    ("join-public", ""),
    ("history-world-readable", ""),
];

fn shows(app: &App, label: &str) -> Result<bool, Failure> {
    Ok(app.labelled(label)?.iter().any(Element::shown))
}

#[test]
fn every_room_state_change_has_its_row_and_a_world_readable_room_says_anyone_can_read_it() -> Outcome
{
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    assert!(!app.timeline()?.selected_room_readable_by_anyone);
    assert!(!shows(&app, GLOBE)?);

    app.select_room(SQUARE)?;
    let timeline = app.until_timeline("every room-state row", |timeline| {
        timeline
            .rows
            .iter()
            .any(|row| row.event_id == LAST_CHANGE)
            .then(|| timeline.clone())
    })?;
    let changes: Vec<(&str, String)> = timeline
        .rows
        .iter()
        .filter(|row| row.event_id.starts_with("demo-square-svc-"))
        .map(|row| (row.service_kind.as_str(), plain(&row.service_target)))
        .collect();
    let expected: Vec<(&str, String)> = CHANGES
        .iter()
        .map(|&(kind, target)| (kind, target.to_owned()))
        .collect();
    assert_eq!(changes, expected);
    assert!(timeline.selected_room_readable_by_anyone);
    app.until_labelled(GLOBE)?;
    app.focus_composer()?;
    app.golden_of("changes", "TimelineView")?;

    app.op(Op::OpenRoomInfo { room_id: None })?;
    let info = app.until("Town Square's details", |view| {
        (view.room_info.open && view.room_info.room_id.as_deref() == Some(SQUARE))
            .then(|| view.room_info.clone())
    })?;
    assert!(info.readable_by_anyone);
    app.until_labelled(INFO_LINE)?;
    Ok(())
}
