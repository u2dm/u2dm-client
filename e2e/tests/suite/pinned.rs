use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, PINNED, TIMELINE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::timeline::TimelineDump;

const OLDEST_PIN: &str = "demo-rust-3-copy5";
const MIDDLE_PIN: &str = "demo-rust-13-copy5";
const NEWEST_PIN: &str = "demo-rust-chart-copy5";
const SHORT_LIVE_WINDOW: usize = 8;

fn shown_pin(app: &App, what: &str, index: i32, event_id: &str) -> Result<TimelineDump, Failure> {
    app.until_timeline(what, |timeline| {
        (timeline.pinned.index == index && timeline.pinned.event_id == event_id)
            .then(|| timeline.clone())
    })
}

fn focused_on(app: &App, what: &str, event_id: &str) -> Result<TimelineDump, Failure> {
    app.until_timeline(what, |timeline| {
        (timeline.focus_event_id == event_id && timeline.rows.len() > SHORT_LIVE_WINDOW)
            .then(|| timeline.clone())
    })
}

#[test]
fn late_pins_keep_the_newest_preview_and_step_through_focused_windows_to_the_oldest() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(TIMELINE, "deep,jump-far")
            .with(PINNED, "slow"),
    )?;
    app.select_room(RUST)?;
    let pins = app.until_timeline("three pins arriving late", |timeline| {
        (timeline.pinned.count == 3).then(|| timeline.pinned.clone())
    })?;
    assert_eq!(pins.index, 2);
    assert_eq!(pins.event_id, NEWEST_PIN);

    app.op(Op::OpenPinned {
        event_id: NEWEST_PIN.to_owned(),
    })?;
    let opened = app.until_timeline("the newest pin in the live window", |timeline| {
        (timeline.focus_event_id == NEWEST_PIN).then(|| timeline.clone())
    })?;
    assert_eq!(opened.pinned.index, 2);
    assert_eq!(opened.rows.len(), SHORT_LIVE_WINDOW);

    app.op(Op::PreviousPinned {
        event_id: NEWEST_PIN.to_owned(),
    })?;
    shown_pin(&app, "the middle pin shown", 1, MIDDLE_PIN)?;
    let middle = focused_on(&app, "a window around the middle pin", MIDDLE_PIN)?;
    app.until_scroll("the detached window", |scroll| {
        scroll.is("detached").then_some(())
    })?;

    app.op(Op::NextPinned {
        event_id: MIDDLE_PIN.to_owned(),
    })?;
    app.until_timeline("the newest pin back in the live room", |timeline| {
        (timeline.pinned.index == 2
            && timeline.generation > middle.generation
            && timeline.focus_event_id.is_empty()
            && timeline.rows.len() == SHORT_LIVE_WINDOW)
            .then_some(())
    })?;

    app.op(Op::PreviousPinned {
        event_id: NEWEST_PIN.to_owned(),
    })?;
    shown_pin(&app, "the middle pin again", 1, MIDDLE_PIN)?;
    let again = focused_on(&app, "a window around the middle pin again", MIDDLE_PIN)?;

    app.op(Op::PreviousPinned {
        event_id: MIDDLE_PIN.to_owned(),
    })?;
    let oldest = shown_pin(&app, "the oldest pin, 1 / 3", 0, OLDEST_PIN)?;
    let last = app.until_timeline("the oldest pin focused", |timeline| {
        (timeline.focus_event_id == OLDEST_PIN).then(|| timeline.clone())
    })?;
    assert_eq!(oldest.pinned.count, 3);
    assert_eq!(last.generation, again.generation);
    Ok(())
}
