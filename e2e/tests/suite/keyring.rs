use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, KEYRING, LOGIN};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::account::LifecycleDto;

const KDE_WALLET: &str = "KDE Wallet";
const KEEPASSXC: &str = "KeePassXC";
const GNOME_KEYRING: &str = "GNOME Keyring";
const HOMESERVER: &str = "demo.local";
const TRY_AGAIN: &str = "Try again";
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
const RESTORE_WAITS: &str = "so the saved session waits";
const SAVE_WAITS: &str = "so the newest session tokens wait until it opens";
const SAVED_LATER: &str = "persisted the session tokens after earlier failures";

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

fn signed_in(app: &App) -> Outcome {
    app.until("the chat", |view| {
        (view.lifecycle.step == "logged-in").then_some(())
    })
}

fn waits_for_the_keyring(app: &App) -> Outcome {
    app.until("the wait for the keyring", |view| {
        (view.lifecycle.activity == "opening-keyring").then_some(())
    })
}

fn said(lifecycle: &LifecycleDto) -> Vec<(&str, &str)> {
    lifecycle
        .messages
        .iter()
        .map(|message| (message.kind.as_str(), message.detail.as_str()))
        .collect()
}

fn paused(app: &App, kind: &str, detail: &str) -> Outcome {
    let pause = app.until("the paused start", |view| {
        (view.lifecycle.step == "restore-paused" && view.lifecycle.activity == "idle")
            .then(|| view.lifecycle.clone())
    })?;
    assert_eq!(said(&pause), [(kind, detail)]);
    Ok(())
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
    waits_for_the_keyring(app)?;
    app.until_labelled("Waiting for the keyring...")?;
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

fn answer_prompt(app: &App, accept: bool) -> Outcome {
    waits_for_the_keyring(app)?;
    app.until_logged("the keyring's prompt", PROMPT_OPENS)?;
    app.op(Op::AnswerKeyringPrompt { accept }).map(drop)
}

#[test]
fn a_dismissed_unlock_pauses_the_start_and_try_again_asks_once_more() -> Outcome {
    let app = launch("locked,held")?;
    answer_prompt(&app, false)?;
    paused(&app, "keyring-locked", KDE_WALLET)?;
    app.until_labelled("KDE Wallet is locked. Unlock it to continue.")?;
    app.click(TRY_AGAIN)?;
    answer_prompt(&app, true)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 2);
    assert!(!app.logged(OUT_OF_REACH));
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
    answer_prompt(&app, true)?;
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
    let toast = app.until("the message about it", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.detail.as_deref(), Some(""));
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    turn_keyring(&app, "open")?;
    app.until_logged("the save that waited", SAVED_LATER)?;
    assert_eq!(app.logged_times(SAVED), 1);
    Ok(())
}

#[test]
fn without_a_keyring_the_start_pauses_and_names_the_ones_that_work() -> Outcome {
    let app = launch("missing")?;
    paused(&app, "keyring-missing", "")?;
    app.until_labelled("No keyring is running. U2DM keeps your session and encryption keys in one. Start GNOME Keyring, KDE Wallet, or KeePassXC with Secret Service integration enabled.")?;
    turn_keyring(&app, "open")?;
    app.click(TRY_AGAIN)?;
    signed_in(&app)?;
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn a_paused_start_lets_no_login_through() -> Outcome {
    let app = launch("missing")?;
    paused(&app, "keyring-missing", "")?;
    app.op(Op::CheckServer {
        homeserver: HOMESERVER.to_owned(),
    })?;
    app.until_logged("the refused server check", COMMAND_REFUSED)?;
    paused(&app, "keyring-missing", "")
}

#[test]
fn a_default_keyring_is_created_only_when_you_ask_for_it() -> Outcome {
    let app = launch("no-default,gnome")?;
    paused(&app, "keyring-no-default", "")?;
    app.until_labelled("There is no default keyring. Create one to continue.")?;
    assert!(!app.logged(PROMPT_OPENS));
    app.click(TRY_AGAIN)?;
    signed_in(&app)?;
    assert_eq!(app.logged_times(PROMPT_OPENS), 1);
    Ok(())
}

#[test]
fn keepassxc_without_a_shared_database_is_never_asked_to_create_one() -> Outcome {
    let app = launch("no-default,keepassxc")?;
    paused(&app, "keyring-nothing-shared", KEEPASSXC)?;
    app.until_labelled("KeePassXC has no open database that shares its entries. Open one, then choose the group to share in its Secret Service Integration settings.")?;
    app.click(TRY_AGAIN)?;
    app.until_logged_times("the refusal of another try", RESTORE_WAITS, 2)?;
    paused(&app, "keyring-nothing-shared", KEEPASSXC)?;
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
}

#[test]
fn access_that_keepassxc_refuses_pauses_the_start() -> Outcome {
    let app = launch("access,keepassxc,dismissed")?;
    paused(&app, "keyring-access-needed", KEEPASSXC)?;
    app.until_labelled(
        "KeePassXC has not allowed U2DM to use its entries. Allow access to continue.",
    )?;
    Ok(())
}

#[test]
fn a_keyring_that_does_not_answer_pauses_the_start_with_the_reason() -> Outcome {
    let app = launch("unreadable")?;
    paused(
        &app,
        "keyring-unreadable",
        "the demo keyring does not answer",
    )?;
    assert!(!app.logged(PROMPT_OPENS));
    Ok(())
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
    answer_prompt(&app, true)?;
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
    answer_prompt(&app, false)?;
    let form = app.until("what the logout left", |view| {
        (view.lifecycle.step == "homeserver" && !view.lifecycle.messages.is_empty())
            .then(|| view.lifecycle.clone())
    })?;
    assert_eq!(said(&form), [("data-not-erased", "")]);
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
