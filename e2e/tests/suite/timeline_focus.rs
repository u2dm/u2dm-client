use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, TIMELINE};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{anchor_row, recorded, row};
use u2dm_probe::command::{ProbeCommand as Op, TimelineTarget};

const SHORT_LIVE_WINDOW: usize = 8;
const OLDER_MESSAGE: &str = "demo-rust-12-copy5";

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
