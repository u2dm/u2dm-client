use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, MESSAGE_MENU, PINNED};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, RUST, SARAH_DM};
use u2dm_e2e::lookup::{row, since, timeline_effects};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::view::ViewDto;

const COMMAND: &str = "command";
const OWN_QUOTED: &str = "demo-rust-5";
const QUOTING_OWN: &str = "demo-rust-25";
const KAIS_PINNED: &str = "demo-rust-3";
const QUOTING_KAI: &str = "demo-rust-6";
const MIDDLE_PIN: &str = "demo-rust-13";
const NEWEST_PIN: &str = "demo-rust-chart";
const UNPINNED: &str = "demo-rust-24";
const FIRST_LINKED: &str = "demo-rust-3";
const SECOND_LINK: &str = "https://matrix.to/#/!rust:demo.local/demo-rust-13?via=demo.local";
const SARAHS_DM_MESSAGE: &str = "demo-sarah-1";
const SOURCE_TITLE: &str = "Message source";

fn bar(view: &ViewDto) -> Vec<&str> {
    view.pinned
        .messages
        .iter()
        .map(|message| message.event_id.as_str())
        .collect()
}

fn pins_loaded(app: &App) -> Result<(), Failure> {
    app.until("the room's three pins on the bar", |view| {
        (bar(view) == [KAIS_PINNED, MIDDLE_PIN, NEWEST_PIN]).then_some(())
    })
}

fn quote_of<'a>(timeline: &'a TimelineDump, event_id: &str) -> Option<&'a str> {
    row(timeline, event_id)
        .filter(|quoting| quoting.has_reply)
        .map(|quoting| quoting.reply_body.as_str())
}

fn text<'a>(json: &'a Value, pointer: &str) -> Option<&'a str> {
    json.pointer(pointer).and_then(Value::as_str)
}

fn parsed(json: Option<&str>, what: &str) -> Result<Value, Failure> {
    serde_json::from_str(json.unwrap_or_default())
        .map_err(|e| Failure::new(format!("{what} is not JSON: {e}")))
}

#[test]
fn of_two_quick_message_links_only_the_later_is_copied() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "slow"))?;
    app.select_room(RUST)?;
    app.op(Op::CopyMessageLink {
        event_id: FIRST_LINKED.to_owned(),
    })?;
    app.op(Op::CopyMessageLink {
        event_id: MIDDLE_PIN.to_owned(),
    })?;
    let link = app.until("a message link copied", |view| {
        (!view.message_link.url.is_empty()).then(|| view.message_link.clone())
    })?;
    assert_eq!(link.url, SECOND_LINK);
    assert_eq!(link.serial, 2);
    app.until_logged(
        "the first link dropped",
        "dropping a message link a later copy replaced",
    )?;
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn view_source_shows_an_encrypted_message_decrypted_with_its_decryption_details() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "slow"))?;
    app.select_room(SARAH_DM)?;
    app.op(Op::OpenEventSource {
        event_id: SARAHS_DM_MESSAGE.to_owned(),
    })?;
    let source = app.until("the message's source", |view| {
        (view.source.status == "ready").then(|| view.source.clone())
    })?;
    assert_eq!(source.event_id.as_deref(), Some(SARAHS_DM_MESSAGE));
    assert_eq!(source.encryption.as_deref(), Some("decrypted"));
    assert_eq!(source.edit_json, None);
    let event = parsed(source.json.as_deref(), "the source")?;
    assert_eq!(text(&event, "/type"), Some("m.room.message"));
    assert_eq!(text(&event, "/event_id"), Some(SARAHS_DM_MESSAGE));
    assert_eq!(text(&event, "/room_id"), Some(SARAH_DM));
    assert_eq!(text(&event, "/sender"), Some(ALEX));
    assert_eq!(
        text(&event, "/content/body"),
        Some("how is the new place treating you")
    );
    let decryption = parsed(source.encryption_json.as_deref(), "the decryption details")?;
    assert_eq!(text(&decryption, "/sender"), Some(ALEX));
    assert_eq!(text(&decryption, "/sender_device"), Some("DEMODEVICE"));
    assert_eq!(text(&decryption, "/verification_state"), Some("Verified"));
    assert!(
        decryption
            .pointer("/algorithm_info/MegolmV1AesSha2")
            .is_some_and(Value::is_object)
    );
    app.until_labelled(SOURCE_TITLE)?;

    app.op(Op::CloseEventSource)?;
    app.until("the source dialog closed", |view| {
        (view.source.status == "closed").then_some(())
    })?;
    assert!(!app.labelled(SOURCE_TITLE)?.iter().any(Element::shown));
    Ok(())
}

#[test]
fn a_pin_and_an_unpin_mark_the_row_at_once_and_reach_the_bar_once_written() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "slow").with(PINNED, "slow"))?;
    app.select_room(RUST)?;
    pins_loaded(&app)?;

    app.op(Op::PinMessage {
        event_id: UNPINNED.to_owned(),
    })?;
    app.until("the pin marked while it is written", |view| {
        (view.pinned.pinned_ids.iter().any(|id| id == UNPINNED) && !bar(view).contains(&UNPINNED))
            .then_some(())
    })?;
    app.until_timeline("the row marked pinned", |timeline| {
        row(timeline, UNPINNED)
            .filter(|message| message.pinned)
            .map(drop)
    })?;
    let pinned = app.until("the new pin on the bar", |view| {
        (bar(view) == [KAIS_PINNED, MIDDLE_PIN, NEWEST_PIN, UNPINNED]).then(|| view.pinned.clone())
    })?;
    assert_eq!(pinned.shown, 3);

    app.op(Op::UnpinMessage {
        event_id: KAIS_PINNED.to_owned(),
    })?;
    app.until("the unpin marked while it is written", |view| {
        (!view.pinned.pinned_ids.iter().any(|id| id == KAIS_PINNED)
            && bar(view).contains(&KAIS_PINNED))
        .then_some(())
    })?;
    let unpinned = app.until("the unpinned message off the bar", |view| {
        (bar(view) == [MIDDLE_PIN, NEWEST_PIN, UNPINNED]).then(|| view.pinned.clone())
    })?;
    assert_eq!(unpinned.shown, 2);
    let timeline = app.timeline()?;
    assert!(row(&timeline, KAIS_PINNED).is_some_and(|message| !message.pinned));
    assert!(row(&timeline, UNPINNED).is_some_and(|message| message.pinned));
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn a_refused_pin_leaves_the_row_unpinned_and_says_so() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "pin-fails"))?;
    app.select_room(RUST)?;
    pins_loaded(&app)?;
    app.op(Op::PinMessage {
        event_id: UNPINNED.to_owned(),
    })?;
    let refused = app.until("the pin refused", |view| {
        (view.toast.kind == "message-pin-failed").then(|| view.clone())
    })?;
    app.until("the refused pin dropped", |view| {
        (!view.pinned.pinned_ids.iter().any(|id| id == UNPINNED)).then_some(())
    })?;
    assert_eq!(bar(&refused), [KAIS_PINNED, MIDDLE_PIN, NEWEST_PIN]);
    app.until_timeline("the row unpinned", |timeline| {
        row(timeline, UNPINNED)
            .filter(|message| !message.pinned)
            .map(drop)
    })?;
    Ok(())
}

#[test]
fn a_double_deletion_sends_one_and_a_deleted_pin_leaves_the_bar() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "slow").with(PINNED, "slow"))?;
    app.select_room(RUST)?;
    pins_loaded(&app)?;
    let opened = app.timeline()?;
    assert!(quote_of(&opened, QUOTING_OWN).is_some_and(|quote| !quote.is_empty()));
    assert!(quote_of(&opened, QUOTING_KAI).is_some_and(|quote| !quote.is_empty()));

    app.op(Op::DeleteMessage {
        event_id: OWN_QUOTED.to_owned(),
    })?;
    app.op(Op::DeleteMessage {
        event_id: OWN_QUOTED.to_owned(),
    })?;
    app.until_logged(
        "the repeat ignored",
        "ignoring a deletion already on its way",
    )?;
    app.until_timeline("your message gone and its quote deleted", |timeline| {
        (row(timeline, OWN_QUOTED).is_none() && quote_of(timeline, QUOTING_OWN) == Some(""))
            .then_some(())
    })?;
    assert_eq!(timeline_effects(&app.journal()?, "Remove"), 1);
    assert!(!app.logged("demo: the message is already deleted"));

    app.op(Op::DeleteMessage {
        event_id: KAIS_PINNED.to_owned(),
    })?;
    app.until_timeline("Kai's message gone and its quote deleted", |timeline| {
        (row(timeline, KAIS_PINNED).is_none() && quote_of(timeline, QUOTING_KAI) == Some(""))
            .then_some(())
    })?;
    app.until("the deleted pin off the bar", |view| {
        (bar(view) == [MIDDLE_PIN, NEWEST_PIN]).then_some(())
    })?;
    assert_eq!(timeline_effects(&app.journal()?, "Remove"), 2);
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn a_refused_deletion_brings_your_message_back_and_a_member_keeps_another_persons() -> Outcome {
    let app = App::launch(Demo::new().with(MESSAGE_MENU, "delete-fails,member"))?;
    app.select_room(RUST)?;
    let permissions = app.timeline()?.message_permissions;
    assert!(permissions.delete_own);
    assert!(!permissions.delete_others);
    assert!(!permissions.pin);

    let own_deletion = format!("DeleteMessage({OWN_QUOTED})");
    app.op(Op::DeleteMessage {
        event_id: OWN_QUOTED.to_owned(),
    })?;
    app.until("the deletion refused", |view| {
        (view.toast.kind == "message-delete-failed").then_some(())
    })?;
    let records = app.until_journal("your message put back", |records| {
        let after = since(records, COMMAND, &own_deletion);
        (timeline_effects(after, "Insert") > 0).then(|| after.to_vec())
    })?;
    assert_eq!(timeline_effects(&records, "Remove"), 1);
    assert!(row(&app.timeline()?, OWN_QUOTED).is_some());

    app.op(Op::DismissToast)?;
    app.until("the toast dismissed", |view| {
        (view.toast.kind == "none").then_some(())
    })?;
    let others_deletion = format!("DeleteMessage({KAIS_PINNED})");
    app.op(Op::DeleteMessage {
        event_id: KAIS_PINNED.to_owned(),
    })?;
    app.until("Kai's message kept", |view| {
        (view.toast.kind == "message-delete-failed").then_some(())
    })?;
    app.until_logged("the deletion refused", "the deletion was refused")?;
    let journal = app.journal()?;
    assert_eq!(
        timeline_effects(since(&journal, COMMAND, &others_deletion), "Remove"),
        0
    );
    assert!(row(&app.timeline()?, KAIS_PINNED).is_some());
    Ok(())
}
