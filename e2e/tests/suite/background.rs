use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{LIVE, call_in, join};
use u2dm_e2e::demo::{BACKGROUND, CALLS, Demo, LOGIN, NOTIFY};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, MATRIX_HQ, PRIYA_DM, RUST};
use u2dm_probe::command::{ClickNotification, ClickTray, ProbeCommand as Op};
use u2dm_probe::timeline::WindowDump;
use u2dm_probe::view::settings::SettingsDialogDto;

const KEEPS_RUNNING: &str = "the window closed; U2DM keeps running";
const STARTS_CLOSED: &str = "starting without a window";
const BROUGHT_BACK: &str = "bringing the window back";
const NOTICE_SHOWS: &str = "demo: a desktop notification shows";
const TRAY_SHOWS: &str = "demo: the tray icon shows";
const TITLE: &str = "U2DM Matrix Client";
const NOTIFICATIONS: &str = "notifications";
const DIALOG_CARD: &str = "DialogCard";
const NOT_INSTALLED: &str = "U2DM is not installed as a desktop application, so it cannot start \
                             when you log in. Install its desktop entry, then try again.";
const NOT_ALLOWED: &str = "U2DM is not allowed to run in the background, so closing the window \
                           quits it. Allow it in the system settings, then restart U2DM.";

fn window_where(
    app: &App,
    what: &str,
    mut matches: impl FnMut(&WindowDump) -> bool,
) -> Result<WindowDump, Failure> {
    app.until_timeline(what, |timeline| {
        matches(&timeline.window).then(|| timeline.window.clone())
    })
}

fn noticed(app: &App, room_id: &str) -> Outcome {
    app.until_logged_where(&format!("a notice for {room_id}"), NOTICE_SHOWS, |fields| {
        fields.get("room_id").and_then(Value::as_str) == Some(room_id)
    })
    .map(drop)
}

fn notifications_page(app: &App) -> Result<SettingsDialogDto, Failure> {
    app.op(Op::OpenSettings {
        page: Some(NOTIFICATIONS.to_owned()),
    })?;
    app.until("the Notifications page beside its categories", |view| {
        view.settings
            .dialog
            .clone()
            .filter(|dialog| dialog.page == NOTIFICATIONS && dialog.layout == "side-by-side")
    })
}

#[test]
fn a_start_in_the_background_signs_in_without_a_window_and_the_tray_icon_opens_it() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760).in_background())?;
    app.until_logged("the start without a window", STARTS_CLOSED)?;
    app.until("the session running", |view| {
        (view.lifecycle.step == "logged-in" && view.standby.without_window == "runs").then_some(())
    })?;
    assert!(!app.timeline()?.window.visible);
    app.op(Op::ClickTray(ClickTray::default()))?;
    window_where(&app, "the window opened", |window| window.visible)?;
    Ok(())
}

#[test]
fn a_start_in_the_background_without_an_account_opens_the_login_form() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "password")
            .window(900, 760)
            .in_background(),
    )?;
    app.until_logged("the start without a window", STARTS_CLOSED)?;
    window_where(&app, "the window opened by itself", |window| window.visible)?;
    app.until("the login form", |view| {
        (view.lifecycle.step == "homeserver" && view.lifecycle.activity == "idle").then_some(())
    })
}

#[test]
fn closing_the_window_keeps_running_and_a_notice_brings_it_back_on_its_room() -> Outcome {
    let app = App::launch(Demo::new().with(NOTIFY, "dm,mention").window(900, 760))?;
    app.op(Op::WindowFocus { focused: false })?;
    app.select_room(RUST)?;
    assert_eq!(app.view()?.standby.without_window, "runs");
    app.op(Op::CloseWindow)?;
    window_where(&app, "the window hidden", |window| !window.visible)?;
    app.until_logged("U2DM running on", KEEPS_RUNNING)?;

    noticed(&app, PRIYA_DM)?;
    noticed(&app, MATRIX_HQ)?;
    let view = app.until("both notices standing", |view| {
        (view.notifications.len() == 2).then(|| view.clone())
    })?;
    assert_eq!(view.standby.without_window, "runs");
    assert!(!app.timeline()?.window.visible);

    app.op(Op::ClickNotification(ClickNotification {
        room_id: PRIYA_DM.to_owned(),
        ..ClickNotification::default()
    }))?;
    app.until_logged("the window brought back", BROUGHT_BACK)?;
    app.until_timeline("the window back on Priya's chat", |timeline| {
        (timeline.window.visible && timeline.selected_room_id == PRIYA_DM).then_some(())
    })?;
    Ok(())
}

#[test]
fn closing_the_window_during_a_call_moves_the_call_to_its_own_window() -> Outcome {
    let app = App::launch(Demo::new().with(CALLS, "active,cameras").window(900, 760))?;
    join(&app, DESIGN)?;
    app.op(Op::CloseWindow)?;
    app.until_logged("the call moved", "the call moved to its own window")?;
    app.until_timeline("the main window hidden, the call in its own", |timeline| {
        (!timeline.window.visible && timeline.call.window).then_some(())
    })?;
    call_in(&app, DESIGN, LIVE)?;
    assert_eq!(app.view()?.standby.without_window, "runs");
    Ok(())
}

#[test]
fn start_when_you_log_in_goes_back_with_its_reason_when_no_desktop_entry_is_installed() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(BACKGROUND, "not-installed,slow")
            .window(900, 760),
    )?;
    notifications_page(&app)?;
    app.op(Op::SetSetting {
        name: "start-at-login".to_owned(),
        value: "true".to_owned(),
    })?;
    app.until("Start when you log in turned on", |view| {
        view.settings.values.start_at_login.then_some(())
    })?;
    let dialog = app.until("the switch back off with its reason", |view| {
        view.settings.dialog.clone().filter(|dialog| {
            !view.settings.values.start_at_login
                && dialog.start_problem == "start-at-login-not-installed"
        })
    })?;
    assert_eq!(dialog.page, NOTIFICATIONS);
    app.until_labelled(NOT_INSTALLED)?;
    app.golden_of("not-installed", DIALOG_CARD)?;
    Ok(())
}

#[test]
fn a_sandbox_that_refuses_the_background_says_so_and_closing_would_quit() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(BACKGROUND, "sandboxed,denied")
            .window(900, 760),
    )?;
    notifications_page(&app)?;
    let standby = app.until("the refusal settled", |view| {
        view.standby.denied.then(|| view.standby.clone())
    })?;
    assert_eq!(standby.without_window, "quits");
    app.until_labelled(NOT_ALLOWED)?;
    app.golden_of("not-allowed", DIALOG_CARD)?;
    Ok(())
}

#[test]
fn the_tray_icon_needs_attention_while_the_window_is_closed_and_open_brings_it_back() -> Outcome {
    let app = App::launch(Demo::new().with(NOTIFY, "group").window(900, 760))?;
    app.op(Op::WindowFocus { focused: false })?;
    app.select_room(DESIGN)?;
    let first = app.until_logged("the tray icon up", TRAY_SHOWS)?;
    assert_eq!(first.get("status").and_then(Value::as_str), Some("Active"));

    app.op(Op::CloseWindow)?;
    window_where(&app, "the window hidden", |window| !window.visible)?;
    noticed(&app, RUST)?;
    app.until_timeline(
        "the tray icon needing attention with the count",
        |timeline| {
            let view = app.view().ok()?;
            let tray = &timeline.window.tray;
            (tray.needs_attention
                && !timeline.window.visible
                && tray.tooltip == format!("({}) {TITLE}", view.directory.attention))
            .then_some(())
        },
    )?;
    app.until_logged_where("the tray asking for attention", TRAY_SHOWS, |fields| {
        fields.get("status").and_then(Value::as_str) == Some("NeedsAttention")
    })?;

    app.op(Op::ClickTray(ClickTray {
        action: Some("open".to_owned()),
        ..ClickTray::default()
    }))?;
    app.until_logged("the window brought back", BROUGHT_BACK)?;
    let back = window_where(&app, "the window back and the icon calm", |window| {
        window.visible && !window.tray.needs_attention
    })?;
    assert!(back.tray.shown);
    Ok(())
}
