use std::time::Duration;

use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{
    LIVE, active, call_in, call_where, join, notice_kind, people, tile_says, tile_state, tiles,
};
use u2dm_e2e::demo::{CALLS, Demo, ENCRYPTION};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    ALEX, DESIGN, JORDAN, KAI, MARCUS, MATRIX_HQ, NADIA, RUST, SARAH, SARAH_DM,
};
use u2dm_e2e::lookup::{plain, room};
use u2dm_probe::command::{AnswerCall, JoinCall, OpenCallSheet, ProbeCommand as Op, StartCall};
use u2dm_probe::timeline::call::CallDump;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::calls::sheet::{CallOfferDto, CallSheetDto};
use u2dm_probe::view::calls::{CallHereDto, RingDto};

const NADIA_DEVICE: &str = "@nadia:matrix.org (DEMOCALLDEVICE)";
const JORDAN_DEVICE: &str = "@jordan:matrix.org (DEMOCALLDEVICE)";
const OTHER_DEVICE: &str = "DEMOOTHERDEVICE";
const RING_STOPPED: &str = "the call stopped ringing";
const RINGTONE_PLAYS: &str = "the ringtone plays";
const CANNOT_JOIN: &str = "this call cannot be joined";
const KAI_EXPIRES_WITHIN: Duration = Duration::from_secs(45);

fn calls(flags: &str) -> Result<App, Failure> {
    App::launch(Demo::new().with(CALLS, flags).window(900, 760))
}

fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

fn gallery_tile(name: &str) -> String {
    format!("Focus on {}", isolated(name))
}

fn in_call(view: &ViewDto, room_id: &str) -> Vec<(String, String)> {
    room(view, room_id)
        .and_then(|room| room.call.as_ref())
        .map(|call| {
            call.participants
                .iter()
                .map(|member| (member.user_id.clone(), member.device_id.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn users_in_call(view: &ViewDto, room_id: &str) -> Vec<String> {
    in_call(view, room_id)
        .into_iter()
        .map(|(user_id, _)| user_id)
        .collect()
}

fn intent<'a>(view: &'a ViewDto, room_id: &str) -> Option<&'a str> {
    room(view, room_id)
        .and_then(|room| room.call.as_ref())
        .and_then(|call| call.intent.as_deref())
}

fn here(
    app: &App,
    room_id: &str,
    mut holds: impl FnMut(&CallHereDto) -> bool,
) -> Result<CallHereDto, Failure> {
    app.until(&format!("the call in {room_id} summed up"), |view| {
        view.call
            .here
            .clone()
            .filter(|here| here.room_id == room_id && holds(here))
    })
}

fn offered(app: &App, room_id: &str, offer: &str) -> Result<CallOfferDto, Failure> {
    app.until(&format!("{offer} offered in {room_id}"), |view| {
        view.call
            .offer
            .clone()
            .filter(|offered| offered.room_id == room_id && offered.offer == offer)
    })
}

fn ringing(app: &App, room_id: &str) -> Result<RingDto, Failure> {
    app.until(&format!("a ring from {room_id}"), |view| {
        view.call
            .ring
            .clone()
            .filter(|ring| ring.room_id == room_id)
    })
}

fn ring_ends(app: &App, reason: &str) -> Outcome {
    app.until("the ring gone", |view| {
        view.call.ring.is_none().then_some(())
    })?;
    app.until_logged_where(
        &format!("the ring ended: {reason}"),
        RING_STOPPED,
        |fields| fields.get("reason").and_then(Value::as_str) == Some(reason),
    )?;
    Ok(())
}

fn tone(app: &App, tone: &str) -> Outcome {
    app.until_logged_where(&format!("the {tone} tone"), RINGTONE_PLAYS, |fields| {
        fields.get("tone").and_then(Value::as_str) == Some(tone)
    })?;
    Ok(())
}

fn sheet(
    app: &App,
    room_id: &str,
    what: &str,
    mut holds: impl FnMut(&CallSheetDto) -> bool,
) -> Result<CallSheetDto, Failure> {
    app.until(what, |view| {
        view.call
            .sheet
            .clone()
            .filter(|sheet| sheet.room_id == room_id && holds(sheet))
    })
}

fn open_sheet(app: &App, room_id: &str) -> Result<CallSheetDto, Failure> {
    app.op(Op::OpenCallSheet(OpenCallSheet::default()))?;
    sheet(
        app,
        room_id,
        &format!("the call sheet for {room_id}"),
        |_| true,
    )
}

fn call_dump(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&CallDump) -> bool,
) -> Result<CallDump, Failure> {
    app.until_timeline(what, |timeline| {
        holds(&timeline.call).then(|| timeline.call.clone())
    })
}

fn refused_with(sheet: &CallSheetDto) -> (&str, Option<&str>) {
    (sheet.offer.as_str(), sheet.refusal.as_deref())
}

#[test]
fn running_calls_mark_their_rooms_and_the_header_offers_to_join_who_is_in_one() -> Outcome {
    let app = calls("active")?;
    app.until("both calls listed", |view| {
        (users_in_call(view, DESIGN) == [NADIA, JORDAN]
            && users_in_call(view, RUST) == [MARCUS, KAI])
        .then_some(())
    })?;
    let view = app.view()?;
    assert_eq!(intent(&view, DESIGN), Some("video"));
    assert_eq!(intent(&view, RUST), Some("voice"));
    app.until_labelled("video call in progress")?;
    app.until_labelled("voice call in progress")?;
    app.select_room(DESIGN)?;
    let summary = here(&app, DESIGN, |here| here.faces.len() == 2)?;
    assert_eq!(
        (summary.people, summary.video, summary.joined_by_you),
        (2, true, false)
    );
    let faces: Vec<String> = summary.faces.iter().map(|face| plain(&face.name)).collect();
    assert_eq!(faces, ["Nadia", "Jordan"]);
    assert_eq!(offered(&app, DESIGN, "join")?.refusal, None);
    let pill = call_dump(&app, "the header's call pill", |call| call.pill)?;
    assert_eq!((pill.pill_people, pill.pill_video), (2, true));
    app.until_labelled(&format!(
        "Join the call with {} and {}",
        isolated("Nadia"),
        isolated("Jordan")
    ))?;
    Ok(())
}

#[test]
fn a_ring_shows_its_card_with_the_ringtone_and_rings_the_desktop_once_the_window_is_unfocused()
-> Outcome {
    let app = calls("ring")?;
    let ring = ringing(&app, SARAH_DM)?;
    assert_eq!(
        (plain(&ring.caller).as_str(), ring.caller_id.as_str()),
        ("Sarah Chen", SARAH)
    );
    assert!(ring.direct && !ring.video && !ring.quiet && ring.sounds && ring.answerable);
    assert!(!ring.desktop);
    assert_eq!(ring.refusal, None);
    tone(&app, "Incoming")?;
    let card = call_dump(&app, "the ringing card", |call| call.card)?;
    assert_eq!(
        (card.card_room_id.as_str(), card.sounds.ringtone.as_deref()),
        (SARAH_DM, Some("Incoming"))
    );
    app.until_labelled("Incoming voice call")?;
    app.op(Op::WindowFocus { focused: false })?;
    app.until("the ring on the desktop", |view| {
        view.call
            .ring
            .as_ref()
            .filter(|ring| ring.desktop)
            .map(|_| ())
    })?;
    let desktop = app.until_logged("the desktop's ring", "demo: a call rings")?;
    assert_eq!(desktop.get("room_id"), Some(&Value::from(SARAH_DM)));
    Ok(())
}

#[test]
fn the_ring_stops_when_the_caller_hangs_up() -> Outcome {
    let app = calls("ring,ring-ends")?;
    ringing(&app, SARAH_DM)?;
    ring_ends(&app, "the caller left the call")?;
    app.until_logged("the ringtone's end", "the ringtone stopped")?;
    app.until("Sarah's chat without a call", |view| {
        room(view, SARAH_DM)
            .filter(|room| room.call.is_none())
            .map(|_| ())
    })?;
    let call = call_dump(&app, "the card gone", |call| !call.card)?;
    assert_eq!(call.sounds.ringtone, None);
    Ok(())
}

#[test]
fn a_ring_answered_on_another_device_stops_here_and_counts_you_in_the_call() -> Outcome {
    let app = calls("ring,answered-elsewhere")?;
    ringing(&app, SARAH_DM)?;
    ring_ends(&app, "you answered it on another device")?;
    app.select_room(SARAH_DM)?;
    let summary = here(&app, SARAH_DM, |here| here.joined_by_you)?;
    assert_eq!(summary.people, 2);
    let view = app.view()?;
    assert!(in_call(&view, SARAH_DM).contains(&(ALEX.to_owned(), OTHER_DEVICE.to_owned())));
    assert_eq!(view.call.active, None);
    Ok(())
}

#[test]
fn a_ring_whose_caller_never_joins_the_call_rings_nothing() -> Outcome {
    let app = calls("ring,ring-unconfirmed")?;
    app.until_logged("the call notification", "a call rings")?;
    ring_ends(&app, "the caller never joined the call")?;
    assert!(!app.logged("the caller is in the call, so it rings"));
    assert!(!app.logged(RINGTONE_PLAYS));
    let call = app.timeline()?.call;
    assert!(!call.card);
    assert_eq!(call.sounds.ringtone, None);
    Ok(())
}

#[test]
fn a_membership_that_expires_drops_its_member_from_the_call() -> Outcome {
    let app = calls("active,expiring")?;
    app.select_room(RUST)?;
    here(&app, RUST, |here| here.people == 2)?;
    app.until_within("Kai's membership expired", KAI_EXPIRES_WITHIN, |view| {
        (users_in_call(view, RUST) == [MARCUS]).then_some(())
    })?;
    here(&app, RUST, |here| here.people == 1)?;
    call_dump(&app, "the pill counting one", |call| {
        call.pill && call.pill_people == 1
    })?;
    Ok(())
}

#[test]
fn joining_a_call_puts_each_member_live_on_a_tile_and_they_take_turns_speaking() -> Outcome {
    let app = calls("active,speaking")?;
    join(&app, DESIGN)?;
    app.until_logged("your membership sent", "demo: you joined the call")?;
    let call = call_where(&app, "both tiles live", |call| {
        tiles(call) == [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, LIVE)]
    })?;
    assert_eq!(people(&call), [(ALEX, LIVE), (NADIA, LIVE), (JORDAN, LIVE)]);
    assert!(call.compact_self.as_ref().is_some_and(|tile| tile.own));
    assert_eq!(offered(&app, DESIGN, "in-call")?.refusal, None);
    for speaker in [NADIA_DEVICE, JORDAN_DEVICE] {
        call_where(&app, &format!("{speaker} speaking"), |call| {
            call.tiles
                .iter()
                .filter(|tile| tile.speaking)
                .map(|tile| tile.member.as_str())
                .eq([speaker])
        })?;
    }
    call_dump(&app, "the band and the dock", |call| call.band && call.dock)?;
    app.until_labelled("3 in the call")?;
    app.until_labelled("Leave the call")?;
    Ok(())
}

#[test]
fn a_call_you_start_in_a_chat_rings_out_with_the_ringback_until_it_is_answered() -> Outcome {
    let app = calls("answers")?;
    app.select_room(SARAH_DM)?;
    app.op(Op::StartCall(StartCall::default()))?;
    call_in(&app, SARAH_DM, "calling")?;
    tone(&app, "Ringback")?;
    app.until_logged("Sarah's answer", "demo: the call is answered")?;
    call_where(&app, "Sarah live in the call", |call| {
        call.room_id == SARAH_DM
            && call.phase == LIVE
            && people(call) == [(ALEX, LIVE), (SARAH, LIVE)]
    })?;
    app.until_logged("the pickup", "someone picked up the call")?;
    app.until_logged("the ringback's end", "the ringtone stopped")?;
    call_dump(&app, "the dock without a ringback", |call| {
        call.dock && call.sounds.ringtone.is_none()
    })?;
    Ok(())
}

#[test]
fn a_call_the_other_person_declines_ends_with_a_toast_naming_them() -> Outcome {
    let app = calls("declines")?;
    app.select_room(SARAH_DM)?;
    app.op(Op::StartCall(StartCall::default()))?;
    call_in(&app, SARAH_DM, "calling")?;
    app.until_logged(
        "Sarah's decline",
        "demo: the call is declined by the callee",
    )?;
    let toast = app.until("the call gone with a toast", |view| {
        (active(view).is_none() && view.toast.kind == "call-declined-there")
            .then(|| view.toast.clone())
    })?;
    assert_eq!(
        toast.detail.as_deref().map(plain).as_deref(),
        Some("Sarah Chen")
    );
    app.until_labelled("Sarah Chen declined the call")?;
    Ok(())
}

#[test]
fn tiles_wait_for_keys_that_arrive_late_and_go_live_once_they_come() -> Outcome {
    let app = calls("active,keys-late")?;
    app.select_room(DESIGN)?;
    app.op(Op::JoinCall(JoinCall::default()))?;
    call_where(&app, "both tiles waiting for keys", |call| {
        tiles(call)
            == [
                (NADIA_DEVICE, "waiting-for-keys"),
                (JORDAN_DEVICE, "waiting-for-keys"),
            ]
    })?;
    call_where(&app, "both tiles live with their keys", |call| {
        tiles(call) == [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, LIVE)]
    })?;
    Ok(())
}

#[test]
fn a_member_whose_device_is_not_cross_signed_cannot_be_decrypted_and_the_call_says_why() -> Outcome
{
    let app = calls("active,undecryptable")?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "Nadia live and Jordan undecryptable", |call| {
        tiles(call) == [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, "unverified-device")]
    })?;
    let notice = call.notice.as_ref().map(|notice| {
        (
            notice.kind.as_str(),
            plain(notice.who.as_deref().unwrap_or("")),
            notice.others,
        )
    });
    assert_eq!(notice, Some(("unverified-device", "Jordan".to_owned(), 0)));
    assert_eq!(
        people(&call),
        [(ALEX, LIVE), (NADIA, LIVE), (JORDAN, "unverified-device")]
    );
    app.until_labelled(&format!(
        "Cannot decrypt {}: their device is not verified by its owner",
        isolated("Jordan")
    ))?;
    Ok(())
}

#[test]
fn without_a_call_server_join_is_refused_and_its_sheet_says_why() -> Outcome {
    let app = calls("active,no-sfu")?;
    app.select_room(DESIGN)?;
    assert_eq!(
        offered(&app, DESIGN, "refused")?.refusal.as_deref(),
        Some("no-server")
    );
    let sheet = open_sheet(&app, DESIGN)?;
    assert_eq!(refused_with(&sheet), ("refused", Some("no-server")));
    app.until_labelled("Join the video call in Design Team")?;
    app.until_labelled("Your homeserver has no call server")?;
    let join = app.until_labelled("Join call")?;
    assert!(join.iter().all(|element| element.opacity < 1.0));
    Ok(())
}

#[test]
fn a_room_that_does_not_let_you_join_calls_refuses_join_and_its_sheet_says_so() -> Outcome {
    let app = calls("active,no-permission")?;
    app.select_room(RUST)?;
    assert_eq!(
        offered(&app, RUST, "refused")?.refusal.as_deref(),
        Some("not-allowed")
    );
    assert!(!room(&app.view()?, RUST).is_some_and(|room| room.may_join_calls));
    let sheet = open_sheet(&app, RUST)?;
    assert_eq!(refused_with(&sheet), ("refused", Some("not-allowed")));
    app.until_labelled("Join the voice call in Rust Programming")?;
    app.until_labelled("You may not join calls in this room")?;
    Ok(())
}

#[test]
fn an_unverified_session_opens_the_sheet_from_the_dimmed_join_which_asks_to_verify_first() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(CALLS, "active")
            .with(ENCRYPTION, "unverified")
            .window(900, 760),
    )?;
    app.select_room(DESIGN)?;
    assert_eq!(
        offered(&app, DESIGN, "refused")?.refusal.as_deref(),
        Some("session-unverified")
    );
    app.click(&format!(
        "Join the call with {} and {}",
        isolated("Nadia"),
        isolated("Jordan")
    ))?;
    let sheet = sheet(&app, DESIGN, "the sheet the dimmed Join opened", |_| true)?;
    assert_eq!(
        refused_with(&sheet),
        ("refused", Some("session-unverified"))
    );
    app.until_labelled("Verify this session to join encrypted calls")?;
    app.until_labelled("Verify session")?;
    app.golden_of("refused", "DialogCard")?;
    Ok(())
}

#[test]
fn a_member_on_another_homeservers_media_server_is_reached_through_a_second_connection() -> Outcome
{
    let app = calls("active,remote-sfu")?;
    join(&app, DESIGN)?;
    app.until_logged_where(
        "the remote server's grant",
        "asking for a call media grant",
        |fields| {
            fields.get("sfu").and_then(Value::as_str) == Some("https://sfu.remote.demo/livekit/jwt")
                && fields.get("role").and_then(Value::as_str) == Some("Subscribe")
        },
    )?;
    app.op(Op::WatchConnections { on: true })?;
    let call = call_where(&app, "both connections up and every tile live", |call| {
        tiles(call) == [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, LIVE)]
            && call.connection.as_ref().is_some_and(|servers| {
                servers.len() == 2 && servers.iter().all(|server| server.state == "connected")
            })
    })?;
    let servers: Vec<(&str, bool)> = call
        .connection
        .iter()
        .flatten()
        .map(|server| (server.host.as_str(), server.publishing))
        .collect();
    assert_eq!(
        servers,
        [("sfu.demo.local", true), ("sfu.remote.demo", false)]
    );
    Ok(())
}

#[test]
fn joining_a_second_call_is_refused_until_its_sheet_agrees_to_leave_the_first() -> Outcome {
    let app = calls("active")?;
    join(&app, RUST)?;
    app.select_room(DESIGN)?;
    app.op(Op::JoinCall(JoinCall::default()))?;
    let refusal = app.until_logged("the second join refused", CANNOT_JOIN)?;
    let reason = refusal.get("reason").and_then(Value::as_str).unwrap_or("");
    assert!(reason.contains(RUST), "{reason}");
    assert!(
        app.view()?
            .call
            .active
            .is_some_and(|call| call.room_id == RUST)
    );
    let sheet = open_sheet(&app, DESIGN)?;
    assert_eq!(
        (sheet.leaving.as_deref(), sheet.leaving_name.as_deref()),
        (Some(RUST), Some("Rust Programming"))
    );
    app.until_labelled("Leave Rust Programming and join Design Team?")?;
    app.click("Leave and join")?;
    call_in(&app, DESIGN, LIVE)?;
    app.until_logged("the first call left", "demo: you left the call")?;
    Ok(())
}

#[test]
fn a_sheet_open_as_its_call_ends_turns_to_start_and_a_late_join_says_the_call_ended() -> Outcome {
    let app = calls("ring,ring-ends")?;
    ringing(&app, SARAH_DM)?;
    app.select_room(SARAH_DM)?;
    app.op(Op::OpenCallSheet(OpenCallSheet::default()))?;
    sheet(
        &app,
        SARAH_DM,
        "the sheet offering to join Sarah",
        |sheet| sheet.offer == "join" && sheet.people == 1,
    )?;
    let started = sheet(&app, SARAH_DM, "the sheet turned to start", |sheet| {
        sheet.offer == "start"
    })?;
    assert_eq!(started.people, 0);
    app.until_labelled("Start a voice call with Sarah Chen")?;
    app.op(Op::JoinCall(JoinCall::default()))?;
    sheet(&app, SARAH_DM, "the sheet saying the call ended", |sheet| {
        sheet.ended
    })?;
    app.until_logged("the late join", "the call ended before you joined it")?;
    app.until_labelled("The call ended before you joined it")?;
    Ok(())
}

#[test]
fn an_answer_that_does_not_agree_to_leave_your_call_is_refused_and_the_ring_goes_on() -> Outcome {
    let app = calls("active,ring")?;
    join(&app, DESIGN)?;
    ringing(&app, SARAH_DM)?;
    app.op(Op::AnswerCall(AnswerCall {
        room_id: SARAH_DM.to_owned(),
        ..AnswerCall::default()
    }))?;
    app.until_logged_where("the answer refused", CANNOT_JOIN, |fields| {
        fields.get("room_id").and_then(Value::as_str) == Some(SARAH_DM)
    })?;
    let view = app.view()?;
    assert!(view.call.ring.is_some());
    assert!(active(&view).is_some_and(|call| call.room_id == DESIGN));
    app.op(Op::AnswerCall(AnswerCall {
        room_id: SARAH_DM.to_owned(),
        leaving: Some(DESIGN.to_owned()),
        ..AnswerCall::default()
    }))?;
    call_in(&app, SARAH_DM, LIVE)?;
    ring_ends(&app, "you answered it")?;
    Ok(())
}

#[test]
fn a_call_started_where_nobody_else_is_waits_for_others_instead_of_counting() -> Outcome {
    let app = calls("active")?;
    app.select_room(MATRIX_HQ)?;
    app.op(Op::StartCall(StartCall::default()))?;
    call_where(&app, "you alone in the call, waiting", |call| {
        call.room_id == MATRIX_HQ && call.phase == "waiting" && people(call) == [(ALEX, LIVE)]
    })?;
    app.until_labelled("· Waiting for others")?;
    Ok(())
}

#[test]
fn a_call_whose_ring_was_not_sent_says_it_could_not_call_and_try_again_rings() -> Outcome {
    let app = calls("announce-fails,answers")?;
    app.select_room(SARAH_DM)?;
    app.op(Op::StartCall(StartCall::default()))?;
    call_where(&app, "the ring not sent and the call waiting", |call| {
        call.room_id == SARAH_DM
            && call.phase == "waiting"
            && notice_kind(call) == Some("not-called")
    })?;
    app.until_labelled("Could not call Sarah Chen")?;
    call_dump(&app, "the failed ring without a ringback", |call| {
        call.notice == "not-called" && call.sounds.ringtone.is_none()
    })?;
    app.click("Call Sarah Chen again")?;
    tone(&app, "Ringback")?;
    let call = call_in(&app, SARAH_DM, LIVE)?;
    assert_eq!(call.notice, None);
    Ok(())
}

#[test]
fn a_call_the_media_server_cuts_off_is_kept_and_try_again_joins_it_again() -> Outcome {
    let app = calls("active,cut-off")?;
    join(&app, DESIGN)?;
    let failed = app.until("the call kept as failed", |view| {
        view.call.failed.clone().filter(|_| active(view).is_none())
    })?;
    assert_eq!(
        (
            failed.room_id.as_str(),
            failed.failure.as_str(),
            failed.retry
        ),
        (DESIGN, "cut-off", true)
    );
    app.until_labelled("The call in Design Team was cut off")?;
    app.click("Try again")?;
    call_in(&app, DESIGN, LIVE)?;
    app.until_logged("the second try", "trying the failed call again")?;
    assert_eq!(app.view()?.call.failed, None);
    Ok(())
}

#[test]
fn audio_that_is_not_received_is_said_on_the_dock_tile_and_row_until_it_arrives() -> Outcome {
    let app = calls("active,cameras,unreceived-audio")?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "Jordan's audio missing", |call| {
        notice_kind(call) == Some("audio-not-received")
    })?;
    let who = call
        .notice
        .as_ref()
        .map(|notice| (plain(notice.who.as_deref().unwrap_or("")), notice.others));
    assert_eq!(who, Some(("Jordan".to_owned(), 0)));
    assert_eq!(
        tiles(&call),
        [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, "audio-not-received")]
    );
    assert_eq!(
        people(&call),
        [(ALEX, LIVE), (NADIA, LIVE), (JORDAN, "audio-not-received")]
    );
    app.until_labelled(&format!(
        "{}'s audio could not be received",
        isolated("Jordan")
    ))?;
    app.until_labelled("Show the room logs of Design Team")?;
    tile_says(
        &app,
        &gallery_tile("Jordan"),
        "Camera on · Audio not received",
    )?;
    call_where(&app, "Jordan's audio arrived", |call| {
        call.notice.is_none() && tiles(call) == [(NADIA_DEVICE, LIVE), (JORDAN_DEVICE, LIVE)]
    })?;
    Ok(())
}

#[test]
fn media_never_received_from_two_people_names_the_first_and_counts_the_other() -> Outcome {
    let app = calls("active,cameras,unreceived-media")?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "media missing from two people", |call| {
        tiles(call)
            == [
                (NADIA_DEVICE, "audio-not-received"),
                (JORDAN_DEVICE, "audio-video-not-received"),
            ]
    })?;
    let who = call.notice.as_ref().map(|notice| {
        (
            notice.kind.as_str(),
            plain(notice.who.as_deref().unwrap_or("")),
            notice.others,
        )
    });
    assert_eq!(who, Some(("audio-not-received", "Nadia".to_owned(), 1)));
    app.until_labelled(&format!(
        "Media from {} and 1 other person could not be received",
        isolated("Nadia")
    ))?;
    call_dump(&app, "Nadia's picture without Jordan's", |call| {
        let framed = |member: &str| {
            call.tiles
                .iter()
                .any(|tile| tile.member == member && tile.has_frame)
        };
        framed(NADIA_DEVICE) && !framed(JORDAN_DEVICE)
    })?;
    tile_says(
        &app,
        &gallery_tile("Nadia"),
        "Camera on · Audio not received",
    )?;
    tile_says(
        &app,
        &gallery_tile("Jordan"),
        "Audio and video not received",
    )?;
    Ok(())
}

#[test]
fn your_poor_connection_is_said_on_the_dock_and_your_row_while_it_lasts() -> Outcome {
    let app = calls("active,cameras,poor-connection")?;
    join(&app, DESIGN)?;
    let call = call_where(&app, "your connection poor", |call| {
        notice_kind(call) == Some("connection-poor")
    })?;
    assert_eq!(
        people(&call),
        [(ALEX, "poor-connection"), (NADIA, LIVE), (JORDAN, LIVE)]
    );
    app.until_labelled("Your connection is poor")?;
    call_where(&app, "your connection good again", |call| {
        call.notice.is_none() && people(call) == [(ALEX, LIVE), (NADIA, LIVE), (JORDAN, LIVE)]
    })?;
    Ok(())
}

#[test]
fn a_member_whose_connection_is_lost_says_so_on_their_tile_until_it_is_good_again() -> Outcome {
    let app = calls("active,cameras,connection-lost")?;
    join(&app, DESIGN)?;
    let poor = call_where(&app, "Jordan's connection poor", |call| {
        tile_state(call, JORDAN_DEVICE) == Some("poor-connection")
    })?;
    assert_eq!(poor.notice, None);
    tile_says(&app, &gallery_tile("Jordan"), "Camera on · Poor connection")?;
    let lost = call_where(&app, "Jordan's connection lost", |call| {
        tile_state(call, JORDAN_DEVICE) == Some("connection-lost")
    })?;
    assert_eq!(lost.notice, None);
    tile_says(&app, &gallery_tile("Jordan"), "Connection lost")?;
    call_where(&app, "Jordan's connection good again", |call| {
        tile_state(call, JORDAN_DEVICE) == Some(LIVE)
    })?;
    Ok(())
}
