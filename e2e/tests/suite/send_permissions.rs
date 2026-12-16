use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, POWERS};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{room, row};
use u2dm_probe::command::{ProbeCommand as Op, SendMessage, SendSticker};
use u2dm_probe::timeline::row::ReactionRowDump;

const NOTICE: &str = "You cannot send messages in this room";
const RESTORE: &str = "Put the unsent message back in the composer";
const DISCARD: &str = "Discard the unsent message";
const SARAHS_MESSAGE: &str = "demo-rust-25";
const PARTY: &str = "🎉";
const TEXT: &str = "sent anyway";

fn shows(app: &App, label: &str) -> Result<bool, Failure> {
    Ok(app.labelled(label)?.iter().any(Element::shown))
}

fn party_on_sarahs_message(app: &App) -> Result<Option<ReactionRowDump>, Failure> {
    Ok(row(&app.timeline()?, SARAHS_MESSAGE)
        .and_then(|message| message.reactions.iter().find(|chip| chip.key == PARTY))
        .cloned())
}

fn send_text(app: &App) -> Outcome {
    app.op(Op::SendMessage(SendMessage {
        body: TEXT.to_owned(),
        ..SendMessage::default()
    }))
    .map(drop)
}

fn comes_back_unsent(app: &App) -> Outcome {
    let unsent = app.until("the text back as not sent", |view| view.unsent.clone())?;
    assert_eq!(unsent.body, TEXT);
    assert_eq!(unsent.room_id, RUST);
    assert_eq!(unsent.edits, None);
    Ok(())
}

#[test]
fn a_read_only_room_turns_the_composer_into_its_notice_and_refuses_every_send() -> Outcome {
    let app = App::launch(Demo::new().with(POWERS, "read-only").window(900, 760))?;
    app.select_room(RUST)?;
    let permissions = app.timeline()?.message_permissions;
    assert!(!permissions.send_messages);
    assert!(!permissions.react);
    assert!(!permissions.send_stickers);
    assert!(!permissions.delete_own);
    app.until_labelled(NOTICE)?;

    app.op(Op::ToggleReaction {
        event_id: SARAHS_MESSAGE.to_owned(),
        key: PARTY.to_owned(),
    })?;
    app.until_logged(
        "the reaction refused",
        "demo: the power levels refuse this reaction toggle",
    )?;
    assert_eq!(party_on_sarahs_message(&app)?, None);

    send_text(&app)?;
    comes_back_unsent(&app)?;
    app.until_labelled(DISCARD)?;
    assert!(!shows(&app, RESTORE)?);
    app.golden_of("composer", "MessageInput")?;

    app.op(Op::SendSticker(SendSticker {
        pack: "cats".to_owned(),
        shortcode: "ship".to_owned(),
        ..SendSticker::default()
    }))?;
    app.until("the sticker refused", |view| {
        (view.toast.kind == "send-not-allowed").then_some(())
    })?;
    Ok(())
}

#[test]
fn an_announcement_room_takes_a_reaction_and_turns_a_text_back() -> Outcome {
    let app = App::launch(Demo::new().with(POWERS, "reactions-only").window(900, 760))?;
    app.select_room(RUST)?;
    let permissions = app.timeline()?.message_permissions;
    assert!(!permissions.send_messages);
    assert!(permissions.react);
    assert!(!permissions.send_stickers);
    assert!(permissions.delete_own);
    assert!(!permissions.delete_others);
    app.until_labelled(NOTICE)?;

    app.op(Op::ToggleReaction {
        event_id: SARAHS_MESSAGE.to_owned(),
        key: PARTY.to_owned(),
    })?;
    let chip = app.until_timeline("your reaction landed", |timeline| {
        row(timeline, SARAHS_MESSAGE)?
            .reactions
            .iter()
            .find(|chip| chip.key == PARTY && chip.send == "sent")
            .cloned()
    })?;
    assert!(chip.mine);
    assert_eq!(chip.count, 1);

    send_text(&app)?;
    comes_back_unsent(&app)?;
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn the_composer_turns_into_its_notice_when_the_room_list_bars_sending() -> Outcome {
    let app = App::launch(Demo::new().with(POWERS, "revoked").window(900, 760))?;
    app.select_room(RUST)?;
    let opened = app.timeline()?.message_permissions;
    assert!(opened.send_messages);
    assert!(!shows(&app, NOTICE)?);

    app.until("the room list barring sending", |view| {
        room(view, RUST)
            .filter(|listed| !listed.message_permissions.send_messages)
            .map(drop)
    })?;
    app.until_timeline("the open room barring sending", |timeline| {
        (!timeline.message_permissions.send_messages).then_some(())
    })?;
    app.until_labelled(NOTICE)?;
    Ok(())
}
