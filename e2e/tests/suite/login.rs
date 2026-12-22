use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ENCRYPTION, LOGIN};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, DESIGN};
use u2dm_probe::command::{ProbeCommand as Op, SendMessage};
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::account::LifecycleDto;

const HOMESERVER: &str = "demo.local";
const RESOLVED_HOMESERVER: &str = "https://demo.local";
const CONTINUE_WITH_BROWSER: &str = "Continue with browser";
const THIRD_STEP: &str = "Sign in, step 3 of 3";
const USE_ANOTHER_SESSION: &str = "Use another session";
const USE_YOUR_RECOVERY_KEY: &str = "Use your recovery key";
const RESET_YOUR_IDENTITY: &str = "Reset your identity";
const NOT_NOW: &str = "Not now";
const RECOVERY_KEY_FIELD: &str = "Recovery key or passphrase";
const RECOVERY_KEY: &str = "EsTk 7qXb 4Hsd N2Pw Lw3a mQ8R yZfJ 6uTe cHnV kB9o Xr5G wPq2";
const SESSION_STARTS: &str = "the session starts";
const LEAVING_THE_STEP: &str = "leaving the sign-in's confirmation step for the chat";
const UNDOING_THE_LOGIN: &str = "authentication superseded, undoing the login";
const SIGNED_THE_DEVICE_OUT: &str = "demo mode: the homeserver signed this device out";
const HELD: &str = "held until this session is verified";

fn oauth_offered(app: &App) -> Result<LifecycleDto, Failure> {
    app.until("the homeserver step", |view| {
        (view.lifecycle.step == "homeserver").then_some(())
    })?;
    app.op(Op::CheckServer {
        homeserver: HOMESERVER.to_owned(),
    })?;
    app.until("the credentials step", |view| {
        (view.lifecycle.step == "credentials" && view.lifecycle.activity == "idle")
            .then(|| view.lifecycle.clone())
    })
}

fn on_the_third_step(app: &App) -> Result<ViewDto, Failure> {
    oauth_offered(app)?;
    app.click(CONTINUE_WITH_BROWSER)?;
    app.until("the third step on an unverified session", |view| {
        (view.lifecycle.step == "confirm-identity"
            && view.encryption.standing == "unverified"
            && view.identity_alert.kind != "none")
            .then(|| view.clone())
    })
}

fn in_the_chat(app: &App, standing: &str) -> Result<ViewDto, Failure> {
    app.until(&format!("the chat on a session {standing}"), |view| {
        (view.lifecycle.step == "logged-in" && view.encryption.standing == standing)
            .then(|| view.clone())
    })
}

#[test]
fn an_oauth_sign_in_whose_session_is_verified_passes_the_third_step_by_itself() -> Outcome {
    let app = App::launch(Demo::new().with(LOGIN, "oauth-ok").window(900, 760))?;
    let offered = oauth_offered(&app)?;
    assert_eq!(offered.method, "oauth");
    assert_eq!(offered.resolved_homeserver, RESOLVED_HOMESERVER);
    app.click(CONTINUE_WITH_BROWSER)?;
    let chat = in_the_chat(&app, "verified")?;
    assert_eq!(chat.lifecycle.user_id, ALEX);
    assert_eq!(chat.lifecycle.method, "oauth");
    assert_eq!(chat.identity_alert.kind, "none");
    let started = app.until_logged("the signed-in session's start", SESSION_STARTS)?;
    assert_eq!(started.get("start"), Some(&Value::from("SignedIn")));
    assert_eq!(started.get("asking"), Some(&Value::from(true)));
    app.until_logged("the third step passed", LEAVING_THE_STEP)?;
    Ok(())
}

#[test]
fn cancelling_while_the_store_opens_undoes_the_login_and_signs_its_device_out() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "oauth-ok")
            .window(900, 760)
            .pace(1.0),
    )?;
    oauth_offered(&app)?;
    app.op(Op::LoginOauth)?;
    app.until("the store opening", |view| {
        (view.lifecycle.activity == "opening-store").then_some(())
    })?;
    app.op(Op::CancelSignIn)?;
    let back = app.until("the credentials step again", |view| {
        (view.lifecycle.step == "credentials" && view.lifecycle.activity == "idle")
            .then(|| view.clone())
    })?;
    assert!(back.lifecycle.messages.is_empty());
    assert_eq!(back.lifecycle.user_id, "");
    assert!(back.directory.rooms.is_empty());
    app.until_logged("the committed login undone", UNDOING_THE_LOGIN)?;
    app.until_logged("its device signed out", SIGNED_THE_DEVICE_OUT)?;
    assert!(!app.logged(LEAVING_THE_STEP));
    Ok(())
}

#[test]
fn an_unverified_fresh_sign_in_stops_on_confirm_your_identity_with_its_choices() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "oauth-ok")
            .with(ENCRYPTION, "unverified")
            .window(900, 760),
    )?;
    let step = on_the_third_step(&app)?;
    assert_eq!(step.identity_alert.kind, "session-unverified");
    assert!(step.encryption.verified_sessions);
    assert_eq!(step.encryption.recovery, "incomplete");
    app.until_labelled(THIRD_STEP)?;
    for choice in [
        USE_ANOTHER_SESSION,
        USE_YOUR_RECOVERY_KEY,
        RESET_YOUR_IDENTITY,
        NOT_NOW,
    ] {
        app.until_labelled(choice)?;
    }
    app.golden("confirm-identity")
}

#[test]
fn the_recovery_key_on_the_third_step_verifies_the_session_and_the_chat_opens_under_the_dialog()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "oauth-ok")
            .with(ENCRYPTION, "unverified")
            .window(900, 760),
    )?;
    on_the_third_step(&app)?;
    app.click(USE_YOUR_RECOVERY_KEY)?;
    app.until("the recovery key entry", |view| {
        (view.encryption.open && view.encryption.step.as_deref() == Some("entering-key"))
            .then_some(())
    })?;
    app.set_text(RECOVERY_KEY_FIELD, RECOVERY_KEY)?;
    app.click("Continue")?;
    let chat = app.until("the chat under the unlocked dialog", |view| {
        (view.lifecycle.step == "logged-in"
            && view.encryption.step.as_deref() == Some("unlocked")
            && view.encryption.standing == "verified"
            && view.identity_alert.kind == "none")
            .then(|| view.clone())
    })?;
    assert!(chat.encryption.open);
    assert_eq!(chat.encryption.recovery, "on");
    app.until_logged("the third step left", LEAVING_THE_STEP)?;
    app.until_labelled("Session verified")?;
    app.until_labelled(
        "Your recovery key verified this session and unlocked your encrypted history.",
    )?;
    Ok(())
}

#[test]
fn not_now_opens_the_chat_on_an_unverified_session_whose_sends_are_held() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "oauth-ok")
            .with(ENCRYPTION, "unverified")
            .window(900, 760),
    )?;
    on_the_third_step(&app)?;
    app.click(NOT_NOW)?;
    let chat = in_the_chat(&app, "unverified")?;
    assert_eq!(chat.identity_alert.kind, "session-unverified");
    app.until_logged("the third step left", LEAVING_THE_STEP)?;
    app.select_room(DESIGN)?;
    app.until_labelled("This session is not verified")?;
    app.op(Op::SendMessage(SendMessage {
        body: HELD.to_owned(),
        ..SendMessage::default()
    }))?;
    let unsent = app.until("the send held", |view| view.unsent.clone())?;
    assert_eq!(unsent.room_id, DESIGN);
    assert_eq!(unsent.body, HELD);
    Ok(())
}
