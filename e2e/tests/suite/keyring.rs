use serde_json::{Value, json};
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, KEYRING, LOGIN};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::key::{CONTROL, ENTER, TAB};
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::{ClickKeyringNotification, ClickTray, ProbeCommand as Op};
use u2dm_probe::timeline::WindowDump;
use u2dm_probe::view::ToastDto;
use u2dm_probe::view::account::LifecycleDto;

const KDE_WALLET: &str = "KDE Wallet";
const GNOME_KEYRING: &str = "GNOME Keyring";
const HOMESERVER: &str = "demo.local";
const TRY_AGAIN: &str = "Try again";
const UNLOCK: &str = "Unlock";
const ALLOW_ACCESS: &str = "Allow access";
const CREATE_KEYRING: &str = "Create keyring...";
const LOCKED: &str = "KDE Wallet is locked. Unlock it to continue.";
const PROMPT_IS_OPEN: &str = "Waiting for KDE Wallet to be unlocked...";
const NONE_RUNNING: &str = "No keyring is running. U2DM keeps your session and encryption keys in one. Start GNOME Keyring, KDE Wallet, or KeePassXC with Secret Service integration enabled.";
const LOG_IN: &str = "Log in";
const CONTINUE_WITH_BROWSER: &str = "Continue with browser";
const CANCEL: &str = "Cancel";
const PROMPT_OPENS: &str = "so its prompt opens";
const PROMPT_STILL_OPEN: &str = "and its prompt is already open";
const UNLOCKED: &str = "demo: KDE Wallet is unlocked";
const OUT_OF_REACH: &str = "so an entry is out of reach";
const PASSWORD_SENT: &str = "demo: the homeserver checks the password";
const BROWSER_OPENS: &str = "demo mode: not opening a real browser";
const ALREADY_SAVED: &str = "the session tokens in hand are already saved";
const SAVED: &str = "demo: the keyring saved the session";
const COMMAND_REFUSED: &str = "rejecting command illegal in current phase";
const ASKED_IN_VAIN: &str = "after U2DM asked for it";
const ENTRY_UNREAD: &str = "the saved session cannot be read, preserving local data";
const SAVE_WAITS: &str = "so the newest session tokens wait until it opens";
const SAVED_LATER: &str = "persisted the session tokens after earlier failures";
const EVENT_HANDLED: &str = "handling app event";
const NOT_SAVED: &str = "TokensNotPersisted";
const LOCKED_AT_SAVE: &str =
    "KDE Wallet is locked, so your session is not saved. Unlock it in Settings to stay signed in.";
const UNUSABLE_AT_SAVE: &str = "The keyring cannot be used, so your session is not saved. Check it in Settings to stay signed in.";
const PRIVACY: &str = "privacy";
const KEYRING_SECTION: &str = "KeyringSection";
const ICON: &str = "IconDisplay";
const MENU: &str = "Menu";
const SETTINGS: &str = "Settings";
const SETTINGS_MARKED: &str = "Settings, your session is not saved";
const SAVED_LINE: &str = "Session and keys: Saved";
const NOT_SAVED_LINE: &str = "Session and keys: Not saved";
const OPEN_KWALLETMANAGER: &str = "Open KWalletManager";
const BROUGHT_BACK: &str = "bringing the window back";
const QUITTING: &str = "quitting";
const NOTICE_SHOWS: &str = "demo: a desktop notification shows";
const NOTICE_WITHDRAWN: &str = "demo: a desktop notification is withdrawn";
const NOT_SIGNED_IN: &str = "U2DM is not signed in";
const UNLOCK_TO_SIGN_IN: &str = "KDE Wallet is locked. Unlock it to sign in.";
const OFFERS_THE_KEYRING: &str = "[OpenKeyring]";
const OFFERS_NOTHING: &str = "[]";
const OPEN_KEYRING: &str = "open_keyring";

fn launch(keyring: &str) -> Result<App, Failure> {
    App::launch(Demo::new().with(KEYRING, keyring).window(900, 760))
}

fn launch_logged_out(login: &str, keyring: &str) -> Result<App, Failure> {
    App::launch(
        Demo::new()
            .with(LOGIN, login)
            .with(KEYRING, keyring)
            .window(900, 760),
    )
}

fn quiet(keyring: &str) -> Demo {
    Demo::new()
        .with(KEYRING, keyring)
        .window(900, 760)
        .in_background()
}

fn text<'a>(fields: &'a Value, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

fn notified(app: &App, body: &str, buttons: &str) -> Result<Value, Failure> {
    let notice = app.until_logged_where(
        &format!("a notification with {body:?}"),
        NOTICE_SHOWS,
        |n| text(n, "body") == Some(body),
    )?;
    assert_eq!(text(&notice, "summary"), Some(NOT_SIGNED_IN));
    assert_eq!(text(&notice, "buttons"), Some(buttons));
    Ok(notice)
}

fn click_notice(app: &App, action: Option<&str>) -> Outcome {
    app.op(Op::ClickKeyringNotification(ClickKeyringNotification {
        action: action.map(str::to_owned),
        ..ClickKeyringNotification::default()
    }))
    .map(drop)
}

fn click_tray(app: &App, action: &str) -> Outcome {
    app.op(Op::ClickTray(ClickTray {
        action: Some(action.to_owned()),
        ..ClickTray::default()
    }))
    .map(drop)
}

fn close_window(app: &App) -> Outcome {
    app.op(Op::CloseWindow)?;
    app.until_timeline("the window hidden", |timeline| {
        (!timeline.window.visible).then_some(())
    })
}

fn tray_says(app: &App, not_signed_in: bool) -> Result<WindowDump, Failure> {
    let what = if not_signed_in {
        "the tray icon saying that U2DM is not signed in"
    } else {
        "the tray icon back to the title"
    };
    app.until_timeline(what, |timeline| {
        ((timeline.window.tray.tooltip == NOT_SIGNED_IN) == not_signed_in)
            .then(|| timeline.window.clone())
    })
}

fn signed_in(app: &App) -> Outcome {
    app.until("the chat", |view| {
        (view.lifecycle.step == "logged-in").then_some(())
    })
}

fn waits(app: &App, keyring: &str) -> Outcome {
    app.until(
        &format!("the start waiting for a {keyring} keyring"),
        |view| {
            (view.lifecycle.step == "awaiting-keyring"
                && view.keyring.state == keyring
                && !view.keyring.asking)
                .then_some(())
        },
    )
}

fn said(lifecycle: &LifecycleDto) -> Vec<(&str, &str)> {
    lifecycle
        .messages
        .iter()
        .map(|message| (message.kind.as_str(), message.detail.as_str()))
        .collect()
}

fn login_form(app: &App) -> Result<LifecycleDto, Failure> {
    app.until("the login form", |view| {
        (view.lifecycle.step == "homeserver" && view.lifecycle.activity == "idle")
            .then(|| view.lifecycle.clone())
    })
}

fn credentials(app: &App) -> Outcome {
    login_form(app)?;
    app.op(Op::CheckServer {
        homeserver: HOMESERVER.to_owned(),
    })?;
    app.until("the credentials step", |view| {
        (view.lifecycle.step == "credentials" && view.lifecycle.activity == "idle").then_some(())
    })
}

fn submit(app: &App) -> Outcome {
    app.set_text("Username", "alex")?;
    app.set_text("Password", "correct horse")?;
    app.click(LOG_IN)
}

fn log_in(app: &App) -> Outcome {
    credentials(app)?;
    submit(app)
}

fn cancel_while_it_waits(app: &App) -> Outcome {
    log_in(app)?;
    app.until_labelled(PROMPT_IS_OPEN)?;
    app.click(CANCEL)?;
    let form = app.until("the credentials again", |view| {
        (view.lifecycle.step == "credentials" && view.lifecycle.activity == "idle")
            .then(|| view.lifecycle.clone())
    })?;
    assert!(form.messages.is_empty());
    Ok(())
}

fn refused(app: &App) -> Result<LifecycleDto, Failure> {
    app.until("the refused sign-in", |view| {
        (view.lifecycle.step == "credentials"
            && view.lifecycle.activity == "idle"
            && !view.lifecycle.messages.is_empty())
        .then(|| view.lifecycle.clone())
    })
}

fn turn_keyring(app: &App, state: &str) -> Outcome {
    app.op(Op::SetKeyring {
        state: state.to_owned(),
    })
    .map(drop)
}

fn answer_prompt(app: &App, nth: usize, accept: bool) -> Outcome {
    app.until_logged_times("the keyring's prompt", PROMPT_OPENS, nth)?;
    app.op(Op::AnswerKeyringPrompt { accept }).map(drop)
}

fn let_a_save_wait(app: &App, keyring: &str) -> Outcome {
    turn_keyring(app, keyring)?;
    app.op(Op::RefreshSession)?;
    app.until("a save that waits", |view| {
        view.keyring.unsaved.then_some(())
    })
}

fn toast(app: &App) -> Result<ToastDto, Failure> {
    app.until("the message about it", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })
}

fn everything_saved(app: &App) -> Outcome {
    app.until("the message and the mark taken back", |view| {
        (!view.keyring.unsaved && view.toast.kind == "none").then_some(())
    })
}

fn settings_open_at_the_group(app: &App) -> Outcome {
    app.until("Settings on Privacy and safety", |view| {
        view.settings
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.page == PRIVACY && !dialog.listing)
            .then_some(())
    })?;
    app.until_shown(KEYRING_SECTION).map(drop)
}

fn open_the_group(app: &App) -> Outcome {
    app.op(Op::OpenSettings {
        page: Some(PRIVACY.to_owned()),
    })?;
    app.until_shown(KEYRING_SECTION).map(drop)
}

fn row_has_icons(app: &App, label: &str, wanted: usize) -> Outcome {
    app.until_inspected(&format!("{wanted} icons on {label:?}"), |app| {
        let rows = app.labelled(label)?;
        let icons = app
            .elements(ICON)?
            .iter()
            .filter(|icon| icon.shown() && rows.iter().any(|row| icon.inside(row)))
            .count();
        Ok((icons == wanted).then_some(()))
    })
}

fn close_settings(app: &App) -> Outcome {
    app.op(Op::CloseSettings)?;
    app.until("Settings closed", |view| {
        view.settings.dialog.is_none().then_some(())
    })
}

#[test]
fn a_dismissed_unlock_leaves_the_start_waiting_and_unlock_asks_once_more() -> Outcome {
    let app = launch("locked,held")?;
    app.until_labelled(PROMPT_IS_OPEN)?;
    app.golden("prompt-open")?;
    answer_prompt(&app, 1, false)?;
    waits(&app, "locked")?;
    app.until_labelled(LOCKED)?;
    app.golden("locked")?;
    app.click(UNLOCK)?;
    answer_prompt(&app, 2, true)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 2);
    assert!(!app.logged(OUT_OF_REACH));
    Ok(())
}

#[test]
fn the_keyboard_reaches_unlock_after_a_dismissed_prompt() -> Outcome {
    let app = launch("locked,held")?;
    answer_prompt(&app, 1, false)?;
    waits(&app, "locked")?;
    app.key(TAB)?;
    app.key(ENTER)?;
    answer_prompt(&app, 2, true)?;
    signed_in(&app)
}

#[test]
fn a_start_that_waits_signs_in_by_itself_once_the_keyring_is_unlocked() -> Outcome {
    let app = launch("locked,dismissed")?;
    waits(&app, "locked")?;
    turn_keyring(&app, "open")?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    assert!(!app.logged(OUT_OF_REACH));
    Ok(())
}

#[test]
fn a_start_that_waits_with_its_window_closed_signs_in_without_opening_it() -> Outcome {
    let app = launch("locked,dismissed")?;
    waits(&app, "locked")?;
    assert_eq!(app.view()?.standby.without_window, "runs");
    close_window(&app)?;
    assert!(!tray_says(&app, true)?.tray.needs_attention);
    turn_keyring(&app, "open")?;
    signed_in(&app)?;
    assert!(!tray_says(&app, false)?.visible);
    Ok(())
}

#[test]
fn unlocking_at_the_start_signs_in_after_one_prompt() -> Outcome {
    let app = launch("locked")?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    assert!(!app.logged(OUT_OF_REACH));
    Ok(())
}

#[test]
fn a_locked_keyring_without_an_account_here_shows_the_login_form_and_asks_nothing() -> Outcome {
    let app = launch_logged_out("password", "locked")?;
    let form = login_form(&app)?;
    assert!(form.messages.is_empty());
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn without_an_account_here_the_login_form_waits_only_until_a_keyring_runs() -> Outcome {
    let app = launch_logged_out("password", "missing")?;
    waits(&app, "missing")?;
    app.until_labelled(NONE_RUNNING)?;
    assert_eq!(app.view()?.standby.without_window, "needs-window");
    turn_keyring(&app, "locked")?;
    let form = login_form(&app)?;
    assert!(form.messages.is_empty());
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn a_dismissed_unlock_at_log_in_sends_no_password() -> Outcome {
    let app = launch_logged_out("password", "locked,dismissed")?;
    log_in(&app)?;
    let form = refused(&app)?;
    assert_eq!(said(&form), [("keyring-locked-at-login", KDE_WALLET)]);
    app.until_labelled(
        "KDE Wallet is locked, so U2DM cannot save your session. Unlock it and log in again.",
    )?;
    assert!(!app.logged(PASSWORD_SENT));
    Ok(())
}

#[test]
fn unlocking_at_log_in_goes_on_to_sign_in() -> Outcome {
    let app = launch_logged_out("password", "locked")?;
    log_in(&app)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    app.until_logged("the password sent once the keyring opened", PASSWORD_SENT)?;
    Ok(())
}

#[test]
fn a_dismissed_unlock_never_opens_the_browser() -> Outcome {
    let app = launch_logged_out("oauth-ok", "locked,dismissed,unnamed")?;
    credentials(&app)?;
    app.click(CONTINUE_WITH_BROWSER)?;
    let form = refused(&app)?;
    assert_eq!(said(&form), [("keyring-locked-at-login", "")]);
    app.until_labelled(
        "The keyring is locked, so U2DM cannot save your session. Unlock it and log in again.",
    )?;
    assert!(!app.logged(BROWSER_OPENS));
    Ok(())
}

#[test]
fn cancel_ends_the_wait_for_the_keyring_and_gives_the_form_back() -> Outcome {
    let app = launch_logged_out("password", "locked,held")?;
    cancel_while_it_waits(&app)?;
    app.op(Op::AnswerKeyringPrompt { accept: true })?;
    app.until_logged("the answer that comes later", UNLOCKED)?;
    assert!(!app.logged(PASSWORD_SENT));
    Ok(())
}

#[test]
fn logging_in_again_waits_for_the_prompt_that_is_still_open() -> Outcome {
    let app = launch_logged_out("password", "locked,held")?;
    cancel_while_it_waits(&app)?;
    submit(&app)?;
    app.until_logged("the prompt from before", PROMPT_STILL_OPEN)?;
    answer_prompt(&app, 1, true)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    Ok(())
}

#[test]
fn saves_that_find_the_keyring_locked_ask_nothing_and_the_newest_goes_through_once_it_opens()
-> Outcome {
    let app = launch("locked")?;
    signed_in(&app)?;
    app.until_logged("the restored session left as it is", ALREADY_SAVED)?;
    assert!(!app.logged(SAVED));
    turn_keyring(&app, "locked")?;
    for refreshes in 1..=3 {
        app.op(Op::RefreshSession)?;
        app.until_logged_times("another save that waits", SAVE_WAITS, refreshes)?;
    }
    let toast = toast(&app)?;
    assert_eq!(toast.kind, "keyring-locked-at-save");
    assert_eq!(toast.detail.as_deref(), Some(KDE_WALLET));
    app.until_labelled(LOCKED_AT_SAVE)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    turn_keyring(&app, "open")?;
    app.until_logged("the save that waited", SAVED_LATER)?;
    assert_eq!(app.logged_times(SAVED), 1);
    everything_saved(&app)
}

#[test]
fn a_save_that_waits_is_said_once_until_its_reason_changes() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    let_a_save_wait(&app, "locked")?;
    toast(&app)?;
    app.op(Op::DismissToast)?;
    for refreshes in 2..=3 {
        app.op(Op::RefreshSession)?;
        app.until_logged_times("another save that waits", SAVE_WAITS, refreshes)?;
    }
    turn_keyring(&app, "missing")?;
    app.op(Op::RefreshSession)?;
    app.until_labelled(UNUSABLE_AT_SAVE)?;
    let reports = app
        .logged_fields(EVENT_HANDLED)
        .iter()
        .filter(|fields| fields.get("event").and_then(Value::as_str) == Some(NOT_SAVED))
        .count();
    assert_eq!(reports, 2);
    turn_keyring(&app, "open")?;
    everything_saved(&app)
}

#[test]
fn settings_name_the_keyring_and_open_the_application_that_manages_it() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    open_the_group(&app)?;
    app.until_labelled("Status: Unlocked")?;
    app.until_labelled("Kept by: KDE Wallet (kdewallet)")?;
    app.until_labelled(SAVED_LINE)?;
    app.golden_of("open", KEYRING_SECTION)?;
    app.click(OPEN_KWALLETMANAGER)?;
    app.until_logged("the application opened", "demo: KWalletManager would open")?;
    Ok(())
}

#[test]
fn settings_follow_the_keyring_and_offer_what_each_state_needs() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    open_the_group(&app)?;
    for (state, status, request) in [
        ("locked", "Status: Locked", UNLOCK),
        ("access", "Status: Access not allowed", ALLOW_ACCESS),
        ("missing", "Status: Not running", TRY_AGAIN),
        ("no-default", "Status: No default keyring", CREATE_KEYRING),
        ("unreadable", "Status: Could not be read", TRY_AGAIN),
    ] {
        turn_keyring(&app, state)?;
        app.until_labelled(status)?;
        app.until_labelled(request)?;
        app.until_labelled(SAVED_LINE)?;
    }
    turn_keyring(&app, "open")?;
    app.until_labelled("Status: Unlocked")?;
    assert!(app.labelled(TRY_AGAIN)?.is_empty());
    assert_eq!(app.view()?.toast.kind, "none");
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn a_keyring_that_stopped_is_explained_in_settings() -> Outcome {
    let app = launch("held,keepassxc")?;
    signed_in(&app)?;
    open_the_group(&app)?;
    turn_keyring(&app, "missing")?;
    app.until_labelled("Kept by: KeePassXC")?;
    app.until_labelled("No keyring is running. Your session and encryption keys are in KeePassXC. Start it with Secret Service integration enabled.")?;
    app.golden_of("stopped", KEYRING_SECTION)
}

#[test]
fn a_narrow_window_puts_the_two_keyring_buttons_under_each_other() -> Outcome {
    let app = App::launch(Demo::new().with(KEYRING, "held,gnome").window(360, 760))?;
    signed_in(&app)?;
    open_the_group(&app)?;
    turn_keyring(&app, "no-default")?;
    app.until_labelled("Kept by: GNOME Keyring")?;
    app.until_labelled("Open Passwords and Keys")?;
    app.golden_of("narrow", KEYRING_SECTION)
}

#[test]
fn settings_offer_no_application_when_none_that_manages_the_keyring_is_installed() -> Outcome {
    let app = launch("held,no-manager")?;
    signed_in(&app)?;
    turn_keyring(&app, "locked")?;
    open_the_group(&app)?;
    app.until_labelled(UNLOCK)?;
    assert!(app.labelled(OPEN_KWALLETMANAGER)?.is_empty());
    Ok(())
}

#[test]
fn a_waiting_save_marks_settings_which_open_at_the_keyring_until_it_is_unlocked() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    let_a_save_wait(&app, "locked")?;
    toast(&app)?;
    app.click(MENU)?;
    row_has_icons(&app, SETTINGS_MARKED, 2)?;
    app.click(SETTINGS_MARKED)?;
    settings_open_at_the_group(&app)?;
    app.until("the message left to Settings", |view| {
        (view.toast.kind == "none").then_some(())
    })?;
    app.until_labelled(NOT_SAVED_LINE)?;
    app.click(UNLOCK)?;
    app.until("the prompt open", |view| view.keyring.asking.then_some(()))?;
    answer_prompt(&app, 1, true)?;
    app.until_labelled(SAVED_LINE)?;
    everything_saved(&app)?;
    close_settings(&app)?;
    app.click(MENU)?;
    row_has_icons(&app, SETTINGS, 1)?;
    assert!(app.labelled(SETTINGS_MARKED)?.is_empty());
    Ok(())
}

#[test]
fn ctrl_comma_lands_on_unlock_while_a_save_waits() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    app.select_room(RUST)?;
    app.focus_composer()?;
    let_a_save_wait(&app, "locked")?;
    app.chord(&[CONTROL], ",")?;
    settings_open_at_the_group(&app)?;
    ringed(&app, UNLOCK)?;
    app.key(ENTER)?;
    answer_prompt(&app, 1, true)?;
    everything_saved(&app)
}

#[test]
fn a_save_that_waits_while_its_page_shows_is_said_there_alone() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    open_the_group(&app)?;
    let_a_save_wait(&app, "locked")?;
    app.until_labelled(NOT_SAVED_LINE)?;
    app.golden_of("not-saved", KEYRING_SECTION)?;
    close_settings(&app)?;
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn a_start_without_a_keyring_names_the_one_it_needs_and_follows_it_until_it_opens() -> Outcome {
    let app = launch("missing")?;
    waits(&app, "missing")?;
    app.until_labelled("No keyring is running. Your session and encryption keys are in KDE Wallet. Start it with Secret Service integration enabled.")?;
    app.golden("missing")?;
    turn_keyring(&app, "locked")?;
    waits(&app, "locked")?;
    app.until_labelled(LOCKED)?;
    app.until_labelled(UNLOCK)?;
    assert!(!app.logged(PROMPT_OPENS));
    turn_keyring(&app, "open")?;
    signed_in(&app)?;
    assert!(!app.logged(OUT_OF_REACH));
    Ok(())
}

#[test]
fn a_start_that_does_not_know_which_keyring_it_needs_names_the_ones_that_work() -> Outcome {
    let app = launch("missing,unnamed")?;
    waits(&app, "missing")?;
    app.until_labelled(NONE_RUNNING)?;
    app.click(TRY_AGAIN)?;
    app.until_logged("the answer to another try", ASKED_IN_VAIN)?;
    waits(&app, "missing")?;
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn a_start_that_waits_lets_no_login_through() -> Outcome {
    let app = launch("missing")?;
    waits(&app, "missing")?;
    app.op(Op::CheckServer {
        homeserver: HOMESERVER.to_owned(),
    })?;
    app.until_logged("the refused server check", COMMAND_REFUSED)?;
    waits(&app, "missing")
}

#[test]
fn a_default_keyring_is_created_only_when_you_ask_for_it() -> Outcome {
    let app = launch("no-default,gnome")?;
    waits(&app, "no-default")?;
    app.until_labelled("There is no default keyring. Create one to continue.")?;
    assert!(!app.logged(PROMPT_OPENS));
    app.click(CREATE_KEYRING)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    Ok(())
}

#[test]
fn keepassxc_without_a_shared_database_is_never_asked_to_create_one() -> Outcome {
    let app = launch("no-default,keepassxc")?;
    waits(&app, "nothing-shared")?;
    app.until_labelled("KeePassXC has no open database that shares its entries. Open one, then choose the group to share in its Secret Service Integration settings.")?;
    app.click(TRY_AGAIN)?;
    app.until_logged("the answer to another try", ASKED_IN_VAIN)?;
    waits(&app, "nothing-shared")?;
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn access_that_keepassxc_refuses_leaves_the_start_waiting_until_it_is_allowed() -> Outcome {
    let app = launch("access,keepassxc,held")?;
    app.until_labelled("Waiting for KeePassXC to allow access...")?;
    answer_prompt(&app, 1, false)?;
    waits(&app, "access-needed")?;
    app.until_labelled(
        "KeePassXC has not allowed U2DM to use its entries. Allow access to continue.",
    )?;
    app.click(ALLOW_ACCESS)?;
    answer_prompt(&app, 2, true)?;
    signed_in(&app)
}

#[test]
fn a_keyring_that_does_not_answer_says_why_and_the_start_goes_on_once_it_does() -> Outcome {
    let app = launch("unreadable")?;
    waits(&app, "unreadable")?;
    app.until_labelled(
        "Could not read the keyring. Try again. (the demo keyring does not answer)",
    )?;
    app.golden("unreadable")?;
    assert!(!app.logged(PROMPT_OPENS));
    turn_keyring(&app, "open")?;
    signed_in(&app)
}

#[test]
fn an_entry_that_cannot_be_read_pauses_the_start_until_you_try_again() -> Outcome {
    let app = launch("broken-entry")?;
    for tries in 1..=2 {
        app.until_logged_times("the entry that cannot be read", ENTRY_UNREAD, tries)?;
        let pause = app.until("the paused start", |view| {
            (view.lifecycle.step == "restore-paused" && view.lifecycle.activity == "idle")
                .then(|| view.lifecycle.clone())
        })?;
        assert_eq!(
            said(&pause),
            [("keyring-unreadable", "session-credentials: 2 entries match")]
        );
        app.click(TRY_AGAIN)?;
    }
    app.until_logged_times("the third look", ENTRY_UNREAD, 3)
}

#[test]
fn an_open_keyring_without_the_store_key_warns_before_a_login_replaces_the_store() -> Outcome {
    let app = launch("empty")?;
    let form = login_form(&app)?;
    assert_eq!(said(&form), [("store-key-missing", KDE_WALLET)]);
    app.until_labelled("KDE Wallet does not have the key to this device's encrypted history. If another keyring has it, restart U2DM with that keyring running. Logging in to the same account deletes the history.")?;
    Ok(())
}

#[test]
fn a_store_key_left_in_another_keyring_is_named_on_the_login_form() -> Outcome {
    let app = launch("elsewhere")?;
    let form = login_form(&app)?;
    assert_eq!(said(&form), [("store-key-elsewhere", GNOME_KEYRING)]);
    app.until_labelled("The key to this device's encrypted history is in GNOME Keyring, but another keyring is running. To keep the history, switch back and restart U2DM. Logging in to the same account deletes it.")?;
    Ok(())
}

#[test]
fn logging_out_unlocks_the_keyring_once_and_erases_what_it_keeps() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    turn_keyring(&app, "locked")?;
    app.op(Op::Logout)?;
    answer_prompt(&app, 1, true)?;
    let form = login_form(&app)?;
    assert!(form.messages.is_empty());
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    assert!(!app.logged(OUT_OF_REACH));
    Ok(())
}

#[test]
fn a_logout_whose_unlock_is_dismissed_goes_on_and_says_what_stays() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    turn_keyring(&app, "locked")?;
    app.op(Op::Logout)?;
    answer_prompt(&app, 1, false)?;
    let form = app.until("what the logout left", |view| {
        (view.lifecycle.step == "homeserver" && !view.lifecycle.messages.is_empty())
            .then(|| view.lifecycle.clone())
    })?;
    assert_eq!(said(&form), [("data-not-erased", "")]);
    assert_eq!(app.view()?.keyring.state, "locked");
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    Ok(())
}

#[test]
fn an_expired_session_never_asks_for_the_keyring() -> Outcome {
    let app = launch("held")?;
    signed_in(&app)?;
    turn_keyring(&app, "locked")?;
    app.op(Op::SessionExpired)?;
    let form = app.until("the end of the expired session", |view| {
        (view.lifecycle.step == "homeserver" && !view.lifecycle.messages.is_empty())
            .then(|| view.lifecycle.clone())
    })?;
    assert_eq!(
        said(&form),
        [("session-expired", ""), ("data-not-erased", "")]
    );
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn signing_in_again_asks_for_the_keyring_before_it_sends_the_password() -> Outcome {
    let app = launch("dismissed")?;
    signed_in(&app)?;
    turn_keyring(&app, "locked")?;
    app.op(Op::SoftLogout)?;
    app.until("the re-authentication screen", |view| {
        (view.lifecycle.step == "reauthenticate" && view.lifecycle.activity == "idle").then_some(())
    })?;
    app.set_text("Password", "correct horse")?;
    app.click("Sign in again")?;
    let form = app.until("the refused sign-in", |view| {
        (view.lifecycle.activity == "idle" && !view.lifecycle.messages.is_empty())
            .then(|| view.lifecycle.clone())
    })?;
    assert_eq!(form.step, "reauthenticate");
    assert_eq!(said(&form), [("keyring-locked", KDE_WALLET)]);
    turn_keyring(&app, "open")?;
    app.set_text("Password", "correct horse")?;
    app.click("Sign in again")?;
    signed_in(&app)
}

#[test]
fn a_start_at_login_asks_only_from_its_notification_and_signs_in_without_a_window() -> Outcome {
    let app = App::launch(quiet("locked,held"))?;
    waits(&app, "locked")?;
    notified(&app, UNLOCK_TO_SIGN_IN, OFFERS_THE_KEYRING)?;
    let window = tray_says(&app, true)?;
    assert!(window.tray.needs_attention && !window.visible);
    assert!(!app.logged(PROMPT_OPENS));
    click_notice(&app, Some(OPEN_KEYRING))?;
    answer_prompt(&app, 1, true)?;
    signed_in(&app)?;
    app.until_logged("the notification taken back", NOTICE_WITHDRAWN)?;
    assert!(!tray_says(&app, false)?.visible);
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    assert_eq!(app.logged_times(NOTICE_SHOWS), 1);
    Ok(())
}

#[test]
fn an_unlock_dismissed_at_login_leaves_the_tray_icon_asking_until_the_keyring_opens() -> Outcome {
    let app = App::launch(quiet("locked,held"))?;
    notified(&app, UNLOCK_TO_SIGN_IN, OFFERS_THE_KEYRING)?;
    click_notice(&app, Some(OPEN_KEYRING))?;
    answer_prompt(&app, 1, false)?;
    app.until("the reminder left to the icon", |view| {
        (view.keyring.reminder == "icon" && !view.keyring.asking).then_some(())
    })?;
    let window = tray_says(&app, true)?;
    assert!(window.tray.needs_attention && !window.visible);
    app.until_logged("the notification taken back", NOTICE_WITHDRAWN)?;
    turn_keyring(&app, "open")?;
    signed_in(&app)?;
    assert!(!tray_says(&app, false)?.visible);
    assert_eq!(app.logged_times(NOTICE_SHOWS), 1);
    Ok(())
}

#[test]
fn a_click_on_the_notification_opens_the_window_which_asks_once() -> Outcome {
    let app = App::launch(quiet("locked,held,unnamed"))?;
    notified(
        &app,
        "The keyring is locked. Unlock it to sign in.",
        OFFERS_THE_KEYRING,
    )?;
    click_notice(&app, None)?;
    app.until_logged("the window opened", BROUGHT_BACK)?;
    app.until_labelled("Waiting for the keyring to be unlocked...")?;
    app.until_logged("the notification taken back", NOTICE_WITHDRAWN)?;
    let window = tray_says(&app, true)?;
    assert!(window.visible && !window.tray.needs_attention);
    answer_prompt(&app, 1, false)?;
    waits(&app, "locked")?;
    close_window(&app)?;
    assert!(!tray_says(&app, true)?.tray.needs_attention);
    click_tray(&app, "open")?;
    app.until_labelled("The keyring is locked. Unlock it to continue.")?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    assert_eq!(app.logged_times(NOTICE_SHOWS), 1);
    Ok(())
}

#[test]
fn opening_u2dm_after_a_start_at_login_asks_before_anything_reminds_of_it() -> Outcome {
    let app = App::launch(quiet("locked,held"))?;
    waits(&app, "locked")?;
    assert!(!app.timeline()?.window.visible);
    assert!(!app.logged(PROMPT_OPENS));
    click_tray(&app, "open")?;
    app.until_labelled(PROMPT_IS_OPEN)?;
    answer_prompt(&app, 1, true)?;
    signed_in(&app)?;
    assert_eq!(app.view()?.keyring.reminder, "none");
    assert!(!app.logged(NOTICE_SHOWS));
    Ok(())
}

#[test]
fn a_notification_about_a_missing_keyring_offers_to_unlock_it_once_it_runs() -> Outcome {
    let app = App::launch(quiet("missing"))?;
    notified(
        &app,
        "No keyring is running. Your session and encryption keys are in KDE Wallet. Start it with Secret Service integration enabled.",
        OFFERS_NOTHING,
    )?;
    turn_keyring(&app, "locked")?;
    let next = notified(&app, UNLOCK_TO_SIGN_IN, OFFERS_THE_KEYRING)?;
    assert_eq!(next.get("replaces"), Some(&Value::Bool(true)));
    assert!(!app.logged(PROMPT_OPENS));
    turn_keyring(&app, "open")?;
    signed_in(&app)?;
    app.until_logged("the notification taken back", NOTICE_WITHDRAWN)?;
    Ok(())
}

#[test]
fn quitting_takes_the_notification_back() -> Outcome {
    let app = App::launch(quiet("no-default,gnome"))?;
    notified(
        &app,
        "There is no default keyring. Create one to sign in.",
        OFFERS_THE_KEYRING,
    )?;
    click_tray(&app, "quit")?;
    app.until_logged("U2DM quitting", QUITTING)?;
    app.until_logged("the notification taken back", NOTICE_WITHDRAWN)?;
    Ok(())
}

#[test]
fn a_start_at_login_that_opens_its_window_asks_and_notifies_nothing() -> Outcome {
    let app = App::launch(
        quiet("locked,held").settings(json!({ "background": { "keep_running": false } })),
    )?;
    app.until_labelled(LOCKED)?;
    let window = tray_says(&app, true)?;
    assert!(window.visible && !window.tray.needs_attention);
    assert!(!app.logged(PROMPT_OPENS));
    assert!(!app.logged(NOTICE_SHOWS));
    app.click(UNLOCK)?;
    answer_prompt(&app, 1, true)?;
    signed_in(&app)
}

#[test]
fn with_notifications_off_the_tray_icon_alone_reminds_of_the_keyring() -> Outcome {
    let app = App::launch(
        quiet("access,keepassxc").settings(json!({ "alerts": { "desktop_notifications": false } })),
    )?;
    let window = tray_says(&app, true)?;
    assert!(window.tray.needs_attention && !window.visible);
    assert!(!app.logged(NOTICE_SHOWS));
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}
