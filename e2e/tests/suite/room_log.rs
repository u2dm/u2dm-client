use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_INFO};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;
use u2dm_probe::command::ProbeCommand as Op;

const OPENED: &str = "opening timeline";
const MARKED: &str = "demo: marking a room as read";

fn names(newest: &[String], line: &str) -> bool {
    newest.iter().any(|newest| newest.contains(line))
}

#[test]
fn the_room_log_shows_what_named_the_room_since_launch_and_a_mark_as_read_lands_live() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(RUST)?;
    app.op(Op::OpenRoomLog { room_id: None })?;
    let opened = app.until("the room's log", |view| view.room_log.clone())?;
    assert_eq!(opened.room_id, RUST);
    assert_eq!(opened.name, "Rust Programming");
    assert_eq!(opened.dropped, 0);
    assert!(names(&opened.newest, OPENED), "{:?}", opened.newest);
    assert!(!names(&opened.newest, MARKED));
    let shown = app.until_timeline("every line the log holds on screen", |timeline| {
        let held = app.view().ok()?.room_log?.lines;
        (timeline.room_log.visible && timeline.room_log.rows == held)
            .then(|| timeline.room_log.clone())
    })?;
    assert_eq!(shown.room_id, RUST);
    assert!(shown.rows >= opened.lines);

    app.op(Op::MarkRoomRead {
        room_id: Some(RUST.to_owned()),
    })?;
    let marked = app.until("the mark-as-read in the log", |view| {
        view.room_log
            .as_ref()
            .filter(|log| names(&log.newest, MARKED))
            .cloned()
    })?;
    assert!(marked.lines > opened.lines);
    assert!(marked.lines_landed > opened.lines_landed);
    app.until_timeline("the new line on screen", |timeline| {
        names(&timeline.room_log.newest, MARKED).then_some(())
    })?;
    Ok(())
}
