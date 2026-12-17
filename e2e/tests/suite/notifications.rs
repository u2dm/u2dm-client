use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{CALLS, Demo, NOTIFY, TIMELINE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, LINUX, MATRIX_HQ, NINA_DM, PRIYA_DM, RUST};
use u2dm_e2e::lookup::{listed, room};
use u2dm_probe::command::{ClickNotification, ProbeCommand as Op};
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::timeline::NotificationDto;

const SHOWS: &str = "demo: a desktop notification shows";
const WITHDRAWN: &str = "demo: a desktop notification is withdrawn";
const NOT_SHOWN: &str = "no notification";
const MARKING_READ: &str = "demo: marking a room as read";
const LEO_INVITE: &str = "!invite-leo:demo.local";
const MUTED_ARRIVAL: &str = "Kernel 7.3 is out";
const REPLY: &str = "Yes, see you at noon";
const REPLY_NOT_SENT: &str = "Could not send your reply. Open the room to restore it.";
const TITLE: &str = "U2DM Matrix Client";
const MARK_READ: &str = "mark_read";
const ACCEPT_INVITE: &str = "accept_invite";
const DECLINE_INVITE: &str = "decline_invite";
const JOIN_CALL: &str = "join_call";

fn unfocused(notify: &str) -> Result<App, Failure> {
    let app = App::launch(Demo::new().with(NOTIFY, notify).window(900, 760))?;
    app.op(Op::WindowFocus { focused: false })?;
    Ok(app)
}

fn notice(view: &ViewDto, room_id: &str) -> Option<NotificationDto> {
    view.notifications
        .iter()
        .find(|notice| notice.room_id == room_id)
        .cloned()
}

fn lit(view: &ViewDto, room_id: &str) -> bool {
    room(view, room_id).is_some_and(|listed| listed.has_activity || listed.alert)
}

fn about(fields: &Value, room_id: &str) -> bool {
    fields.get("room_id").and_then(Value::as_str) == Some(room_id)
}

fn text<'a>(fields: &'a Value, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

fn shown_for(app: &App, room_id: &str) -> Result<Value, Failure> {
    app.until_logged_where(&format!("a notice for {room_id}"), SHOWS, |fields| {
        about(fields, room_id)
    })
}

fn withdrawn_for(app: &App, room_id: &str) -> Outcome {
    app.until_logged_where(
        &format!("the notice for {room_id} withdrawn"),
        WITHDRAWN,
        |fields| about(fields, room_id),
    )
    .map(drop)
}

fn marked_read(app: &App, room_id: &str) -> Outcome {
    app.until_logged_where(
        &format!("{room_id} marked as read"),
        MARKING_READ,
        |fields| about(fields, room_id),
    )
    .map(drop)
}

fn press(app: &App, room_id: &str, action: &str) -> Outcome {
    app.op(Op::ClickNotification(ClickNotification {
        room_id: room_id.to_owned(),
        action: Some(action.to_owned()),
        ..ClickNotification::default()
    }))
    .map(drop)
}

fn reply(app: &App, room_id: &str, words: &str) -> Outcome {
    app.op(Op::ClickNotification(ClickNotification {
        room_id: room_id.to_owned(),
        action: Some("reply".to_owned()),
        text: Some(words.to_owned()),
        ..ClickNotification::default()
    }))
    .map(drop)
}

fn titled_by_attention(app: &App) -> Outcome {
    app.until_timeline("the title counting what needs attention", |timeline| {
        let view = app.view().ok()?;
        (timeline.title == format!("({}) {TITLE}", view.directory.attention)).then_some(())
    })
}

fn noticed(app: &App, room_id: &str) -> Result<NotificationDto, Failure> {
    shown_for(app, room_id)?;
    app.until(&format!("the notice for {room_id} in the view"), |view| {
        notice(view, room_id)
    })
}

fn call_notice(app: &App) -> Result<NotificationDto, Failure> {
    let call = noticed(app, MATRIX_HQ)?;
    assert_eq!(call.kind, "service");
    assert_eq!(call.buttons, [JOIN_CALL, MARK_READ]);
    assert!(!call.reply);
    Ok(call)
}

#[test]
fn with_the_window_unfocused_every_arrival_but_the_muted_rooms_notifies_and_a_click_opens_its_chat()
-> Outcome {
    let app = unfocused("all")?;
    for room_id in [RUST, PRIYA_DM, MATRIX_HQ, DESIGN, NINA_DM] {
        shown_for(&app, room_id)?;
    }
    app.until("the muted room lit by its arrival", |view| {
        room(view, LINUX)
            .filter(|linux| linux.last_message_body == MUTED_ARRIVAL && linux.has_activity)
            .map(drop)
    })?;

    withdrawn_for(&app, RUST)?;
    app.until("Rust read elsewhere", |view| {
        (notice(view, RUST).is_none() && !lit(view, RUST)).then_some(())
    })?;
    let invite = shown_for(&app, LEO_INVITE)?;
    assert_eq!(
        text(&invite, "body"),
        Some("Invited by \u{2068}Leo\u{2069}")
    );
    let leo = app.until("Leo's invite notice", |view| notice(view, LEO_INVITE))?;
    assert_eq!(leo.kind, "invite");
    assert_eq!(leo.buttons, [ACCEPT_INVITE, DECLINE_INVITE]);
    assert!(!leo.reply);
    assert!(
        app.logged_fields(SHOWS)
            .iter()
            .all(|fields| !about(fields, LINUX))
    );
    titled_by_attention(&app)?;

    app.op(Op::ClickNotification(ClickNotification {
        room_id: PRIYA_DM.to_owned(),
        ..ClickNotification::default()
    }))?;
    app.until_timeline("Priya's chat open", |timeline| {
        (timeline.selected_room_id == PRIYA_DM).then_some(())
    })?;
    withdrawn_for(&app, PRIYA_DM)?;
    let view = app.until("Priya's notice gone", |view| {
        notice(view, PRIYA_DM).is_none().then(|| view.clone())
    })?;
    for room_id in [MATRIX_HQ, DESIGN, NINA_DM, LEO_INVITE] {
        assert!(
            notice(&view, room_id).is_some(),
            "{room_id} lost its notice"
        );
    }
    titled_by_attention(&app)?;
    Ok(())
}

#[test]
fn with_the_window_focused_arrivals_light_their_rooms_and_the_title_but_nothing_notifies() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(NOTIFY, "group,dm,mention")
            .window(900, 760),
    )?;
    for room_id in [RUST, PRIYA_DM, MATRIX_HQ] {
        app.until_logged_where(
            &format!("no notice for {room_id} while focused"),
            NOT_SHOWN,
            |fields| {
                about(fields, room_id) && text(fields, "reason") == Some("the window has focus")
            },
        )?;
    }
    let view = app.until("Rust and Priya lit", |view| {
        (lit(view, RUST) && lit(view, PRIYA_DM)).then(|| view.clone())
    })?;
    assert!(view.notifications.is_empty());
    assert!(!app.logged(SHOWS));
    assert!(app.timeline()?.window.focused);
    titled_by_attention(&app)?;
    Ok(())
}

#[test]
fn three_messages_a_second_apart_show_one_notification_replaced_twice() -> Outcome {
    let app = unfocused("burst")?;
    app.until_logged_times("three notices for Rust", SHOWS, 3)?;
    let lines = app.logged_fields(SHOWS);
    let shown: Vec<(Option<&str>, Option<bool>, Option<&str>)> = lines
        .iter()
        .map(|fields| {
            (
                text(fields, "room_id"),
                fields.get("replaces").and_then(Value::as_bool),
                text(fields, "body"),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                Some(RUST),
                Some(false),
                Some("\u{2068}Sarah Chen\u{2069}: The build is green again")
            ),
            (
                Some(RUST),
                Some(true),
                Some("\u{2068}Sarah Chen\u{2069}: Merging the parser fix now")
            ),
            (
                Some(RUST),
                Some(true),
                Some("\u{2068}Sarah Chen\u{2069}: Done, thanks everyone")
            ),
        ]
    );
    let view = app.view()?;
    assert_eq!(view.notifications.len(), 1);
    assert!(notice(&view, RUST).is_some());
    Ok(())
}

#[test]
fn notice_buttons_mark_a_room_read_and_accept_an_invite_without_the_window() -> Outcome {
    let app = unfocused("group,dm,invite")?;
    for room_id in [RUST, PRIYA_DM, LEO_INVITE] {
        shown_for(&app, room_id)?;
    }
    let view = app.until("the Rust, Priya and invite notices", |view| {
        [RUST, PRIYA_DM, LEO_INVITE]
            .iter()
            .all(|room_id| notice(view, room_id).is_some())
            .then(|| view.clone())
    })?;
    for room_id in [RUST, PRIYA_DM] {
        assert_eq!(
            notice(&view, room_id).map(|notice| notice.buttons),
            Some(vec![MARK_READ.to_owned()])
        );
    }
    assert_eq!(
        notice(&view, LEO_INVITE).map(|notice| notice.buttons),
        Some(vec![ACCEPT_INVITE.to_owned(), DECLINE_INVITE.to_owned()])
    );

    press(&app, RUST, MARK_READ)?;
    marked_read(&app, RUST)?;
    withdrawn_for(&app, RUST)?;
    app.until("Rust read and its notice gone", |view| {
        (notice(view, RUST).is_none() && !lit(view, RUST) && notice(view, PRIYA_DM).is_some())
            .then_some(())
    })?;

    press(&app, LEO_INVITE, ACCEPT_INVITE)?;
    app.until("Leo's chat joined and its notice gone", |view| {
        (listed(view, LEO_INVITE)
            && view
                .directory
                .invites
                .iter()
                .all(|invite| invite.id != LEO_INVITE)
            && notice(view, LEO_INVITE).is_none())
        .then_some(())
    })?;
    let window = app.timeline()?.window;
    assert!(window.visible);
    assert!(!window.focused);
    Ok(())
}

#[test]
fn a_reply_typed_into_a_notice_goes_out_as_a_plain_message_and_reads_the_chat() -> Outcome {
    let app = unfocused("dm")?;
    let priya = noticed(&app, PRIYA_DM)?;
    assert!(priya.reply);
    reply(&app, PRIYA_DM, REPLY)?;
    marked_read(&app, PRIYA_DM)?;
    withdrawn_for(&app, PRIYA_DM)?;
    app.until("Priya's chat read and her notice gone", |view| {
        (notice(view, PRIYA_DM).is_none() && !lit(view, PRIYA_DM)).then_some(())
    })?;

    app.select_room(PRIYA_DM)?;
    let sent = app.until_timeline("the reply last in Priya's chat", |timeline| {
        timeline
            .rows
            .last()
            .filter(|row| row.body == REPLY && row.send_state == "sent")
            .cloned()
    })?;
    assert!(sent.is_own);
    assert_eq!(sent.message_type, "text");
    assert!(!sent.has_reply);
    Ok(())
}

#[test]
fn a_refused_reply_says_so_in_a_notice_and_waits_in_the_unsent_bar() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(NOTIFY, "dm")
            .with(TIMELINE, "send-refused")
            .window(900, 760),
    )?;
    app.op(Op::WindowFocus { focused: false })?;
    noticed(&app, PRIYA_DM)?;
    reply(&app, PRIYA_DM, REPLY)?;
    let refused = app.until("the reply refused in a notice", |view| {
        notice(view, PRIYA_DM)
            .filter(|notice| notice.kind == "reply-not-sent")
            .map(|notice| (notice, lit(view, PRIYA_DM)))
    })?;
    assert!(refused.0.buttons.is_empty());
    assert!(!refused.0.reply);
    assert!(refused.1, "the chat was read");
    app.until_logged_where("the refusal's notice", SHOWS, |fields| {
        about(fields, PRIYA_DM) && text(fields, "body") == Some(REPLY_NOT_SENT)
    })?;
    assert!(!app.logged(MARKING_READ));

    app.op(Op::WindowFocus { focused: true })?;
    app.select_room(PRIYA_DM)?;
    let unsent = app.until("the reply in the unsent bar and its notice gone", |view| {
        view.unsent
            .clone()
            .filter(|unsent| unsent.room_id == PRIYA_DM && notice(view, PRIYA_DM).is_none())
    })?;
    assert_eq!(unsent.body, REPLY);
    app.until_labelled("Not sent")?;
    app.until_labelled("Restore")?;
    Ok(())
}

#[test]
fn join_call_on_a_call_notice_brings_the_window_back_on_the_rooms_call_sheet() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(NOTIFY, "call")
            .with(CALLS, "group-call")
            .window(900, 760),
    )?;
    app.op(Op::WindowFocus { focused: false })?;
    call_notice(&app)?;
    app.op(Op::CloseWindow)?;
    app.until_timeline("the window hidden", |timeline| {
        (!timeline.window.visible).then_some(())
    })?;

    press(&app, MATRIX_HQ, JOIN_CALL)?;
    app.until_logged("the window brought back", "bringing the window back")?;
    app.until_logged(
        "the notice's call joined",
        "a notification's call is joined",
    )?;
    withdrawn_for(&app, MATRIX_HQ)?;
    app.until_timeline("Matrix HQ open in the window", |timeline| {
        (timeline.window.visible && timeline.selected_room_id == MATRIX_HQ).then_some(())
    })?;
    let sheet = app.until("Matrix HQ's call sheet", |view| {
        view.call
            .sheet
            .clone()
            .filter(|sheet| sheet.room_id == MATRIX_HQ)
    })?;
    assert_eq!(sheet.offer, "join");
    assert!(!sheet.ended);
    assert_eq!(sheet.others, ["\u{2068}Kai\u{2069}"]);
    app.until_labelled("Join call")?;
    Ok(())
}

#[test]
fn join_call_on_a_notice_whose_call_ended_offers_to_start_one() -> Outcome {
    let app = unfocused("call")?;
    call_notice(&app)?;
    press(&app, MATRIX_HQ, JOIN_CALL)?;
    app.until_timeline("Matrix HQ open", |timeline| {
        (timeline.selected_room_id == MATRIX_HQ).then_some(())
    })?;
    let sheet = app.until("Matrix HQ's call sheet", |view| {
        view.call
            .sheet
            .clone()
            .filter(|sheet| sheet.room_id == MATRIX_HQ)
    })?;
    assert_eq!(sheet.offer, "start");
    assert!(sheet.ended);
    assert!(sheet.others.is_empty());
    app.until_labelled("The call ended before you joined it")?;
    app.until_labelled("Start call")?;
    Ok(())
}
