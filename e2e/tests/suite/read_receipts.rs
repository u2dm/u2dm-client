use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, RECEIPTS, TIMELINE};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{first_unread, row, timeline_effects};
use u2dm_probe::command::{ProbeCommand as Op, SendMessage};

const NEWEST_OWN: &str = "demo-rust-24";
const CROWD_SIZE: i32 = 40;
const SENT_TEXT: &str = "one check, then two";

#[test]
fn an_unplaceable_read_position_opens_at_the_bottom_and_withholds_the_receipt() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,unread-unresolved"))?;
    app.select_room(RUST)?;
    app.until_logged(
        "the receipt withheld",
        "withholding the read receipt until the unread boundary resolves",
    )?;
    app.until_scroll("the view following the bottom", |scroll| {
        (scroll.is("at-bottom") && scroll.is("following")).then_some(())
    })?;
    let timeline = app.timeline()?;
    assert_eq!(timeline.anchor_index, -1);
    assert!(first_unread(&timeline).is_empty());
    assert_eq!(app.view()?.pagination.new_messages, 0);
    assert!(!app.logged("demo: a read receipt goes out"));
    Ok(())
}

#[test]
fn read_marks_arrive_as_sets_a_crowd_reads_your_newest_and_a_sent_text_turns_read_live() -> Outcome
{
    let app = App::launch(Demo::new().with(RECEIPTS, "late,crowd,seen"))?;
    app.select_room(RUST)?;
    let opened = app.until_timeline("the opening rows", |timeline| {
        row(timeline, NEWEST_OWN).cloned()
    })?;
    assert_eq!(opened.reader_count, 0);

    let crowded = app.until_timeline("the crowd's marks on your newest message", |timeline| {
        row(timeline, NEWEST_OWN)
            .filter(|row| row.reader_count >= CROWD_SIZE)
            .cloned()
    })?;
    assert!(crowded.hidden_readers > 0);
    assert_eq!(crowded.delivery, "read");
    assert!(timeline_effects(&app.journal()?, "Set") > 1);

    app.op(Op::SendMessage(SendMessage {
        body: SENT_TEXT.to_owned(),
        ..SendMessage::default()
    }))?;
    let sent = app.until_timeline("your text sent, with one check", |timeline| {
        timeline
            .rows
            .iter()
            .find(|row| {
                row.is_own
                    && row.body == SENT_TEXT
                    && row.send_state == "sent"
                    && row.delivery == "sent"
            })
            .cloned()
    })?;
    assert_eq!(sent.reader_count, 0);
    let read = app.until_timeline("your text read", |timeline| {
        timeline
            .rows
            .iter()
            .find(|row| row.event_id == sent.event_id && row.delivery == "read")
            .cloned()
    })?;
    assert_eq!(read.reader_count, 1);
    Ok(())
}
