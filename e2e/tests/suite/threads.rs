use serde_json::{Value, json};
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, THREADS, TIMELINE};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{MARCUS, OHIO, SARAH, demo_data_with};
use u2dm_e2e::key::{ENTER, ESCAPE, SHIFT, TAB};
use u2dm_e2e::lookup::{plain, recorded, row};
use u2dm_e2e::zoom::Point;
use u2dm_probe::command::{
    PickAttachment, ProbeCommand as Op, SendAttachment, SendMessage, SendPoll, SendSticker,
    TimelineTarget,
};
use u2dm_probe::timeline::TimelineDump;

const WINDOW: (u32, u32) = (900, 760);
const TALL_WINDOW: (u32, u32) = (900, 1000);
const LOW_WINDOW: (u32, u32) = (900, 560);
const PANE: &str = "TimelineView";
const ROW: &str = "TimelineRow";
const SUMMARY: &str = "ThreadSummary";
const OVER_THE_ROWS: Point = (620.0, 400.0);
const INTO_THE_BUBBLE: f64 = 90.0;

const WIFI: &str = "demo-ohio-2";
const WIFI_REPLIES: [&str; 4] = [
    "demo-ohio-wifi-1",
    "demo-ohio-wifi-2",
    "demo-ohio-wifi-3",
    "demo-ohio-wifi-4",
];
const ANSWERING_SARAH: &str = "demo-ohio-wifi-3";
const NEWEST_WIFI_REPLY: &str = "demo-ohio-wifi-4";
const NAME: &str = "demo-ohio-1";
const PRIYAS_REPLY: &str = "demo-ohio-name-1";
const WITHOUT_THREAD: &str = "demo-ohio-4";
const VIBES: &str = "it's not about geography";
const OLDER_WIFI_REPLY: &str = "demo-ohio-wifi-2-copy0";
const OLDER_WIFI: &str = "demo-ohio-2-copy0";
const NEWEST_WIFI: &str = "demo-ohio-2-copy5";

const BACK: &str = "Back to the room";
const OPEN: &str = "Open thread";
const START: &str = "Reply in thread";
const RETRY: &str = "Retry loading replies";
const RESTORE: &str = "Put the unsent message back in the composer";
const REPLY: &str = "the router is called karen";

fn thread_of(app: &App, first_message: &str) -> Result<TimelineDump, Failure> {
    app.until_timeline(
        &format!("the thread of {first_message} loaded"),
        |timeline| {
            (timeline.thread_root == first_message && timeline.status == "ready")
                .then(|| timeline.clone())
        },
    )
}

fn room_again(app: &App) -> Result<TimelineDump, Failure> {
    app.until_timeline("the room back with its messages", |timeline| {
        (timeline.thread_root.is_empty() && timeline.status == "ready" && !timeline.rows.is_empty())
            .then(|| timeline.clone())
    })
}

fn open_thread(app: &App, first_message: &str) -> Result<TimelineDump, Failure> {
    app.op(Op::OpenThread {
        root: first_message.to_owned(),
        event_id: None,
    })?;
    thread_of(app, first_message)
}

fn event_ids(timeline: &TimelineDump) -> Vec<&str> {
    timeline
        .rows
        .iter()
        .map(|row| row.event_id.as_str())
        .collect()
}

fn until_replies(app: &App, first_message: &str, replies: i32, latest: &str) -> Outcome {
    app.until_timeline(
        &format!("{replies} replies to {first_message}, the latest {latest:?}"),
        |timeline| {
            let first = row(timeline, first_message)?;
            (first.thread_replies == replies && plain(&first.thread_body) == latest).then_some(())
        },
    )
}

fn until_summary(app: &App, replies: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the summary {replies:?} on screen"), |app| {
        Ok(app
            .elements(SUMMARY)?
            .into_iter()
            .filter(Element::shown)
            .find(|summary| {
                summary
                    .description
                    .as_deref()
                    .is_some_and(|told| told.starts_with(replies))
            }))
    })
}

fn places(app: &App) -> Result<Vec<(String, i64)>, Failure> {
    let mut places: Vec<(String, i64)> = app
        .elements(ROW)?
        .into_iter()
        .filter(Element::shown)
        .map(|row| {
            #[allow(clippy::cast_possible_truncation)]
            let y = row.y.round() as i64;
            (words_of(&row.label.unwrap_or_default()), y)
        })
        .collect();
    places.sort_by_key(|(_, y)| *y);
    Ok(places)
}

fn words_of(label: &str) -> String {
    label
        .split_once(": ")
        .map_or(label, |(_, words)| words)
        .to_owned()
}

fn until_row_saying(app: &App, words: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the message saying {words:?}"), |app| {
        Ok(app.elements(ROW)?.into_iter().find(|row| {
            row.shown()
                && row
                    .label
                    .as_deref()
                    .is_some_and(|said| said.contains(words))
        }))
    })
}

fn open_menu_of(app: &App, message: &Element) -> Outcome {
    app.point_at((message.x + INTO_THE_BUBBLE, message.centre().1))?;
    app.op(Op::ContextPress).map(drop)
}

#[test]
fn a_click_on_a_messages_replies_opens_them_in_place_of_the_chat() -> Outcome {
    let (width, height) = TALL_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(OHIO)?;
    until_replies(&app, NAME, 1, "only marcus knows and he will not say")?;
    until_replies(&app, WIFI, 4, "that explains the speed")?;
    let summary = until_summary(&app, "4 replies")?;
    assert_eq!(summary.label.as_deref(), Some(OPEN));
    assert_eq!(
        summary.description.as_deref().map(plain).as_deref(),
        Some("4 replies. Sarah Chen: that explains the speed")
    );
    app.focus_composer()?;
    app.golden_of("room", PANE)?;

    app.click_element(&summary)?;
    let thread = thread_of(&app, WIFI)?;
    assert_eq!(
        event_ids(&thread),
        [&[WIFI], WIFI_REPLIES.as_slice()].concat()
    );
    let quoting: Vec<&str> = thread
        .rows
        .iter()
        .filter(|row| row.has_reply)
        .map(|row| row.event_id.as_str())
        .collect();
    assert_eq!(quoting, [ANSWERING_SARAH]);
    app.until_labelled("Thread in ohio gang, room info")?;
    app.until_inspected("the composer ready to reply", |app| {
        Ok(app.composer_focused()?.then_some(()))
    })?;
    app.golden_of("thread", PANE)?;

    app.click(BACK)?;
    assert!(row(&room_again(&app)?, WITHOUT_THREAD).is_some());
    Ok(())
}

#[test]
fn going_back_shows_the_room_where_you_left_it() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().with(TIMELINE, "deep").window(width, height))?;
    app.select_room(OHIO)?;
    app.until_scroll("the room at its first unread message", |scroll| {
        (!scroll.is("anchor-held") && !scroll.is("following")).then_some(())
    })?;
    app.wheel_at(OVER_THE_ROWS, 0.0, 433.0)?;
    let summary = until_summary(&app, "4 replies")?;
    let left = places(&app)?;

    app.click_element(&summary)?;
    app.until_timeline("the thread open", |timeline| {
        (!timeline.thread_root.is_empty() && timeline.status == "ready").then_some(())
    })?;
    app.until_labelled(BACK)?;
    app.key(ESCAPE)?;
    room_again(&app)?;
    app.until_inspected("the same rows at the same height after Escape", |app| {
        Ok((places(app)? == left).then_some(()))
    })?;

    app.click_element(&until_summary(&app, "4 replies")?)?;
    app.click(BACK)?;
    room_again(&app)?;
    app.until_inspected("the same rows at the same height after Back", |app| {
        Ok((places(app)? == left).then_some(()))
    })
}

#[test]
fn a_long_thread_opens_at_its_newest_reply_and_goes_back_to_its_first_message() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().with(THREADS, "long").window(width, height))?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 48, "that explains the speed (12)")?;
    let opened = open_thread(&app, WIFI)?;
    assert!(row(&opened, WIFI).is_none(), "the thread opened whole");
    app.until_scroll("the thread at its newest reply", |scroll| {
        scroll.is("at-bottom").then_some(())
    })?;

    for _ in 0..12 {
        app.wheel_at(OVER_THE_ROWS, 0.0, 2000.0)?;
        if row(&app.timeline()?, WIFI).is_some() {
            break;
        }
    }
    let whole = app.until_timeline("the first message of the thread", |timeline| {
        row(timeline, WIFI).map(|_| timeline.clone())
    })?;
    assert_eq!(whole.rows.len(), 49);
    assert_eq!(event_ids(&whole).first(), Some(&WIFI));
    app.until_inspected("the replies counted under the first message", |app| {
        app.wheel_at(OVER_THE_ROWS, 0.0, 2000.0)?;
        Ok(app
            .labelled("48 replies")?
            .into_iter()
            .any(|text| text.shown())
            .then_some(()))
    })
}

#[test]
fn a_thread_starts_from_the_menu_or_with_t_and_escape_returns_to_its_message() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 4, "that explains the speed")?;
    open_menu_of(&app, &until_row_saying(&app, VIBES)?)?;
    app.click(START)?;
    let started = thread_of(&app, WITHOUT_THREAD)?;
    assert_eq!(event_ids(&started), [WITHOUT_THREAD]);
    app.until_labelled("No replies yet")?;
    app.focus_composer()?;
    app.golden_of("started", PANE)?;

    app.key(ESCAPE)?;
    room_again(&app)?;
    app.focus_composer()?;
    app.chord(&[SHIFT], TAB)?;
    app.chord(&[SHIFT], TAB)?;
    app.key("t")?;
    thread_of(&app, WITHOUT_THREAD)?;
    app.until_inspected("the composer ready to reply", |app| {
        Ok(app.composer_focused()?.then_some(()))
    })?;
    app.type_text(REPLY)?;
    app.key(ENTER)?;
    app.until_labelled("1 reply")?;

    app.key(ESCAPE)?;
    room_again(&app)?;
    until_replies(&app, WITHOUT_THREAD, 1, REPLY)?;
    let message = until_row_saying(&app, VIBES)?;
    app.until_inspected("the keyboard on the message it opened from", |app| {
        let on_it =
            |ring: &Element| ring.shown() && ring.y > message.y && ring.y < message.centre().1;
        Ok(app.elements("FocusRing")?.iter().any(on_it).then_some(()))
    })?;
    app.key("t")?;
    thread_of(&app, WITHOUT_THREAD).map(drop)
}

#[test]
fn what_you_send_in_a_thread_stays_in_it() -> Outcome {
    let app = App::launch(Demo::new().with(
        ATTACHMENTS,
        "pick=assets/demo/thumbnail-demo-sarah-desk.png",
    ))?;
    app.select_room(OHIO)?;
    until_replies(&app, NAME, 1, "only marcus knows and he will not say")?;
    open_thread(&app, NAME)?;
    app.op(Op::SendMessage(SendMessage {
        body: REPLY.to_owned(),
        ..SendMessage::default()
    }))?;
    app.op(Op::SendMessage(SendMessage {
        body: "marcus?".to_owned(),
        reply_to: Some(PRIYAS_REPLY.to_owned()),
        ..SendMessage::default()
    }))?;
    app.op(Op::SendSticker(SendSticker {
        pack: "cats".to_owned(),
        shortcode: "ship".to_owned(),
        reply_to: Some(PRIYAS_REPLY.to_owned()),
        ..SendSticker::default()
    }))?;
    app.op(Op::SendPoll(SendPoll {
        question: "who tells us".to_owned(),
        answers: vec!["marcus".to_owned(), "priya".to_owned()],
        ..SendPoll::default()
    }))?;
    app.op(Op::PickAttachment(PickAttachment::default()))?;
    app.until("the picked photo", |view| {
        (!view.attachment.filename.is_empty()).then_some(())
    })?;
    app.op(Op::SendAttachment(SendAttachment {
        caption: "his desk".to_owned(),
        ..SendAttachment::default()
    }))?;

    let thread = app.until_timeline("everything sent shown in the thread", |timeline| {
        (timeline.rows.len() == 7).then(|| timeline.clone())
    })?;
    let sent: Vec<(&str, &str)> = thread
        .rows
        .iter()
        .skip(2)
        .map(|row| (row.message_type.as_str(), row.thread_root.as_str()))
        .collect();
    assert_eq!(
        sent,
        [
            ("text", NAME),
            ("text", NAME),
            ("sticker", NAME),
            ("poll", NAME),
            ("image", NAME)
        ]
    );
    app.click(BACK)?;
    let room = room_again(&app)?;
    until_replies(&app, NAME, 6, "his desk")?;
    assert!(
        room.rows
            .iter()
            .filter(|row| row.is_own && row.event_id.starts_with("demo-sent"))
            .all(|row| row.thread_root == NAME)
    );
    Ok(())
}

#[test]
fn a_reply_in_the_room_to_a_message_of_a_thread_joins_that_thread() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 4, "that explains the speed")?;
    app.op(Op::SendMessage(SendMessage {
        body: REPLY.to_owned(),
        reply_to: Some(NEWEST_WIFI_REPLY.to_owned()),
        ..SendMessage::default()
    }))?;
    until_replies(&app, WIFI, 5, REPLY)
}

#[test]
fn the_room_and_its_thread_keep_drafts_of_their_own() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(OHIO)?;
    app.focus_composer()?;
    app.type_text("for the room")?;
    open_thread(&app, WIFI)?;
    until_composer_holds(&app, "")?;
    app.type_text("for the thread")?;
    app.click(BACK)?;
    room_again(&app)?;
    until_composer_holds(&app, "for the room")?;
    open_thread(&app, WIFI)?;
    until_composer_holds(&app, "for the thread")
}

fn until_composer_holds(app: &App, text: &str) -> Outcome {
    app.until_inspected(&format!("the composer holding {text:?}"), |app| {
        let held = app.by_id("ComposerField::text-input")?.value;
        Ok((held.unwrap_or_default() == text).then_some(()))
    })
}

#[test]
fn a_message_refused_in_a_thread_waits_in_that_thread() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "send-refused"))?;
    app.select_room(OHIO)?;
    open_thread(&app, WIFI)?;
    app.op(Op::SendMessage(SendMessage {
        body: REPLY.to_owned(),
        ..SendMessage::default()
    }))?;
    let unsent = app.until("the reply not sent", |view| view.unsent.clone())?;
    assert_eq!(unsent.thread.as_deref(), Some(WIFI));
    app.until_labelled(RESTORE)?;
    app.click(BACK)?;
    room_again(&app)?;
    app.until_inspected("no unsent message in the room", |app| {
        Ok((!app.labelled(RESTORE)?.iter().any(Element::shown)).then_some(()))
    })?;
    open_thread(&app, WIFI)?;
    app.click(RESTORE)?;
    until_composer_holds(&app, REPLY)
}

#[test]
fn a_jump_to_a_reply_that_is_not_loaded_opens_its_thread_at_that_reply() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,jump-far"))?;
    app.select_room(OHIO)?;
    app.op(Op::JumpToEvent {
        event_id: OLDER_WIFI_REPLY.to_owned(),
    })?;
    let thread = app.until_timeline("the thread of that reply", |timeline| {
        (timeline.thread_root == OLDER_WIFI
            && timeline.focus_event_id == OLDER_WIFI_REPLY
            && timeline.anchor_index >= 0)
            .then(|| timeline.clone())
    })?;
    assert_eq!(thread.rows.len(), 1 + WIFI_REPLIES.len());
    assert_eq!(
        row(&thread, OLDER_WIFI_REPLY).and_then(|row| i32::try_from(row.row).ok()),
        Some(thread.anchor_index)
    );
    Ok(())
}

#[test]
fn back_from_a_thread_opened_by_a_jump_shows_the_room_where_you_jumped() -> Outcome {
    let (width, height) = LOW_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(TIMELINE, "deep,jump-far")
            .window(width, height),
    )?;
    app.select_room(OHIO)?;
    app.until_scroll("the room at its newest message", |scroll| {
        (scroll.is("following") && !scroll.is("anchor-held")).then_some(())
    })?;
    app.wheel_at(OVER_THE_ROWS, 0.0, 60.0)?;
    open_thread(&app, NEWEST_WIFI)?;
    app.click(BACK)?;
    room_again(&app)?;
    app.until_scroll("the room back at its place", |scroll| {
        (!scroll.is("following") && !scroll.is("anchor-held")).then_some(())
    })?;

    app.wheel_at(OVER_THE_ROWS, 0.0, 60.0)?;
    let left = places(&app)?;
    app.op(Op::JumpToEvent {
        event_id: OLDER_WIFI_REPLY.to_owned(),
    })?;
    thread_of(&app, OLDER_WIFI)?;
    app.click(BACK)?;
    room_again(&app)?;
    app.until_inspected("the rows that showed before the jump", |app| {
        Ok((places(app)? == left).then_some(()))
    })
}

fn read_on_to_the_end(app: &App, from: &TimelineDump) -> Result<TimelineDump, Failure> {
    let mut shown = from.clone();
    while shown.generation == from.generation {
        let rows = shown.rows.len();
        app.op(Op::PaginateForwards(TimelineTarget {
            room_id: None,
            generation: Some(from.generation),
        }))?;
        shown = app.until_timeline("newer messages, or the room opened again", |timeline| {
            (timeline.rows.len() > rows
                || (timeline.generation != from.generation && timeline.status == "ready"))
                .then(|| timeline.clone())
        })?;
    }
    Ok(shown)
}

#[test]
fn a_room_read_on_from_its_first_unread_message_goes_live_after_a_thread() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,unread-far"))?;
    app.select_room(OHIO)?;
    let window = app.until_timeline("the window around the first unread message", |timeline| {
        (timeline.generation >= 2 && timeline.status == "ready" && timeline.anchor_index >= 0)
            .then(|| timeline.clone())
    })?;
    assert!(app.scroll()?.is("detached"));
    let first_message = window
        .rows
        .iter()
        .find(|row| row.thread_replies > 0)
        .map(|row| row.event_id.clone())
        .ok_or_else(|| Failure::new("no thread in the window"))?;
    open_thread(&app, &first_message)?;
    app.click(BACK)?;
    let back = room_again(&app)?;
    app.until_scroll("the window again", |scroll| {
        scroll.is("detached").then_some(())
    })?;
    assert_eq!(app.view()?.pagination.new_messages, 0);

    let newest = read_on_to_the_end(&app, &back)?;
    app.until_scroll("the live room", |scroll| {
        (!scroll.is("detached")).then_some(())
    })?;
    assert_eq!(newest.anchor_index, -1);
    Ok(())
}

#[test]
fn a_thread_that_does_not_load_or_lacks_its_newest_replies_loads_with_retry() -> Outcome {
    let (width, height) = WINDOW;
    for (loads, status, loaded) in [("fails", "failed", 0), ("outdated", "outdated", 4)] {
        let app = App::launch(Demo::new().with(THREADS, loads).window(width, height))?;
        app.select_room(OHIO)?;
        app.op(Op::OpenThread {
            root: WIFI.to_owned(),
            event_id: None,
        })?;
        app.until_timeline(&format!("the thread {status}"), |timeline| {
            (timeline.status == status && timeline.rows.len() == loaded).then_some(())
        })?;
        app.until_labelled(RETRY)?;
        app.focus_composer()?;
        app.golden_of(status, PANE)?;
        app.click(RETRY)?;
        let whole = thread_of(&app, WIFI)?;
        assert_eq!(event_ids(&whole).last(), Some(&NEWEST_WIFI_REPLY));
    }
    Ok(())
}

#[test]
fn a_reply_that_arrives_counts_on_the_message_and_lands_in_the_open_thread() -> Outcome {
    let app = App::launch(Demo::new().with(THREADS, "arrives"))?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 5, "one more thing about this")?;
    let thread = open_thread(&app, NAME)?;
    assert_eq!(thread.rows.len(), 2);
    app.until_timeline("the reply that arrives in the open thread", |timeline| {
        (timeline.thread_root == NAME && timeline.rows.len() == 3).then_some(())
    })?;
    app.click(BACK)?;
    room_again(&app)?;
    until_replies(&app, NAME, 2, "one more thing about this")
}

#[test]
fn a_deleted_reply_is_no_longer_counted() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 4, "that explains the speed")?;
    open_thread(&app, WIFI)?;
    app.op(Op::DeleteMessage {
        event_id: NEWEST_WIFI_REPLY.to_owned(),
    })?;
    app.until_labelled("3 replies")?;
    app.click(BACK)?;
    room_again(&app)?;
    until_replies(&app, WIFI, 3, "also ohio")
}

#[test]
fn a_thread_the_homeserver_does_not_list_shows_what_came_with_its_first_message() -> Outcome {
    let app = App::launch(Demo::new().with(THREADS, "unlisted"))?;
    app.select_room(OHIO)?;
    until_replies(&app, WIFI, 4, "that explains the speed")?;
    assert!(app.view()?.threads.threads.is_empty());
    Ok(())
}

#[test]
fn a_photo_and_a_sticker_show_their_replies_in_a_box_below() -> Outcome {
    let app = App::launch(
        Demo::new()
            .window(WINDOW.0, WINDOW.1)
            .fixture(demo_data_with(OHIO, &pictures_with_threads())?),
    )?;
    app.select_room(OHIO)?;
    app.until_timeline("both pictures loaded", |timeline| {
        timeline
            .rows
            .iter()
            .filter(|row| matches!(row.message_type.as_str(), "image" | "sticker"))
            .all(|row| row.media_state == "ready" && row.thread_replies == 1)
            .then_some(())
    })?;
    until_summary(&app, "1 reply")?;
    app.focus_composer()?;
    app.golden_of("pictures", PANE)
}

fn pictures_with_threads() -> Vec<Value> {
    vec![
        json!({
            "id": "demo-sarah-desk", "sender": SARAH, "name": "Sarah Chen", "minutes_ago": 40,
            "image": { "width": 1600, "height": 900, "mimetype": "image/png", "filename": "desk.png" },
        }),
        json!({
            "id": "demo-sticker-ship", "sender": MARCUS, "name": "Marcus", "body": "ship", "minutes_ago": 30,
            "sticker": { "width": 512, "height": 512 },
        }),
        json!({
            "id": "demo-desk-reply", "sender": MARCUS, "name": "Marcus", "body": "tidy", "minutes_ago": 20,
            "thread": "demo-sarah-desk",
        }),
        json!({
            "id": "demo-ship-reply", "sender": SARAH, "name": "Sarah Chen", "body": "ship it", "minutes_ago": 10,
            "thread": "demo-sticker-ship",
        }),
    ]
}

#[test]
fn a_thread_sends_no_receipt_and_no_typing_notice() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(OHIO)?;
    app.until_logged("the room read", "demo: a read receipt goes out")?;
    let receipts = app.logged_times("demo: a read receipt goes out");
    open_thread(&app, WIFI)?;
    app.focus_composer()?;
    app.type_text("not yet")?;
    app.op(Op::DismissToast)?;
    app.until_handled("a command sent after the typing", "DismissToast")?;
    assert_eq!(app.logged_times("demo: a read receipt goes out"), receipts);
    assert!(!app.logged("demo: a typing notice reaches the homeserver"));
    assert!(!recorded(&app.journal()?, "command", "MarkRoomRead"));
    Ok(())
}
