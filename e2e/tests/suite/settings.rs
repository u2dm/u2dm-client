use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{LIVE, call_dump, call_where};
use u2dm_e2e::demo::{CALLS, Demo, KEYRING, NOTIFY, PRESENCE, PROFILES, SETTINGS, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    DESIGN, LEO, MARCUS, MATRIX_HQ, PRIYA_DM, RUST, SARAH_DM, STICKER_SPAM, VERA,
};
use u2dm_e2e::key::{CONTROL, DOWN, ENTER, ESCAPE};
use u2dm_e2e::lookup::{room, row};
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::{
    CallDeviceKind, JoinCall, OpenCallSheet, ProbeCommand as Op, ProfileTriggerOp, SaveProfile,
};
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::settings::{
    ProfileRowDto, RulesDto, SettingsDialogDto, SettingsValuesDto, StorageDto,
};

const DIALOG_CARD: &str = "DialogCard";
const SIDE_BY_SIDE: &str = "side-by-side";
const STACKED: &str = "stacked";
const NOTIFICATIONS: &str = "notifications";
const READY: &str = "ready";
const NOT_LOADED: &str = "not-loaded";
const LOADING: &str = "idle";
const NOTICE_SHOWS: &str = "demo: a desktop notification shows";
const PRESENCE_SENT: &str = "demo: presence reaches the homeserver";
const RECEIPT_SENT: &str = "demo: a read receipt goes out";
const IGNORE_LIST_CHANGES: &str = "demo: changing the ignore list";
const PROFILE_WRITTEN: &str = "demo: a saved profile is written";
const TASKS_LEFT: &str = "left cancelled tasks to finish unobserved";
const RULES_FOLLOW: &str = "notification-rules-follow";
const STATUS: &str = "Writing the demo";
const HEADSET: &str = "USB Headset";
const CAMERA_PREVIEW: &str = "demo-camera-preview";
const SPRINKLES: &str = "@sprinkles:spam.example";
const NIGHT_SHIFT: &str = "night-shift";
const DAY_SHIFT_AVATAR: &str = "mxc://demo.local/profile-day-shift";
const INITIALS: &str = "cleared";
const FIRE: &str = "🔥";
const CRYING: &str = "😭";
const QUICK_REACTIONS: [&str; 8] = ["❤️", "😕", "🎉", "😭", "😄", "👎", "👍", "🫃"];
const SWAPPED: [&str; 8] = ["😭", "😕", "🎉", "🔥", "😄", "👎", "👍", "🫃"];
const DESK: &str = "demo-sarah-desk";
const PICTURES: [&str; 5] = [
    "demo-sarah-desk",
    "demo-sarah-iphone-encoded-heic",
    "demo-sarah-garden-encoded-avif",
    "demo-sarah-sketch-encoded-jxl",
    "demo-sarah-pixels-encoded-qoi",
];
const OWN_STICKER: &str = "demo-sticker-small";
const OTHERS_STICKERS: [&str; 4] = [
    "demo-sticker-crisp-encoded-svg",
    "demo-sticker-ship",
    "demo-sticker-tall",
    "demo-sticker-anim",
];
const ANIMATED_STICKER: &str = "demo-sticker-anim";
const CLEARABLE_AT_START: u64 = 412 * 1024 * 1024;
const KEPT_BYTES: u64 = 18 * 1024 * 1024;
const JOIN_MARCUS: &str = "demo-rust-svc-join-marcus";
const JOIN_KAI: &str = "demo-rust-svc-join-kai";
const RENAME_KAI: &str = "demo-rust-svc-name";
const SEARCH: &str = "Search settings";
const RULES_NOT_CHANGED: &str = "Your notification rules could not be changed. Try again.";

fn text<'a>(fields: &'a Value, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

fn open_settings(app: &App, page: Option<&str>) -> Outcome {
    app.op(Op::OpenSettings {
        page: page.map(str::to_owned),
    })
    .map(drop)
}

fn show_page(app: &App, page: &str) -> Outcome {
    app.op(Op::ShowSettingsPage {
        page: page.to_owned(),
    })
    .map(drop)
}

fn set(app: &App, name: &str, value: &str) -> Outcome {
    app.op(Op::SetSetting {
        name: name.to_owned(),
        value: value.to_owned(),
    })
    .map(drop)
}

fn values_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&SettingsValuesDto) -> bool,
) -> Result<SettingsValuesDto, Failure> {
    app.until(what, |view| {
        holds(&view.settings.values).then(|| view.settings.values.clone())
    })
}

fn dialog_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&SettingsDialogDto) -> bool,
) -> Result<SettingsDialogDto, Failure> {
    app.until(what, |view| {
        view.settings.dialog.clone().filter(|dialog| holds(dialog))
    })
}

fn rules_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&RulesDto) -> bool,
) -> Result<RulesDto, Failure> {
    app.until(what, |view| {
        holds(&view.settings.rules).then(|| view.settings.rules.clone())
    })
}

fn keywords(rules: &RulesDto) -> Vec<(&str, bool)> {
    rules
        .keywords
        .iter()
        .map(|keyword| (keyword.keyword.as_str(), keyword.busy))
        .collect()
}

fn storage(view: &ViewDto) -> Option<StorageDto> {
    view.settings
        .dialog
        .as_ref()
        .map(|dialog| dialog.storage.clone())
}

fn profile(view: &ViewDto, holds: impl Fn(&ProfileRowDto) -> bool) -> Option<ProfileRowDto> {
    view.settings
        .profiles
        .rows
        .iter()
        .find(|row| holds(row))
        .cloned()
}

fn named(row: &ProfileRowDto, name: &str) -> bool {
    row.name.as_deref() == Some(name)
}

fn triggers(row: &ProfileRowDto) -> Vec<(&str, &str, bool)> {
    row.triggers
        .iter()
        .map(|trigger| {
            (
                trigger.prefix.as_str(),
                trigger.suffix.as_str(),
                trigger.keep,
            )
        })
        .collect()
}

fn ignored(view: &ViewDto) -> Vec<(&str, Option<&str>, bool)> {
    view.settings
        .ignored
        .people
        .iter()
        .map(|person| (person.user_id.as_str(), person.name.as_deref(), person.busy))
        .collect()
}

fn media_state<'a>(timeline: &'a TimelineDump, event_id: &str) -> Option<&'a str> {
    row(timeline, event_id).map(|row| row.media_state.as_str())
}

fn ready_rows(timeline: &TimelineDump) -> Vec<String> {
    timeline
        .rows
        .iter()
        .filter(|row| row.media_state == READY)
        .map(|row| row.event_id.clone())
        .collect()
}

fn in_state(timeline: &TimelineDump, event_ids: &[&str], state: &str) -> bool {
    event_ids
        .iter()
        .all(|event_id| media_state(timeline, event_id) == Some(state))
}

fn lit(view: &ViewDto, room_id: &str) -> bool {
    room(view, room_id).is_some_and(|listed| listed.has_activity || listed.alert)
}

fn stamps(timeline: &TimelineDump) -> Vec<&str> {
    timeline
        .rows
        .iter()
        .map(|row| row.timestamp.as_str())
        .filter(|stamp| !stamp.is_empty())
        .collect()
}

fn on_a_twelve_hour_clock(stamp: &str) -> bool {
    stamp.ends_with("AM") || stamp.ends_with("PM")
}

fn on_a_twenty_four_hour_clock(stamp: &str) -> bool {
    let two_digits = |part: &str| part.len() == 2 && part.chars().all(|c| c.is_ascii_digit());
    stamp
        .split_once(':')
        .is_some_and(|(hours, minutes)| two_digits(hours) && two_digits(minutes))
}

fn shown_of(app: &App, type_name: &str) -> Result<Vec<Element>, Failure> {
    Ok(app
        .elements(type_name)?
        .into_iter()
        .filter(Element::shown)
        .collect())
}

fn result(app: &App, label: &str, page: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("{label} found on {page}"), |app| {
        Ok(app.labelled(label)?.into_iter().find(|element| {
            element.shown()
                && element.role.as_deref() == Some("ListItem")
                && element.description.as_deref() == Some(page)
        }))
    })
}

fn search_field(app: &App) -> Result<Element, Failure> {
    app.until_inspected("the search field", |app| {
        Ok(app
            .labelled(SEARCH)?
            .into_iter()
            .find(|element| element.shown() && element.is("TextInput")))
    })
}

#[test]
fn settings_open_on_appearance_beside_the_categories_and_turn_the_theme_dark_at_once() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    open_settings(&app, None)?;
    let dialog = dialog_where(&app, "Settings beside the categories", |dialog| {
        dialog.layout == SIDE_BY_SIDE
    })?;
    assert_eq!(dialog.page, "appearance");
    assert!(!dialog.listing);

    set(&app, "theme", "dark")?;
    set(&app, "motion", "reduced")?;
    values_where(&app, "a dark theme with reduced motion", |values| {
        values.theme == "dark" && values.motion == "reduced"
    })?;
    app.golden_of("dark", DIALOG_CARD)?;
    Ok(())
}

#[test]
fn ctrl_enter_sends_while_enter_breaks_the_line_and_receipts_go_out_private() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    open_settings(&app, Some("messages"))?;
    set(&app, "send_key", "ctrl-enter")?;
    show_page(&app, "privacy")?;
    set(&app, "receipts", "private")?;
    set(&app, "typing-notices", "false")?;
    values_where(
        &app,
        "Ctrl+Enter, private receipts, no typing notices",
        |values| {
            values.send_key == "ctrl-enter"
                && values.receipts == "private"
                && !values.typing_notices
        },
    )?;
    dialog_where(&app, "Privacy and safety", |dialog| {
        dialog.page == "privacy"
    })?;
    app.until_logged_where(
        "typing notices stopped",
        "telling rooms that you type changed",
        |fields| fields.get("on").and_then(Value::as_bool) == Some(false),
    )?;

    app.op(Op::CloseSettings)?;
    app.until("Settings closed", |view| {
        view.settings.dialog.is_none().then_some(())
    })?;
    app.select_room(DESIGN)?;
    app.until_logged_where("a private read receipt", RECEIPT_SENT, |fields| {
        text(fields, "visibility") == Some("Private")
    })?;

    app.focus_composer()?;
    app.type_text("hello")?;
    app.key(ENTER)?;
    app.type_text("world")?;
    app.chord(&[CONTROL], ENTER)?;
    let timeline = app.until_timeline("both lines sent as one message", |timeline| {
        timeline
            .rows
            .last()
            .is_some_and(|row| row.is_own && row.body == "hello\nworld")
            .then(|| timeline.clone())
    })?;
    assert!(timeline.rows.iter().all(|row| row.body != "hello"));
    Ok(())
}

#[test]
fn a_saved_profile_is_added_as_the_default_and_another_renamed_each_busy_until_its_echo() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(PROFILES, "saved")
            .window(900, 760)
            .pace(1.0),
    )?;
    open_settings(&app, Some("profiles"))?;
    let rows = app.until("the saved profiles", |view| {
        let profiles = &view.settings.profiles;
        (profiles.known && profiles.rows.len() == 2).then(|| profiles.rows.clone())
    })?;
    let [night, day] = rows.as_slice() else {
        return Err(Failure::new(format!(
            "{} saved profiles, not two",
            rows.len()
        )));
    };
    assert_eq!(
        (
            night.name.as_deref(),
            night.avatar.as_str(),
            night.by_default
        ),
        (Some("Night shift"), INITIALS, false)
    );
    assert_eq!(triggers(night), [("ns: ", "", false)]);
    assert_eq!(
        (day.name.as_deref(), day.avatar.as_str(), day.by_default),
        (Some("Day shift"), DAY_SHIFT_AVATAR, false)
    );
    assert_eq!(triggers(day), [("ds: ", "", false), ("", " -day", false)]);

    app.op(Op::SaveProfile(SaveProfile {
        name: "Fox".to_owned(),
        triggers: vec![
            ProfileTriggerOp {
                prefix: "f: ".to_owned(),
                ..ProfileTriggerOp::default()
            },
            ProfileTriggerOp {
                suffix: " -fox".to_owned(),
                keep: true,
                ..ProfileTriggerOp::default()
            },
        ],
        by_default: true,
        ..SaveProfile::default()
    }))?;
    let fox = app.until("Fox busy until its echo", |view| {
        profile(view, |row| named(row, "Fox") && row.busy)
    })?;
    assert!(fox.by_default);
    assert_eq!(triggers(&fox), [("f: ", "", false), ("", " -fox", true)]);
    let fox = app.until("Fox echoed", |view| {
        profile(view, |row| named(row, "Fox") && !row.busy)
    })?;
    assert!(fox.by_default);
    app.until_logged_where("Fox written", PROFILE_WRITTEN, |fields| {
        text(fields, "id") == Some(fox.id.as_str())
            && fields.get("by_default").and_then(Value::as_bool) == Some(true)
    })?;

    app.op(Op::SaveProfile(SaveProfile {
        id: Some(NIGHT_SHIFT.to_owned()),
        name: "Night owl".to_owned(),
        triggers: vec![ProfileTriggerOp {
            prefix: "no: ".to_owned(),
            ..ProfileTriggerOp::default()
        }],
        ..SaveProfile::default()
    }))?;
    app.until("Night owl busy until its echo", |view| {
        profile(view, |row| {
            row.id == NIGHT_SHIFT && named(row, "Night owl") && row.busy
        })
    })?;
    let owl = app.until("Night owl echoed", |view| {
        profile(view, |row| {
            row.id == NIGHT_SHIFT && named(row, "Night owl") && !row.busy
        })
    })?;
    assert_eq!(triggers(&owl), [("no: ", "", false)]);
    assert_eq!(owl.avatar, INITIALS);
    assert!(!owl.by_default);
    let view = app.view()?;
    assert_eq!(view.settings.profiles.rows.len(), 3);
    assert!(
        view.settings
            .profiles
            .rows
            .iter()
            .all(|row| !row.busy && (row.by_default == named(row, "Fox")))
    );
    Ok(())
}

#[test]
fn sharing_presence_off_says_offline_once_with_the_status_and_on_says_online_at_once() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(PRESENCE, "partners,status")
            .window(900, 760),
    )?;
    app.until_logged_where("online said at the start", PRESENCE_SENT, |fields| {
        text(fields, "availability") == Some("Online")
    })?;
    set(&app, "share-presence", "false")?;
    let offline = app.until_logged_where("offline said", PRESENCE_SENT, |fields| {
        text(fields, "availability") == Some("Offline")
    })?;
    assert_eq!(text(&offline, "status"), Some(STATUS));
    values_where(&app, "presence no longer shared", |values| {
        !values.share_presence
    })?;

    set(&app, "share-presence", "true")?;
    app.until_logged_times("online said again", PRESENCE_SENT, 3)?;
    let lines = app.logged_fields(PRESENCE_SENT);
    let said: Vec<(Option<&str>, Option<&str>)> = lines
        .iter()
        .map(|fields| (text(fields, "availability"), text(fields, "status")))
        .collect();
    assert_eq!(
        said,
        [
            (Some("Online"), Some(STATUS)),
            (Some("Offline"), Some(STATUS)),
            (Some("Online"), Some(STATUS)),
        ]
    );
    Ok(())
}

#[test]
fn hidden_message_text_notifies_new_message_and_turning_notifications_off_withdraws_them() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(NOTIFY, "group,dm,mention")
            .window(900, 760),
    )?;
    app.op(Op::WindowFocus { focused: false })?;
    set(&app, "hide-message-text", "true")?;
    values_where(&app, "message text hidden", |values| {
        values.hide_message_text
    })?;
    for room_id in [RUST, PRIYA_DM, MATRIX_HQ] {
        let shown = app.until_logged_where(
            &format!("the notice for {room_id}"),
            NOTICE_SHOWS,
            |fields| text(fields, "room_id") == Some(room_id),
        )?;
        assert_eq!(text(&shown, "body"), Some("New message"));
    }
    let view = app.until("three notices without their text", |view| {
        (view.notifications.len() == 3
            && view
                .notifications
                .iter()
                .all(|notice| notice.kind == "hidden-message"))
        .then(|| view.clone())
    })?;
    let attention = view.directory.attention;

    set(&app, "desktop-notifications", "false")?;
    app.until_logged_where(
        "the notices withdrawn",
        "desktop notifications turned off; withdrawing what shows",
        |fields| fields.get("shown").and_then(Value::as_u64) == Some(3),
    )?;
    let view = app.until("no notice left", |view| {
        view.notifications.is_empty().then(|| view.clone())
    })?;
    for room_id in [RUST, PRIYA_DM, MATRIX_HQ] {
        assert!(lit(&view, room_id), "{room_id} is no longer unread");
    }
    assert_eq!(view.directory.attention, attention);
    assert!(!view.settings.values.desktop_notifications);
    Ok(())
}

#[test]
fn call_settings_propose_the_camera_remember_the_microphone_and_open_call_only_on_the_speaker()
-> Outcome {
    let app = App::launch(Demo::new().with(CALLS, "active,speeches").window(900, 760))?;
    app.select_room(DESIGN)?;
    set(&app, "camera-on-join", "true")?;
    set(&app, "follow-speaker", "true")?;
    set(&app, "call_layout", "call-only")?;
    values_where(&app, "the call settings", |values| {
        values.camera_on_join && values.follow_speaker && values.call_layout == "call-only"
    })?;

    app.op(Op::OpenCallSheet(OpenCallSheet {
        room_id: Some(DESIGN.to_owned()),
        video: true,
        ..OpenCallSheet::default()
    }))?;
    let sheet = app.until("the sheet previewing the camera", |view| {
        view.call.sheet.clone().filter(|sheet| {
            sheet.room_id == DESIGN
                && sheet
                    .preview
                    .as_ref()
                    .is_some_and(|preview| preview.state == "local")
        })
    })?;
    assert!(sheet.camera);
    assert_eq!(
        sheet.preview.and_then(|preview| preview.feed).as_deref(),
        Some(CAMERA_PREVIEW)
    );

    app.op(Op::UseCallDevice {
        kind: CallDeviceKind::Microphone,
        key: Some(HEADSET.to_owned()),
    })?;
    values_where(&app, "the headset remembered", |values| {
        values.remembered_devices.microphone.as_deref() == Some(HEADSET)
    })?;
    app.until("the headset chosen on the sheet", |view| {
        view.call
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.devices.as_ref())
            .is_some_and(|devices| {
                devices.microphones.iter().any(|microphone| {
                    microphone.chosen && microphone.key.as_deref() == Some(HEADSET)
                })
            })
            .then_some(())
    })?;

    app.op(Op::JoinCall(JoinCall {
        room_id: Some(DESIGN.to_owned()),
        microphone: true,
        camera: true,
        ..JoinCall::default()
    }))?;
    call_where(
        &app,
        "the call live with the camera, following the speaker",
        |call| {
            call.room_id == DESIGN
                && call.phase == LIVE
                && call.follows_speaker
                && call.camera == "on"
        },
    )?;
    call_dump(&app, "the stage on screen", |call| {
        call.band && call.media_shown
    })?;
    app.until_inspected("the composer hidden for Call only", |app| {
        Ok(shown_of(app, "ComposerField")?.is_empty().then_some(()))
    })?;
    Ok(())
}

#[test]
fn with_load_media_automatically_off_others_media_waits_for_a_load_and_your_own_still_loads()
-> Outcome {
    let app = App::launch(Demo::new().with(SETTINGS, "media-slow").window(900, 760))?;
    set(&app, "auto-load-media", "false")?;
    values_where(&app, "media no longer loaded by itself", |values| {
        !values.auto_load_media
    })?;
    app.select_room(SARAH_DM)?;
    app.until_timeline("Sarah's pictures waiting", |timeline| {
        in_state(timeline, &PICTURES, NOT_LOADED).then_some(())
    })?;
    app.until_labelled("Load image")?;

    app.op(Op::LoadMedia {
        event_id: DESK.to_owned(),
    })?;
    app.until_timeline("the desk loading", |timeline| {
        (media_state(timeline, DESK) == Some(LOADING)).then_some(())
    })?;
    let timeline = app.until_timeline("the desk loaded", |timeline| {
        (media_state(timeline, DESK) == Some(READY)).then(|| timeline.clone())
    })?;
    assert!(in_state(&timeline, &PICTURES[1..], NOT_LOADED));

    app.select_room(STICKER_SPAM)?;
    app.until_timeline("your sticker loaded, the others waiting", |timeline| {
        (in_state(timeline, &[OWN_STICKER], READY)
            && in_state(timeline, &OTHERS_STICKERS, NOT_LOADED))
        .then_some(())
    })?;
    Ok(())
}

#[test]
fn with_play_animated_images_off_an_animated_sticker_holds_its_first_frame() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(STICKER_SPAM)?;
    app.until_timeline("the animated sticker playing", |timeline| {
        (media_state(timeline, ANIMATED_STICKER) == Some(READY) && timeline.playing_animations > 0)
            .then_some(())
    })?;
    set(&app, "play-animations", "false")?;
    let held = app.until_timeline("every animation held", |timeline| {
        (timeline.playing_animations == 0).then(|| timeline.clone())
    })?;
    assert_eq!(media_state(&held, ANIMATED_STICKER), Some(READY));
    assert!(!app.view()?.settings.values.play_animations);

    set(&app, "play-animations", "true")?;
    app.until_timeline("the sticker playing again", |timeline| {
        (timeline.playing_animations > 0).then_some(())
    })?;
    Ok(())
}

#[test]
fn the_media_page_measures_and_clears_downloads_while_the_open_room_keeps_its_pictures() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(SETTINGS, "cache-slow,media-slow")
            .window(900, 760),
    )?;
    app.select_room(SARAH_DM)?;
    app.until_timeline("Sarah's desk in the window", |timeline| {
        row(timeline, DESK).map(drop)
    })?;
    app.op(Op::JumpToEvent {
        event_id: DESK.to_owned(),
    })?;
    let shown = app.until_timeline("Sarah's desk shown", |timeline| {
        (media_state(timeline, DESK) == Some(READY)).then(|| ready_rows(timeline))
    })?;
    open_settings(&app, Some("media"))?;
    app.until("the downloads being measured", |view| {
        storage(view).filter(|storage| storage.state == "measuring")
    })?;
    let measured = app.until("the downloads measured", |view| {
        storage(view).filter(|storage| storage.state == "measured")
    })?;
    assert_eq!(measured.clearable_bytes, Some(CLEARABLE_AT_START));
    assert_eq!(measured.kept_bytes, Some(KEPT_BYTES));

    app.op(Op::ClearMediaCache)?;
    app.until("the clear under way", |view| {
        storage(view).filter(|storage| storage.state == "clearing")
    })?;
    let cleared = app.until("the size fallen", |view| {
        storage(view)
            .filter(|storage| view.settings.media_cleared == 1 && storage.state == "measured")
    })?;
    assert_eq!(cleared.clearable_bytes, Some(0));
    assert_eq!(cleared.kept_bytes, Some(KEPT_BYTES));
    app.until_logged(
        "the downloads cleared",
        "demo: the downloaded media is cleared",
    )?;
    app.until_timeline("Sarah's pictures back from disk", |timeline| {
        shown
            .iter()
            .all(|event_id| media_state(timeline, event_id) == Some(READY))
            .then_some(())
    })?;
    assert!(
        !app.view()?
            .settings
            .dialog
            .is_some_and(|dialog| dialog.clear_failed)
    );
    Ok(())
}

#[test]
fn notification_rule_changes_show_at_once_and_a_new_keyword_is_busy_until_its_echo() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(SETTINGS, "rules-slow,keywords")
            .window(900, 760),
    )?;
    open_settings(&app, Some(NOTIFICATIONS))?;
    let rules = rules_where(&app, "the account's rules", |rules| rules.known)?;
    assert_eq!(
        (
            rules.account.as_str(),
            rules.direct.as_str(),
            rules.group.as_str()
        ),
        ("on", "all-messages", "all-messages")
    );
    assert_eq!(keywords(&rules), [("standup", false), ("deploy", false)]);

    app.op(Op::SetAccountNotifications { on: false })?;
    rules_where(&app, "the account's notifications off", |rules| {
        rules.account == "off"
    })?;
    app.until_logged_where(
        "the account's change written",
        "demo: the account's notifications change",
        |fields| fields.get("on").and_then(Value::as_bool) == Some(false),
    )?;

    app.op(Op::SetRoomDefault {
        rooms: "group".to_owned(),
        mode: "mentions-and-keywords".to_owned(),
    })?;
    rules_where(&app, "group rooms on mentions and keywords", |rules| {
        rules.group == "mentions-and-keywords"
    })?;
    app.until_logged_where(
        "the default written",
        "demo: a room default changes",
        |fields| {
            text(fields, "rooms") == Some("Group")
                && text(fields, "mode") == Some("MentionsAndKeywords")
        },
    )?;

    app.op(Op::AddKeyword {
        keyword: "launch".to_owned(),
    })?;
    rules_where(&app, "launch busy until its echo", |rules| {
        keywords(rules).contains(&("launch", true))
    })?;
    rules_where(&app, "launch echoed", |rules| {
        keywords(rules) == [("standup", false), ("deploy", false), ("launch", false)]
    })?;
    app.until_logged_where(
        "the keyword written",
        "demo: a keyword rule is added",
        |fields| text(fields, "keyword") == Some("launch"),
    )?;

    app.op(Op::RemoveKeyword {
        keyword: "deploy".to_owned(),
    })?;
    let rules = rules_where(&app, "deploy removed", |rules| {
        keywords(rules) == [("standup", false), ("launch", false)]
    })?;
    app.until_logged_where(
        "the removal written",
        "demo: a keyword rule is removed",
        |fields| text(fields, "keyword") == Some("deploy"),
    )?;
    assert_eq!(
        (rules.account.as_str(), rules.group.as_str(), rules.failed),
        ("off", "mentions-and-keywords", false)
    );
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn a_rule_change_that_fails_is_taken_back_and_said_on_the_page_or_in_a_toast() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(SETTINGS, "rules-fail,keywords")
            .window(900, 760),
    )?;
    open_settings(&app, Some(NOTIFICATIONS))?;
    rules_where(&app, "the account's rules", |rules| rules.known)?;
    app.op(Op::SetAccountNotifications { on: false })?;
    let rules = rules_where(&app, "the change refused", |rules| rules.failed)?;
    assert_eq!(rules.account, "on");
    app.until_labelled(RULES_NOT_CHANGED)?;
    app.op(Op::AddKeyword {
        keyword: "launch".to_owned(),
    })?;
    app.until_logged_times(
        "the keyword refused",
        "a notification rule was not changed",
        2,
    )?;
    rules_where(&app, "the keyword taken back", |rules| {
        keywords(rules) == [("standup", false), ("deploy", false)]
    })?;
    assert_eq!(app.view()?.toast.kind, "none");

    app.op(Op::CloseSettings)?;
    app.until("Settings closed", |view| {
        view.settings.dialog.is_none().then_some(())
    })?;
    app.op(Op::SetAccountNotifications { on: false })?;
    app.until("the refusal in a toast and the switch back on", |view| {
        (view.toast.kind == "notification-rules-not-changed" && view.settings.rules.account == "on")
            .then_some(())
    })?;
    Ok(())
}

#[test]
fn people_ignored_from_their_sheet_are_listed_on_privacy_and_stop_ignoring_waits_for_the_echo()
-> Outcome {
    let app = App::launch(Demo::new().with(USER_INFO, "ignored,slow").window(900, 760))?;
    app.select_room(RUST)?;
    app.op(Op::OpenUserInfo {
        user_id: MARCUS.to_owned(),
    })?;
    app.until("Marcus's sheet", |view| {
        (view.user_info.user_id.as_deref() == Some(MARCUS)).then_some(())
    })?;
    app.op(Op::IgnoreUser {
        user_id: MARCUS.to_owned(),
    })?;
    app.until("Marcus ignored from his sheet", |view| {
        (view.user_info.ignored && !view.user_info.ignore_busy).then_some(())
    })?;
    app.until_logged_where("Marcus's ignore written", IGNORE_LIST_CHANGES, |fields| {
        text(fields, "user_id") == Some(MARCUS) && text(fields, "change") == Some("Ignore")
    })?;
    app.op(Op::CloseUserInfo)?;

    open_settings(&app, Some("privacy"))?;
    app.until("the ignored people listed by their IDs", |view| {
        (view.settings.ignored.known
            && ignored(view)
                == [
                    (LEO, None, false),
                    (MARCUS, None, false),
                    (SPRINKLES, None, false),
                    (VERA, None, false),
                ])
        .then_some(())
    })?;
    app.until("their names", |view| {
        (ignored(view)
            == [
                (LEO, Some("Leo"), false),
                (MARCUS, Some("Marcus"), false),
                (SPRINKLES, None, false),
                (VERA, Some("Vera 🏳️‍⚧️"), false),
            ])
        .then_some(())
    })?;

    app.op(Op::StopIgnoring {
        user_id: LEO.to_owned(),
    })?;
    app.until("Leo busy until the echo", |view| {
        ignored(view)
            .contains(&(LEO, Some("Leo"), true))
            .then_some(())
    })?;
    app.until("Leo no longer ignored", |view| {
        (ignored(view)
            == [
                (MARCUS, Some("Marcus"), false),
                (SPRINKLES, None, false),
                (VERA, Some("Vera 🏳️‍⚧️"), false),
            ])
        .then_some(())
    })?;
    app.until_logged_where("Leo's stop written", IGNORE_LIST_CHANGES, |fields| {
        text(fields, "user_id") == Some(LEO) && text(fields, "change") == Some("Unignore")
    })?;
    Ok(())
}

#[test]
fn a_narrow_window_lists_the_pages_and_a_page_follows_the_rules_only_while_it_shows() -> Outcome {
    let app = App::launch(Demo::new().window(600, 760))?;
    open_settings(&app, None)?;
    dialog_where(&app, "the list of pages", |dialog| {
        dialog.listing && dialog.layout == STACKED
    })?;
    app.golden_of("list", DIALOG_CARD)?;

    show_page(&app, NOTIFICATIONS)?;
    dialog_where(&app, "Notifications alone", |dialog| {
        !dialog.listing && dialog.page == NOTIFICATIONS && dialog.layout == STACKED
    })?;
    rules_where(&app, "the rules followed", |rules| rules.known)?;
    app.until_labelled("Back to Settings")?;
    app.golden_of("page", DIALOG_CARD)?;

    app.op(Op::ShowSettingsList)?;
    dialog_where(&app, "back on the list", |dialog| dialog.listing)?;
    app.until_logged_where("the rules no longer followed", TASKS_LEFT, |fields| {
        text(fields, "group") == Some(RULES_FOLLOW)
    })?;
    Ok(())
}

#[test]
fn a_quick_reaction_placed_twice_swaps_slots_and_the_star_stays_with_its_slot() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    open_settings(&app, Some("reactions"))?;
    let start = values_where(&app, "the default quick reactions", |values| {
        values.quick_reactions == QUICK_REACTIONS
    })?;
    assert_eq!((start.one_click, start.skin_tone), (7, 0));

    app.op(Op::SetQuickReaction {
        slot: 0,
        key: FIRE.to_owned(),
    })?;
    values_where(&app, "fire in the first slot", |values| {
        values.quick_reactions.first().map(String::as_str) == Some(FIRE)
    })?;
    app.op(Op::SetOneClickReaction { slot: 0 })?;
    values_where(&app, "the star on the first slot", |values| {
        values.one_click == 0
    })?;
    app.op(Op::SetQuickReaction {
        slot: 3,
        key: FIRE.to_owned(),
    })?;
    let swapped = values_where(&app, "fire swapped into the fourth slot", |values| {
        values.quick_reactions == SWAPPED
    })?;
    assert_eq!(swapped.one_click, 0);
    assert_eq!(
        swapped.quick_reactions.first().map(String::as_str),
        Some(CRYING)
    );

    set(&app, "skin_tone", "3")?;
    values_where(&app, "a medium skin tone", |values| values.skin_tone == 3)?;
    app.golden_of("reactions", DIALOG_CARD)?;
    Ok(())
}

#[test]
fn hidden_joins_and_renames_leave_the_timeline_and_the_clock_turns_twenty_four_hour() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760).env("LC_TIME", "en_US.UTF-8"))?;
    app.select_room(RUST)?;
    let before = app.until_timeline("Rust's joins and rename", |timeline| {
        [JOIN_MARCUS, JOIN_KAI, RENAME_KAI]
            .iter()
            .all(|event_id| row(timeline, event_id).is_some())
            .then(|| timeline.clone())
    })?;
    assert!(stamps(&before).into_iter().all(on_a_twelve_hour_clock));

    open_settings(&app, Some("messages"))?;
    set(&app, "joins-and-leaves", "false")?;
    app.until_timeline("the joins gone, the rename kept", |timeline| {
        (row(timeline, JOIN_MARCUS).is_none()
            && row(timeline, JOIN_KAI).is_none()
            && row(timeline, RENAME_KAI).is_some())
        .then_some(())
    })?;
    set(&app, "profile-changes", "false")?;
    let after = app.until_timeline("the rename gone too", |timeline| {
        row(timeline, RENAME_KAI)
            .is_none()
            .then(|| timeline.clone())
    })?;
    let kept: Vec<&str> = before
        .rows
        .iter()
        .map(|row| row.event_id.as_str())
        .filter(|event_id| ![JOIN_MARCUS, JOIN_KAI, RENAME_KAI].contains(event_id))
        .collect();
    let left: Vec<&str> = after.rows.iter().map(|row| row.event_id.as_str()).collect();
    assert_eq!(left, kept);

    show_page(&app, "appearance")?;
    set(&app, "clock", "twenty-four-hour")?;
    app.until_timeline("every time on a 24-hour clock", |timeline| {
        let stamps = stamps(timeline);
        (!stamps.is_empty() && stamps.into_iter().all(on_a_twenty_four_hour_clock)).then_some(())
    })?;
    let values = app.view()?.settings.values;
    assert_eq!(
        (
            values.joins_and_leaves,
            values.profile_changes,
            values.clock.as_str()
        ),
        (false, false, "twenty-four-hour")
    );
    Ok(())
}

#[test]
fn about_comes_last_and_names_the_version_what_the_build_includes_and_the_licence() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    open_settings(&app, Some("about"))?;
    dialog_where(&app, "About", |dialog| {
        dialog.page == "about" && dialog.layout == SIDE_BY_SIDE
    })?;
    for words in [
        "Calls: Not in this build",
        "Video and audio player: Included",
        "Licence: AGPL-3.0-or-later",
        "Copy version info",
    ] {
        app.until_labelled(words)?;
    }
    let about = app.element("AboutPage")?;
    let versions = app
        .descendants(&about, "Text")?
        .into_iter()
        .filter_map(|text| text.label)
        .filter(|label| label.starts_with("Version "))
        .count();
    assert_eq!(versions, 1);
    assert!(app.labelled("Source code")?.is_empty());

    let mut pages: Vec<Element> = app
        .elements("ListItemArea")?
        .into_iter()
        .filter(|row| row.ids.iter().any(|id| id == "SettingsNavRow::touch"))
        .collect();
    pages.sort_by(|first, second| first.y.total_cmp(&second.y));
    let last: Vec<&str> = pages
        .iter()
        .rev()
        .take(3)
        .rev()
        .filter_map(|page| page.label.as_deref())
        .collect();
    assert_eq!(last, ["Account and sessions", "Encryption", "About"]);
    Ok(())
}

#[test]
fn typing_a_search_lists_the_matching_settings_and_enter_opens_one_tinted_and_focused() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    open_settings(&app, Some("appearance"))?;
    dialog_where(&app, "Appearance beside the categories", |dialog| {
        dialog.page == "appearance" && dialog.layout == SIDE_BY_SIDE
    })?;
    let field = search_field(&app)?;
    app.click_element(&field)?;
    app.type_text("dark")?;
    result(&app, "Theme", "Appearance")?;

    app.set_text(SEARCH, "keyword")?;
    let found = result(&app, "Keywords", "Notifications")?;
    app.key(DOWN)?;
    app.until_inspected("the result focused", |app| {
        Ok(shown_of(app, "FocusRing")?
            .iter()
            .any(|ring| ring.covers(&found))
            .then_some(()))
    })?;
    app.key(ENTER)?;
    dialog_where(&app, "the Notifications page", |dialog| {
        dialog.page == NOTIFICATIONS
    })?;
    app.until_inspected("the Keywords section tinted and focused", |app| {
        let rings = shown_of(app, "FocusRing")?;
        Ok(shown_of(app, "SoughtTint")?
            .iter()
            .any(|tint| rings.iter().any(|ring| ring.inside(tint)))
            .then_some(()))
    })?;

    app.key(ESCAPE)?;
    app.until_inspected("the search cleared", |app| {
        Ok(app
            .labelled("Keywords")?
            .iter()
            .all(|element| !element.shown())
            .then_some(()))
    })?;
    assert!(
        app.view()?
            .settings
            .dialog
            .is_some_and(|dialog| dialog.page == NOTIFICATIONS)
    );
    app.key(ESCAPE)?;
    app.until("Settings closed", |view| {
        view.settings.dialog.is_none().then_some(())
    })?;
    Ok(())
}

#[test]
fn a_search_for_the_wallet_finds_the_keyring_and_puts_the_keyboard_on_unlock() -> Outcome {
    let app = App::launch(Demo::new().with(KEYRING, "held").window(900, 760))?;
    app.op(Op::SetKeyring {
        state: "locked".to_owned(),
    })?;
    open_settings(&app, Some("appearance"))?;
    app.click_element(&search_field(&app)?)?;
    app.set_text(SEARCH, "wallet")?;
    result(&app, "Keyring", "Privacy and safety")?;
    app.key(DOWN)?;
    ringed(&app, "Keyring")?;
    app.key(ENTER)?;
    dialog_where(&app, "the Privacy and safety page", |dialog| {
        dialog.page == "privacy"
    })?;
    ringed(&app, "Unlock")
}
