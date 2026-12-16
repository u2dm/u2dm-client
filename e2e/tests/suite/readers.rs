use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, RECEIPTS, ROOM_INFO};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::row;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::people::ReadersDto;

const OLDER_MESSAGE: &str = "demo-rust-15";
const NEWEST_OWN: &str = "demo-rust-24";
const READERS_PAGE: usize = 50;

fn marked_readers(app: &App, event_id: &str) -> Result<usize, Failure> {
    let count = app.until_timeline("every read mark on the message", |timeline| {
        row(timeline, event_id)
            .filter(|row| row.reader_count > 0 && row.hidden_readers > 0)
            .map(|row| row.reader_count)
    })?;
    usize::try_from(count).map_err(|_| Failure::new(format!("a negative eye count: {count}")))
}

fn listed_readers(app: &App, event_id: &str) -> Result<ReadersDto, Failure> {
    app.until("the readers locating", |view| {
        (view.readers.status == "locating").then_some(())
    })?;
    app.until("the readers listed", |view| {
        (view.readers.status == "ready" && view.readers.event_id.as_deref() == Some(event_id))
            .then(|| view.readers.clone())
    })
}

#[test]
fn an_older_messages_readers_load_slowly_then_your_newest_messages_page_in_fifties() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(RECEIPTS, "late,throng")
            .with(ROOM_INFO, "slow"),
    )?;
    app.select_room(RUST)?;
    let older_count = marked_readers(&app, OLDER_MESSAGE)?;

    app.op(Op::OpenReaders {
        event_id: OLDER_MESSAGE.to_owned(),
    })?;
    let older = listed_readers(&app, OLDER_MESSAGE)?;
    assert_eq!(older.total, older_count);
    assert_eq!(older.rows.len(), READERS_PAGE);
    assert!(older.has_more);
    assert_eq!(older.kind.as_deref(), Some("text"));

    app.op(Op::CloseReaders)?;
    app.until("the readers closed", |view| {
        (view.readers.status == "closed").then_some(())
    })?;

    let newest_count = marked_readers(&app, NEWEST_OWN)?;
    app.op(Op::OpenReaders {
        event_id: NEWEST_OWN.to_owned(),
    })?;
    let newest = listed_readers(&app, NEWEST_OWN)?;
    assert_eq!(newest.total, newest_count);
    assert_eq!(newest.rows.len(), READERS_PAGE);

    app.op(Op::PageReaders)?;
    let paged = app.until("the second page of readers", |view| {
        (view.readers.rows.len() > READERS_PAGE).then(|| view.readers.clone())
    })?;
    assert_eq!(paged.rows.len(), 2 * READERS_PAGE);
    assert_eq!(paged.has_more, newest_count > 2 * READERS_PAGE);
    Ok(())
}
