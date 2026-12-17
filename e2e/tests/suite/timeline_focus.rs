use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, TIMELINE};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{anchor_row, listed, recorded, row, since};
use u2dm_probe::command::{OpenRoomLink, ProbeCommand as Op, TimelineTarget};

const SHORT_LIVE_WINDOW: usize = 8;
const OLDER_MESSAGE: &str = "demo-rust-12-copy5";
const NEAR_THE_END: &str = "demo-rust-19";
const MISSING_MESSAGE: &str = "demo-rust-404";
const ROWS_BELOW_IT: [&str; 7] = [
    "demo-rust-27",
    "demo-rust-20",
    "demo-rust-chart",
    "demo-rust-21",
    "demo-rust-23",
    "demo-rust-24",
    "demo-rust-25",
];

#[test]
fn a_jump_past_the_short_live_window_opens_a_detached_window_and_returns_to_live() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,jump-far"))?;
    app.select_room(RUST)?;
    let live = app.until_timeline("the short live window", |timeline| {
        (timeline.rows.len() == SHORT_LIVE_WINDOW).then(|| timeline.clone())
    })?;
    assert!(row(&live, OLDER_MESSAGE).is_none());

    app.op(Op::JumpToEvent {
        event_id: OLDER_MESSAGE.to_owned(),
    })?;
    let focused = app.until_timeline("a window around the older message", |timeline| {
        (timeline.focus_event_id == OLDER_MESSAGE && timeline.anchor_index >= 0)
            .then(|| timeline.clone())
    })?;
    assert!(focused.generation > live.generation);
    assert_eq!(
        row(&focused, OLDER_MESSAGE).map(|row| row.row),
        anchor_row(&focused)
    );
    assert!(recorded(&app.journal()?, "timeline-status", "LoadingFocus"));
    app.until_scroll("the detached window", |scroll| {
        (scroll.is("detached") && !scroll.is("anchor-held")).then_some(())
    })?;

    app.op(Op::JumpToLatest(TimelineTarget {
        room_id: Some(RUST.to_owned()),
        generation: Some(focused.generation),
    }))?;
    let back = app.until_timeline("the live window again", |timeline| {
        (timeline.generation > focused.generation && timeline.rows.len() == SHORT_LIVE_WINDOW)
            .then(|| timeline.clone())
    })?;
    assert!(back.focus_event_id.is_empty());
    app.until_scroll("the view following the newest message", |scroll| {
        (scroll.is("following") && !scroll.is("detached")).then_some(())
    })?;
    Ok(())
}

#[test]
fn rows_removed_below_a_focused_window_pull_it_onto_its_end_without_asking_for_newer_messages()
-> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.until("the room list", |view| listed(view, RUST).then_some(()))?;
    app.op(Op::OpenRoomLink(OpenRoomLink {
        room_id: Some(RUST.to_owned()),
        event_id: Some(NEAR_THE_END.to_owned()),
        ..OpenRoomLink::default()
    }))?;
    let focused = app.until_timeline("a window around a message near the end", |timeline| {
        (timeline.focus_event_id == NEAR_THE_END && timeline.anchor_index >= 0)
            .then(|| timeline.clone())
    })?;
    app.until_scroll("the message placed with rows below it", |scroll| {
        (scroll.is("detached") && !scroll.is("anchor-held") && !scroll.is("at-bottom"))
            .then_some(())
    })?;
    let asked_before = app.handled_times("PaginateForwards");

    for event_id in ROWS_BELOW_IT {
        app.op(Op::DeleteMessage {
            event_id: event_id.to_owned(),
        })?;
    }
    let removed = app.until_timeline("the rows below the message removed", |timeline| {
        (timeline.generation != focused.generation
            || timeline.rows.len() + ROWS_BELOW_IT.len() == focused.rows.len())
        .then(|| timeline.clone())
    })?;
    assert_eq!(removed.generation, focused.generation);
    app.until_scroll("the view pulled onto the window's end", |scroll| {
        scroll.is("at-bottom").then_some(())
    })?;
    app.op(Op::DismissToast)?;
    app.until_handled("a command sent after that layout", "DismissToast")?;

    assert_eq!(app.handled_times("PaginateForwards"), asked_before);
    let later = app.timeline()?;
    assert_eq!(later.generation, focused.generation);
    assert_eq!(later.focus_event_id, NEAR_THE_END);
    Ok(())
}

#[test]
fn a_link_to_a_message_the_room_lacks_says_so_and_opens_the_room_live() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.until("the room list", |view| listed(view, RUST).then_some(()))?;
    app.op(Op::OpenRoomLink(OpenRoomLink {
        room_id: Some(RUST.to_owned()),
        event_id: Some(MISSING_MESSAGE.to_owned()),
        ..OpenRoomLink::default()
    }))?;
    app.until("the message reported missing", |view| {
        (view.toast.kind == "message-not-found").then_some(())
    })?;
    let live = app.until_timeline("the room open live", |timeline| {
        (timeline.selected_room_id == RUST && !timeline.rows.is_empty()).then(|| timeline.clone())
    })?;
    assert!(live.focus_event_id.is_empty());
    let journal = app.journal()?;
    assert!(recorded(
        since(&journal, "timeline-status", "LoadingFocus"),
        "timeline-status",
        "Loading"
    ));
    app.until_scroll("the live window", |scroll| {
        (!scroll.is("detached")).then_some(())
    })?;
    Ok(())
}
