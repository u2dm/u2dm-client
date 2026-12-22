use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ENCRYPTION, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, DESIGN, JORDAN, KAI, LEO, MARCUS, NADIA, RUST, SARAH, SARAH_DM};
use u2dm_e2e::key::{ENTER, ESCAPE, TAB};
use u2dm_e2e::lookup::{listed, plain};
use u2dm_e2e::viewer::{VIEW_AVATAR, closed, ringed, views_picture};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::people::UserInfoDto;

const CHAT_MARCUS: &str = "!chat-marcus:demo.local";
const CHAT_JORDAN: &str = "!chat-jordan:demo.local";
const LOADED: &str = "loaded";
const ASKED_IN_THE_CHAT: &str = "demo: asked the person to verify in your chat";
const COMPARE_THE_EMOJI: &str =
    "Check that the same emoji appear in the same order on both devices.";
const THEY_MATCH: &str = "They match";
const USER_VERIFIED: &str = "User verified";
const MENU: &str = "Menu";
const VIEW_YOUR_PROFILE: &str = "View your profile";
const NO_ROOM_SELECTED: &str = "no room is selected, not opening the user info";
const SARAH_NAME: &str = "Sarah Chen";
const AVATAR_SIZE: (i32, i32) = (256, 256);
const VIEWER_BUTTONS_AT_THE_FIT: [&str; 4] = ["Zoom in", "Full screen", "More options", "Close"];

type Session<'a> = (&'a str, Option<&'a str>, &'a str);

fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

fn sheet_of<'a>(view: &'a ViewDto, user_id: &str) -> Option<&'a UserInfoDto> {
    let sheet = &view.user_info;
    (sheet.open
        && sheet.status.as_deref() == Some(LOADED)
        && sheet.user_id.as_deref() == Some(user_id))
    .then_some(sheet)
}

fn open_sheet(app: &App, user_id: &str) -> Result<UserInfoDto, Failure> {
    app.op(Op::OpenUserInfo {
        user_id: user_id.to_owned(),
    })?;
    app.until(&format!("{user_id}'s sheet"), |view| {
        sheet_of(view, user_id).cloned()
    })
}

fn open_followed_sheet(app: &App, user_id: &str) -> Result<UserInfoDto, Failure> {
    app.op(Op::OpenUserInfo {
        user_id: user_id.to_owned(),
    })?;
    app.until(&format!("{user_id}'s sheet with their sessions"), |view| {
        sheet_of(view, user_id)
            .filter(|sheet| sheet.sessions.is_some())
            .cloned()
    })
}

fn sessions(sheet: &UserInfoDto) -> Vec<Session<'_>> {
    sheet
        .sessions
        .iter()
        .flatten()
        .map(|session| {
            (
                session.device_id.as_str(),
                session.name.as_deref(),
                session.trust.as_str(),
            )
        })
        .collect()
}

fn verified_with_sessions(app: &App, user_id: &str) -> Result<UserInfoDto, Failure> {
    app.until(&format!("{user_id} verified"), |view| {
        sheet_of(view, user_id)
            .filter(|sheet| {
                sheet.identity == "verified"
                    && sessions(sheet)
                        .iter()
                        .any(|(_, _, trust)| *trust == "verified")
            })
            .cloned()
    })
}

fn sheet_error(app: &App, what: &str) -> Result<ViewDto, Failure> {
    app.until(what, |view| {
        let sheet = &view.user_info;
        (sheet.error.kind != "none"
            && sheet.direct != "starting"
            && sheet.verify != "requesting"
            && sheet.moderating == "none")
            .then(|| view.clone())
    })
}

fn moderated(app: &App, membership: &str) -> Result<UserInfoDto, Failure> {
    app.until(&format!("Kai {membership}"), |view| {
        sheet_of(view, KAI)
            .filter(|sheet| {
                sheet.moderating == "none" && sheet.membership.as_deref() == Some(membership)
            })
            .cloned()
    })
}

fn verification_request(timeline: &TimelineDump) -> Option<(String, String)> {
    timeline
        .rows
        .iter()
        .find(|row| row.service_kind == "verification-requested")
        .map(|row| (plain(&row.sender), plain(&row.service_target)))
}

fn rows_from(timeline: &TimelineDump, user_id: &str) -> Vec<String> {
    timeline
        .rows
        .iter()
        .filter(|row| row.sender_id == user_id)
        .map(|row| row.event_id.clone())
        .collect()
}

fn event_ids(timeline: &TimelineDump) -> Vec<String> {
    timeline
        .rows
        .iter()
        .filter(|row| !row.event_id.is_empty())
        .map(|row| row.event_id.clone())
        .collect()
}

fn asked_in(app: &App, room_id: &str) -> Outcome {
    let asked = app.until_logged("the verification request sent", ASKED_IN_THE_CHAT)?;
    assert_eq!(asked.get("room_id"), Some(&Value::from(room_id)));
    Ok(())
}

fn compare_and_match(app: &App) -> Outcome {
    app.until_labelled(COMPARE_THE_EMOJI)?;
    app.click(THEY_MATCH)?;
    app.until_labelled(USER_VERIFIED)?;
    Ok(())
}

#[test]
fn the_sheet_reads_an_invited_member_someone_outside_the_room_and_a_verified_moderator_whose_pronouns_come_late()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "slow,verified")
            .window(900, 760)
            .pace(1.0),
    )?;
    app.select_room(RUST)?;

    let leo = open_sheet(&app, LEO)?;
    assert_eq!(leo.name.as_deref(), Some("Leo"));
    assert_eq!(leo.role.as_deref(), Some("member"));
    assert_eq!(leo.membership.as_deref(), Some("invited"));
    app.until_labelled("Invited to this room")?;

    let nadia = open_sheet(&app, NADIA)?;
    assert_eq!(nadia.membership.as_deref(), Some("outside"));
    let named = app.until("Nadia named by her global profile", |view| {
        sheet_of(view, NADIA).and_then(|sheet| sheet.name.clone())
    })?;
    assert_eq!(named, "Nadia");
    app.until_labelled("Not in this room")?;

    let sarah = open_sheet(&app, SARAH)?;
    assert_eq!(sarah.role.as_deref(), Some("moderator"));
    assert_eq!(sarah.membership.as_deref(), Some("joined"));
    assert_eq!(sarah.identity, "verified");
    assert_eq!(sarah.direct, "open");
    assert_eq!(sarah.direct_room.as_deref(), Some(SARAH_DM));
    assert_eq!(sarah.pronouns, None);
    let pronouns = app.until("Sarah's pronouns", |view| {
        sheet_of(view, SARAH).and_then(|sheet| sheet.pronouns.clone())
    })?;
    assert_eq!(pronouns, ["she/her"]);
    Ok(())
}

#[test]
fn a_failed_profile_read_opens_on_retry_and_the_retry_loads_it() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "profile-fails")
            .window(900, 760),
    )?;
    app.select_room(RUST)?;
    app.op(Op::OpenUserInfo {
        user_id: MARCUS.to_owned(),
    })?;
    let failed = app.until("the failed read", |view| {
        (view.user_info.status.as_deref() == Some("read-failed")).then(|| view.user_info.clone())
    })?;
    assert!(failed.open);
    assert_eq!(failed.user_id.as_deref(), Some(MARCUS));
    assert_eq!(failed.error.kind, "user-info-failed");
    assert_eq!(plain(&failed.error.detail), MARCUS);
    app.until_labelled(&format!(
        "Could not load the profile of {}",
        failed.error.detail
    ))?;

    app.until_labelled("Retry")?;
    app.click("Retry")?;
    let loaded = app.until("the profile read again", |view| {
        sheet_of(view, MARCUS).cloned()
    })?;
    assert_eq!(loaded.name.as_deref(), Some("Marcus"));
    assert_eq!(loaded.role.as_deref(), Some("admin"));
    assert_eq!(loaded.error.kind, "none");
    Ok(())
}

#[test]
fn message_on_someone_you_share_a_chat_with_opens_it_and_closes_the_sheet() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "verified").window(900, 760))?;
    app.select_room(RUST)?;
    let sarah = open_sheet(&app, SARAH)?;
    assert_eq!(sarah.direct, "open");
    assert_eq!(sarah.direct_room.as_deref(), Some(SARAH_DM));

    let open_the_chat = format!("Open your chat with {}", isolated("Sarah Chen"));
    app.until_labelled(&open_the_chat)?;
    app.click(&open_the_chat)?;
    app.until_timeline("Sarah's chat open", |timeline| {
        (timeline.selected_room_id == SARAH_DM).then_some(())
    })?;
    app.until("the sheet closed", |view| {
        (!view.user_info.open).then_some(())
    })?;
    Ok(())
}

#[test]
fn message_on_someone_new_starts_a_chat_and_opens_it_once_the_room_list_shows_it() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "slow").window(900, 760))?;
    app.select_room(RUST)?;
    let marcus = open_sheet(&app, MARCUS)?;
    assert_eq!(marcus.direct, "start");
    assert_eq!(marcus.direct_room, None);

    app.op(Op::MessageUser {
        user_id: MARCUS.to_owned(),
    })?;
    let starting = app.until("Message reading Starting", |view| {
        (view.user_info.direct == "starting").then(|| view.clone())
    })?;
    assert!(starting.user_info.open);
    assert!(!listed(&starting, CHAT_MARCUS));

    app.until("the new chat listed and the sheet closed", |view| {
        (listed(view, CHAT_MARCUS) && !view.user_info.open).then_some(())
    })?;
    app.until_timeline("the new chat open", |timeline| {
        (timeline.selected_room_id == CHAT_MARCUS).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_chat_that_fails_to_start_says_so_on_the_sheet_and_offers_message_again() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "dm-fails").window(900, 760))?;
    app.select_room(RUST)?;
    open_sheet(&app, MARCUS)?;
    app.op(Op::MessageUser {
        user_id: MARCUS.to_owned(),
    })?;
    let failed = sheet_error(&app, "the failed start on the sheet")?;
    assert!(failed.user_info.open);
    assert_eq!(failed.user_info.error.kind, "direct-chat-failed");
    assert_eq!(plain(&failed.user_info.error.detail), "Marcus");
    assert_eq!(failed.user_info.direct, "start");
    assert_eq!(failed.toast.kind, "none");
    app.until_labelled(&format!(
        "Could not start a chat with {}",
        isolated("Marcus")
    ))?;
    app.until_labelled(&format!("Start a chat with {}", isolated("Marcus")))?;
    Ok(())
}

#[test]
fn sessions_say_who_cannot_be_verified_and_which_ones_their_owner_did_not_verify() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(DESIGN)?;

    let marcus = open_followed_sheet(&app, MARCUS)?;
    assert_eq!(marcus.identity, "no-identity");
    assert_eq!(marcus.verify, "hidden");
    assert_eq!(
        sessions(&marcus),
        [("MARCUSQWEA", Some("Fractal"), "not-signed-by-owner")]
    );
    app.until_labelled(&format!(
        "{} has not set up cross-signing, so these sessions cannot be verified.",
        isolated("Marcus")
    ))?;
    app.until_labelled("Session Fractal, MARCUSQWEA: Not verified by its owner")?;

    app.op(Op::CloseUserInfo)?;
    let nadia = open_followed_sheet(&app, NADIA)?;
    assert_eq!(nadia.identity, "unverified");
    assert_eq!(nadia.verify, "offered");
    assert_eq!(
        sessions(&nadia),
        [
            (
                "NADIAQWERA",
                Some("Element X on Android"),
                "signed-by-owner"
            ),
            ("NADIAQWERB", Some("Old tablet"), "not-signed-by-owner"),
        ]
    );
    app.until_labelled(&format!("Verify {}", isolated("Nadia")))?;
    app.until_labelled("Session Element X on Android, NADIAQWERA: Not verified")?;
    app.until_labelled("Session Old tablet, NADIAQWERB: Not verified by its owner")?;
    app.until("Nadia's avatar", |view| {
        (view.user_info.avatars_ready > 0).then_some(())
    })?;
    app.golden_of("nadia", "DialogCard")
}

#[test]
fn verify_asks_in_your_chat_and_they_match_verifies_the_person_and_their_sessions() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(SARAH_DM)?;
    let sarah = open_followed_sheet(&app, SARAH)?;
    assert_eq!(sarah.identity, "unverified");
    assert_eq!(sarah.verify, "offered");
    assert_eq!(
        sessions(&sarah),
        [
            (
                "SARAHQWERB",
                Some("Element Web on Firefox"),
                "signed-by-owner"
            ),
            ("SARAHQWERA", Some("Element X on iPhone"), "signed-by-owner"),
        ]
    );

    let verify_sarah = format!("Verify {}", isolated("Sarah Chen"));
    app.until_labelled(&verify_sarah)?;
    app.click(&verify_sarah)?;
    asked_in(&app, SARAH_DM)?;
    compare_and_match(&app)?;

    let verified = verified_with_sessions(&app, SARAH)?;
    assert_eq!(verified.verify, "hidden");
    assert_eq!(
        sessions(&verified),
        [
            ("SARAHQWERB", Some("Element Web on Firefox"), "verified"),
            ("SARAHQWERA", Some("Element X on iPhone"), "verified"),
        ]
    );
    let request = app.until_timeline("the request in the chat", verification_request)?;
    assert_eq!(request, ("You".to_owned(), "Sarah Chen".to_owned()));
    Ok(())
}

#[test]
fn verify_without_a_chat_starts_one_and_asks_there_once_the_room_list_shows_it() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "slow").window(900, 760))?;
    app.select_room(DESIGN)?;
    app.op(Op::OpenUserInfo {
        user_id: JORDAN.to_owned(),
    })?;
    let jordan = app.until("Verify offered for Jordan", |view| {
        sheet_of(view, JORDAN)
            .filter(|sheet| sheet.verify == "offered")
            .cloned()
    })?;
    assert_eq!(jordan.direct, "start");
    assert_eq!(jordan.direct_room, None);

    app.op(Op::VerifyUser {
        user_id: JORDAN.to_owned(),
    })?;
    let starting = app.until("a chat started for the request", |view| {
        (view.user_info.direct == "starting").then(|| view.clone())
    })?;
    assert_eq!(starting.user_info.verify, "requesting");
    assert!(!listed(&starting, CHAT_JORDAN));

    asked_in(&app, CHAT_JORDAN)?;
    assert!(listed(&app.view()?, CHAT_JORDAN));
    compare_and_match(&app)?;
    assert_eq!(app.timeline()?.selected_room_id, DESIGN);

    let verified = verified_with_sessions(&app, JORDAN)?;
    assert_eq!(
        sessions(&verified),
        [
            ("JORDANQWEA", Some("Element Desktop"), "verified"),
            ("JORDANQWEC", None, "not-signed-by-owner"),
            ("JORDANQWEB", Some("Work laptop"), "verified"),
        ]
    );
    Ok(())
}

#[test]
fn a_request_that_cannot_be_sent_says_so_on_the_sheet_and_keeps_verify() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "verify-fails").window(900, 760))?;
    app.select_room(SARAH_DM)?;
    let sarah = open_followed_sheet(&app, SARAH)?;
    assert_eq!(sarah.verify, "offered");
    app.op(Op::VerifyUser {
        user_id: SARAH.to_owned(),
    })?;
    let failed = sheet_error(&app, "the failed request on the sheet")?;
    assert_eq!(failed.user_info.error.kind, "user-verification-failed");
    assert_eq!(plain(&failed.user_info.error.detail), "Sarah Chen");
    assert_eq!(failed.user_info.verify, "offered");
    assert_eq!(failed.toast.kind, "none");
    app.until_labelled(&format!(
        "Could not ask {} to verify. Try again.",
        isolated("Sarah Chen")
    ))?;
    assert!(!app.logged(ASKED_IN_THE_CHAT));
    Ok(())
}

#[test]
fn a_declined_request_stops_the_dialog_and_the_sheet_keeps_offering_verify() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "verify-declined")
            .window(900, 760),
    )?;
    app.select_room(SARAH_DM)?;
    open_followed_sheet(&app, SARAH)?;
    app.op(Op::VerifyUser {
        user_id: SARAH.to_owned(),
    })?;
    asked_in(&app, SARAH_DM)?;
    app.until_labelled("Verification stopped")?;
    app.until_labelled("The other device cancelled the verification.")?;
    let sheet = app.view()?.user_info;
    assert!(sheet.open);
    assert_eq!(sheet.identity, "unverified");
    assert_eq!(sheet.verify, "offered");
    Ok(())
}

#[test]
fn an_unverified_session_offers_no_verify_but_lists_the_sessions() -> Outcome {
    let app = App::launch(Demo::new().with(ENCRYPTION, "unverified").window(900, 760))?;
    app.select_room(SARAH_DM)?;
    let sarah = open_followed_sheet(&app, SARAH)?;
    assert_eq!(sarah.identity, "unverified");
    assert_eq!(sarah.verify, "hidden");
    assert_eq!(sessions(&sarah).len(), 2);
    app.until_labelled("Session Element X on iPhone, SARAHQWERA: Not verified")?;
    let verify_tiles = app.labelled(&format!("Verify {}", isolated("Sarah Chen")))?;
    assert!(!verify_tiles.iter().any(Element::shown));
    Ok(())
}

#[test]
fn ignoring_someone_turns_the_row_to_stop_ignoring_and_replays_the_room_without_them() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "slow").window(900, 760))?;
    app.select_room(RUST)?;
    let before = app.until_timeline("Marcus's messages", |timeline| {
        (!rows_from(timeline, MARCUS).is_empty()).then(|| timeline.clone())
    })?;
    let marcus_rows = rows_from(&before, MARCUS);
    let kept: Vec<String> = event_ids(&before)
        .into_iter()
        .filter(|event_id| !marcus_rows.contains(event_id))
        .collect();

    open_sheet(&app, MARCUS)?;
    app.op(Op::IgnoreUser {
        user_id: MARCUS.to_owned(),
    })?;
    app.until("the ignore under way", |view| {
        view.user_info.ignore_busy.then_some(())
    })?;
    app.until("Marcus ignored", |view| {
        sheet_of(view, MARCUS)
            .filter(|sheet| sheet.ignored && !sheet.ignore_busy)
            .map(|_| ())
    })?;
    app.until_labelled("Stop ignoring")?;
    let replayed = app.until_timeline("the room replayed without Marcus", |timeline| {
        (!timeline.rows.is_empty() && rows_from(timeline, MARCUS).is_empty())
            .then(|| event_ids(timeline))
    })?;
    assert_eq!(replayed, kept);
    Ok(())
}

#[test]
fn an_admin_removes_then_bans_a_member_and_the_sheet_offers_unban() -> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "admin,slow").window(900, 760))?;
    app.select_room(RUST)?;
    let kai = open_sheet(&app, KAI)?;
    assert!(kai.may_kick);
    assert!(kai.may_ban);
    assert!(!kai.may_unban);

    app.op(Op::KickUser {
        user_id: KAI.to_owned(),
        reason: String::new(),
    })?;
    app.until("the removal under way", |view| {
        (view.user_info.moderating == "kick").then_some(())
    })?;
    let removed = moderated(&app, "left")?;
    assert!(!removed.may_kick);
    assert!(removed.may_ban);

    app.op(Op::BanUser {
        user_id: KAI.to_owned(),
        reason: String::new(),
    })?;
    app.until("the ban under way", |view| {
        (view.user_info.moderating == "ban").then_some(())
    })?;
    let banned = moderated(&app, "banned")?;
    assert!(!banned.may_ban);
    assert!(banned.may_unban);
    app.until_labelled("Banned from this room")?;
    app.until_labelled("Unban")?;
    Ok(())
}

#[test]
fn a_failed_removal_says_so_on_the_sheet_and_keeps_offering_remove() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "admin,kick-fails")
            .window(900, 760),
    )?;
    app.select_room(RUST)?;
    open_sheet(&app, KAI)?;
    app.op(Op::KickUser {
        user_id: KAI.to_owned(),
        reason: String::new(),
    })?;
    let failed = sheet_error(&app, "the failed removal on the sheet")?;
    assert_eq!(failed.user_info.error.kind, "kick-failed");
    assert_eq!(plain(&failed.user_info.error.detail), "Kai");
    assert_eq!(failed.user_info.membership.as_deref(), Some("joined"));
    assert!(failed.user_info.may_kick);
    assert_eq!(failed.toast.kind, "none");
    app.until_labelled(&format!(
        "Could not remove {} from the room",
        isolated("Kai")
    ))?;
    app.until_labelled("Remove from room")?;
    Ok(())
}

#[test]
fn the_drawers_header_opens_your_sheet_with_no_room_selected_by_pointer_and_by_keys() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "slow")
            .window(900, 760)
            .pace(1.0),
    )?;
    app.until("signed in", |view| {
        (view.lifecycle.step == "logged-in").then_some(())
    })?;
    app.op(Op::OpenUserInfo {
        user_id: SARAH.to_owned(),
    })?;
    let refused = app.until_logged("someone else's sheet refused", NO_ROOM_SELECTED)?;
    assert_eq!(refused.get("user_id"), Some(&Value::from(SARAH)));
    assert!(!app.view()?.user_info.open);

    app.click(MENU)?;
    app.click(VIEW_YOUR_PROFILE)?;
    let opened = app.until("your sheet outside any room", |view| {
        sheet_of(view, ALEX).cloned()
    })?;
    assert_eq!(opened.room_id, None);
    assert!(opened.is_self);
    assert_eq!(opened.name, None);
    assert_eq!(opened.pronouns, None);
    assert!(opened.has_avatar_mxc);
    assert_eq!(opened.role.as_deref(), Some("member"));
    assert_eq!(opened.membership.as_deref(), Some("unknown"));
    assert_eq!(opened.direct, "hidden");
    assert_eq!(opened.verify, "hidden");
    assert_eq!(
        opened.link.as_deref(),
        Some("https://matrix.to/#/@alex:matrix.org")
    );
    let named = app.until("you named by your global profile", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.name.is_some())
            .cloned()
    })?;
    assert_eq!(named.name.as_deref(), Some("Alex"));
    assert_eq!(named.pronouns, Some(vec!["he/they".to_owned()]));
    app.until_labelled("Copy the link to this profile")?;

    app.op(Op::CloseUserInfo)?;
    app.until("your sheet closed", |view| {
        (!view.user_info.open).then_some(())
    })?;
    app.click(MENU)?;
    app.until_labelled(VIEW_YOUR_PROFILE)?;
    app.key(ENTER)?;
    let by_keys = app.until("your sheet opened by keys", |view| {
        sheet_of(view, ALEX).cloned()
    })?;
    assert_eq!(by_keys.room_id, None);
    Ok(())
}

#[test]
fn with_a_room_selected_the_drawers_header_opens_your_sheet_as_a_member_of_it() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    app.click(MENU)?;
    app.click(VIEW_YOUR_PROFILE)?;
    let sheet = app.until("your sheet in the room", |view| {
        sheet_of(view, ALEX).cloned()
    })?;
    assert_eq!(sheet.room_id.as_deref(), Some(RUST));
    assert_eq!(sheet.membership.as_deref(), Some("joined"));
    assert!(sheet.is_self);
    assert_eq!(sheet.name.as_deref(), Some("Alex"));
    Ok(())
}

#[test]
fn a_persons_avatar_opens_whole_over_their_sheet_and_closes_back_to_it() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    open_sheet(&app, SARAH)?;
    app.click(VIEW_AVATAR)?;
    let avatar = views_picture(&app, "avatar", SARAH_NAME)?;
    assert_eq!((avatar.source_width, avatar.source_height), AVATAR_SIZE);
    assert!(avatar.sent_at.is_empty() && avatar.caption.is_empty());
    assert!(!avatar.earlier && !avatar.later);
    app.key(ESCAPE)?;
    closed(&app)?;
    assert!(app.view()?.user_info.open);
    Ok(())
}

#[test]
fn an_avatar_opened_by_keyboard_keeps_tab_in_the_viewer_and_gets_the_focus_back() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(SARAH_DM)?;
    open_sheet(&app, SARAH)?;
    app.until_labelled(VIEW_AVATAR)?;
    app.key(TAB)?;
    ringed(&app, VIEW_AVATAR)?;
    app.key(ENTER)?;
    views_picture(&app, "avatar", SARAH_NAME)?;
    for button in VIEWER_BUTTONS_AT_THE_FIT {
        app.key(TAB)?;
        ringed(&app, button)?;
    }
    app.key(TAB)?;
    ringed(&app, &format!("Avatar of {}", isolated(SARAH_NAME)))?;
    app.key(ESCAPE)?;
    closed(&app)?;
    ringed(&app, VIEW_AVATAR)
}
