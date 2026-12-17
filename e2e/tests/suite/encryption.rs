use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ACCOUNT, Demo, ENCRYPTION};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::DESIGN;
use u2dm_probe::command::{ProbeCommand as Op, SendMessage};
use u2dm_probe::view::account::EncryptionDto;

const RECOVERY_KEY_FIELD: &str = "Recovery key or passphrase";
const RECOVERY_KEY: &str = "EsTk 7qXb 4Hsd N2Pw Lw3a mQ8R yZfJ 6uTe cHnV kB9o Xr5G wPq2";
const CREATED_KEY: &str = "EsUa 9PcV Mz4H wT2b Rk7Q nL5d Gx8J hY3s Bf6W qN1c Td4K mZ8v";
const PASSWORD_FIELD: &str = "Account password";
const PASSWORD: &str = "demo password";
const PASSPHRASE: &str = "correct horse";
const USE_ANOTHER_SESSION: &str = "Use another session";
const USE_YOUR_RECOVERY_KEY: &str = "Use your recovery key";
const COMPARE_THE_EMOJI: &str =
    "Check that the same emoji appear in the same order on both devices.";
const ASKS_FOR_AUTHENTICATION: &str = "the homeserver asks for authentication";
const HELD: &str = "held until this session is verified";

fn dialog_at(app: &App, step: &str) -> Result<EncryptionDto, Failure> {
    dialog_where(app, step, |_| true)
}

fn dialog_where(
    app: &App,
    step: &str,
    followed: impl Fn(&EncryptionDto) -> bool,
) -> Result<EncryptionDto, Failure> {
    app.until(&format!("the encryption dialog's {step} step"), |view| {
        let encryption = &view.encryption;
        (encryption.open
            && encryption.step.as_deref() == Some(step)
            && encryption.activity.as_deref() == Some("none")
            && followed(encryption))
        .then(|| encryption.clone())
    })
}

fn alert_gone(app: &App) -> Outcome {
    app.until("the session's alert gone", |view| {
        (view.identity_alert.kind == "none").then_some(())
    })
}

fn dialog_error(app: &App) -> Result<String, Failure> {
    app.until("the dialog's error", |view| {
        view.encryption
            .error
            .as_ref()
            .filter(|error| error.kind != "none")
            .map(|error| error.kind.clone())
    })
}

fn password_error(app: &App) -> Result<String, Failure> {
    app.until("the password refused", |view| {
        view.encryption
            .auth
            .as_ref()
            .filter(|auth| {
                auth.error.kind != "none" && view.encryption.activity.as_deref() == Some("none")
            })
            .map(|auth| auth.error.kind.clone())
    })
}

fn answer_password(app: &App, password: &str) -> Outcome {
    app.set_text(PASSWORD_FIELD, password)?;
    app.click("Continue")
}

fn standing(app: &App, standing: &str) -> Result<EncryptionDto, Failure> {
    app.until(&format!("the session {standing}"), |view| {
        (view.lifecycle.step == "logged-in" && view.encryption.standing == standing)
            .then(|| view.encryption.clone())
    })
}

fn not_shown(app: &App, label: &str) -> Result<bool, Failure> {
    Ok(!app.labelled(label)?.iter().any(Element::shown))
}

#[test]
fn an_unverified_session_holds_its_sends_until_another_session_verifies_it() -> Outcome {
    let app = App::launch(Demo::new().with(ENCRYPTION, "unverified").window(900, 760))?;
    app.select_room(DESIGN)?;
    let unverified = app.until("the session's alert", |view| {
        (view.identity_alert.kind == "session-unverified").then(|| view.encryption.clone())
    })?;
    assert_eq!(unverified.standing, "unverified");
    assert!(unverified.verified_sessions);
    assert_eq!(unverified.attention, "session");
    app.op(Op::SendMessage(SendMessage {
        body: HELD.to_owned(),
        ..SendMessage::default()
    }))?;
    let held = app.until("the send held", |view| view.unsent.clone())?;
    assert_eq!(held.room_id, DESIGN);
    assert_eq!(held.body, HELD);

    app.until_labelled("This session is not verified")?;
    app.click("Verify this session")?;
    dialog_at(&app, "overview")?;
    app.click(USE_ANOTHER_SESSION)?;
    app.until_logged(
        "the request to the other sessions",
        "demo: asked the account's other sessions to verify this one",
    )?;
    app.until_labelled(
        "Open one of your other sessions and accept the request there. Then compare the emoji it shows with the ones that appear here.",
    )?;
    app.until_labelled(COMPARE_THE_EMOJI)?;
    app.click("They match")?;
    let verified = app.until("the session verified", |view| {
        (view.encryption.standing == "verified" && view.identity_alert.kind == "none")
            .then(|| view.clone())
    })?;
    assert!(!verified.encryption.open);
    app.until_labelled("This session is now verified and can read encrypted messages.")?;
    app.click("Done")?;
    let after = app.view()?;
    assert_eq!(
        after.unsent.map(|unsent| unsent.body),
        Some(HELD.to_owned())
    );
    Ok(())
}

#[test]
fn a_wrong_recovery_key_is_refused_in_place_and_the_right_one_verifies_the_session() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "unverified,no-sessions,slow")
            .window(900, 760),
    )?;
    standing(&app, "unverified")?;
    app.op(Op::OpenEncryption)?;
    let overview = dialog_at(&app, "overview")?;
    assert!(!overview.verified_sessions);
    assert_eq!(overview.recovery, "incomplete");
    app.until_labelled(USE_YOUR_RECOVERY_KEY)?;
    assert!(not_shown(&app, USE_ANOTHER_SESSION)?);
    app.click(USE_YOUR_RECOVERY_KEY)?;
    dialog_at(&app, "entering-key")?;

    app.set_text(RECOVERY_KEY_FIELD, "not my key")?;
    app.click("Continue")?;
    app.until("the key being tried", |view| {
        (view.encryption.activity.as_deref() == Some("unlocking")).then_some(())
    })?;
    assert_eq!(dialog_error(&app)?, "recovery-key-wrong");
    let refused = app.view()?.encryption;
    assert_eq!(refused.step.as_deref(), Some("entering-key"));
    assert_eq!(refused.standing, "unverified");
    app.until_labelled("Incorrect recovery key or passphrase.")?;
    app.until_logged(
        "the wrong key tried",
        "demo: the recovery key does not open the secret storage",
    )?;

    app.set_text(RECOVERY_KEY_FIELD, RECOVERY_KEY)?;
    app.click("Continue")?;
    let unlocked = dialog_where(&app, "unlocked", |encryption| {
        encryption.standing == "verified"
    })?;
    assert_eq!(unlocked.recovery, "on");
    alert_gone(&app)?;
    app.until_labelled("Session verified")?;
    Ok(())
}

#[test]
fn a_new_account_creates_its_identity_and_recovery_turns_key_storage_on_and_shows_the_key()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "new-account,key-storage-off")
            .window(900, 760),
    )?;
    let created = standing(&app, "verified")?;
    assert_eq!(created.recovery, "off");
    assert_eq!(created.key_storage, "turned-off");
    assert_eq!(created.attention, "none");
    app.until_logged(
        "the identity created",
        "demo: created the account's cross-signing identity",
    )?;

    app.op(Op::OpenEncryption)?;
    app.until_labelled(
        "Key storage is turned off for your account, so your message keys are not backed up. Setting up recovery turns it back on.",
    )?;
    app.click("Turn on key storage and set up recovery")?;
    let shown = dialog_where(&app, "showing-key", |encryption| {
        encryption.recovery == "on"
    })?;
    assert_eq!(shown.recovery_key.as_deref(), Some(CREATED_KEY));
    assert_eq!(shown.key_storage, "allowed");
    app.until_labelled(&format!("Your recovery key: {CREATED_KEY}"))?;
    app.golden_of("recovery-key", "DialogCard")?;

    app.click("I saved it")?;
    let saved = dialog_at(&app, "overview")?;
    assert_eq!(saved.recovery_key, None);
    Ok(())
}

#[test]
fn a_refused_first_upload_asks_for_the_password_on_continue_and_a_wrong_one_is_refused_in_place()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "setup-refused")
            .window(900, 760),
    )?;
    let refused = app.until("the refused setup", |view| {
        (view.encryption.standing == "setup-refused"
            && view.identity_alert.kind == "encryption-not-set-up")
            .then(|| view.encryption.clone())
    })?;
    assert_eq!(refused.attention, "session");
    app.select_room(DESIGN)?;
    app.click("Show why encryption is not set up")?;
    dialog_at(&app, "overview")?;
    app.until_labelled(
        "Your homeserver requires authentication before U2DM can set up cross-signing.",
    )?;
    app.click("Continue")?;
    let asked = dialog_at(&app, "authenticating-setup")?;
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("password".to_owned())
    );
    app.until_labelled("Your homeserver requires authentication to set up cross-signing.")?;

    answer_password(&app, "not it")?;
    assert_eq!(password_error(&app)?, "auth-password-wrong");
    app.until_labelled("Incorrect password.")?;
    app.until_logged_where("a password sent", ASKS_FOR_AUTHENTICATION, |fields| {
        fields.get("sent") == Some(&Value::from("Password"))
    })?;

    answer_password(&app, PASSWORD)?;
    let encryption = dialog_where(&app, "overview", |encryption| {
        encryption.standing == "verified"
    })?;
    alert_gone(&app)?;
    assert_eq!(encryption.auth, None);
    assert_eq!(encryption.recovery, "off");
    assert_eq!(encryption.attention, "set-up-recovery");
    Ok(())
}

#[test]
fn a_verified_session_missing_recovery_secrets_asks_for_the_key_in_settings_and_the_drawer()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "recovery-incomplete")
            .window(900, 760),
    )?;
    let cue = app.until("the recovery cue", |view| {
        (view.lifecycle.step == "logged-in" && view.encryption.attention != "none")
            .then(|| view.clone())
    })?;
    assert_eq!(cue.encryption.attention, "enter-recovery-key");
    assert_eq!(cue.encryption.standing, "verified");
    assert_eq!(cue.encryption.recovery, "incomplete");
    assert_eq!(cue.identity_alert.kind, "none");
    let cued = "Encryption, enter your recovery key";

    app.op(Op::OpenSettings { page: None })?;
    app.until_labelled(cued)?;
    app.op(Op::CloseSettings)?;
    app.until_inspected("Settings closed", |app| {
        Ok(not_shown(app, cued)?.then_some(()))
    })?;
    app.click("Menu")?;
    app.until_labelled(cued)?;
    app.click(cued)?;
    dialog_at(&app, "overview")?;
    app.until_labelled(
        "Some of your keys are missing from this session. Enter your recovery key to restore them.",
    )?;
    app.click(USE_YOUR_RECOVERY_KEY)?;
    dialog_at(&app, "entering-key")?;
    app.set_text(RECOVERY_KEY_FIELD, PASSPHRASE)?;
    app.click("Continue")?;
    let unlocked = dialog_where(&app, "unlocked", |encryption| encryption.recovery == "on")?;
    assert_eq!(unlocked.attention, "none");
    Ok(())
}

#[test]
fn with_nothing_to_vouch_for_the_session_a_reset_asks_for_the_password_and_leaves_recovery_off()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "unverified,no-sessions,no-recovery")
            .window(900, 760),
    )?;
    let stuck = standing(&app, "unverified")?;
    assert!(!stuck.verified_sessions);
    assert_eq!(stuck.recovery, "off");
    app.op(Op::OpenEncryption)?;
    app.until_labelled(
        "You have no other verified session and no recovery key. You can reset your identity, but messages encrypted before the reset will stay unreadable.",
    )?;
    app.click("Reset your identity")?;
    dialog_at(&app, "confirming-reset")?;
    app.until_labelled("Reset your identity?")?;
    app.click("Reset")?;
    let asked = dialog_at(&app, "authenticating-reset")?;
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("password".to_owned())
    );
    app.until_labelled("Your homeserver requires authentication to publish your new identity.")?;

    answer_password(&app, PASSWORD)?;
    let reset = dialog_where(&app, "identity-reset", |encryption| {
        encryption.standing == "verified"
    })?;
    assert_eq!(reset.recovery, "off");
    assert_eq!(reset.attention, "set-up-recovery");
    alert_gone(&app)?;
    app.until_labelled(
        "Your other sessions are not verified with your new identity yet. Verify the ones you still use from Account and sessions.",
    )?;
    app.until_logged("the reset", "reset the account's cryptographic identity")?;
    Ok(())
}

#[test]
fn on_an_oauth_homeserver_a_reset_is_approved_in_the_browser_and_continue_publishes_it() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(ENCRYPTION, "unverified,no-sessions,no-recovery")
            .with(ACCOUNT, "oauth")
            .window(900, 760),
    )?;
    standing(&app, "unverified")?;
    app.op(Op::OpenEncryption)?;
    app.op(Op::StartIdentityReset)?;
    app.op(Op::ResetIdentity)?;
    let asked = dialog_at(&app, "authenticating-reset")?;
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("approve".to_owned())
    );
    app.until_logged_where(
        "the approval page opened",
        "demo mode: not opening a real browser",
        |fields| {
            fields.get("url")
                == Some(&Value::from(
                    "https://account.matrix.org/account/?action=org.matrix.cross_signing_reset",
                ))
        },
    )?;
    app.until_labelled("Approve it in your browser")?;
    app.until_labelled(
        "Approve the request on the page that opened in your browser, then continue.",
    )?;
    app.click("Continue")?;
    let reset = dialog_where(&app, "identity-reset", |encryption| {
        encryption.standing == "verified"
    })?;
    assert_eq!(reset.recovery, "off");
    Ok(())
}

#[test]
fn room_keys_export_to_a_passphrase_file_and_import_back_with_the_right_passphrase() -> Outcome {
    let app = App::launch(Demo::new().with(ENCRYPTION, "slow").window(900, 760))?;
    standing(&app, "verified")?;
    app.op(Op::OpenEncryption)?;
    app.click("Export room keys")?;
    let exporting = dialog_at(&app, "exporting-keys")?;
    assert_eq!(exporting.key_file.as_deref(), Some("u2dm-room-keys.txt"));
    app.until_labelled(
        "Protect u2dm-room-keys.txt with a passphrase. You need it to import the keys again.",
    )?;
    app.set_text("Passphrase", PASSPHRASE)?;
    app.set_text("Repeat the passphrase", PASSPHRASE)?;
    app.click("Export")?;
    let exported = dialog_at(&app, "keys-exported")?;
    assert_eq!(exported.keys_exported, Some(42));
    app.until_labelled("Exported 42 room keys.")?;
    app.click("Done")?;

    app.click("Import room keys")?;
    let importing = dialog_at(&app, "importing-keys")?;
    assert_eq!(importing.key_file.as_deref(), Some("demo-room-keys.txt"));
    app.set_text("Passphrase", "wrong horse")?;
    app.click("Import")?;
    assert_eq!(dialog_error(&app)?, "key-passphrase-wrong");
    app.until_labelled("Incorrect passphrase for this file.")?;
    app.set_text("Passphrase", PASSPHRASE)?;
    app.click("Import")?;
    let imported = dialog_at(&app, "keys-imported")?;
    assert_eq!(imported.keys_imported, Some((12, 15)));
    app.until_labelled(
        "Imported 12 of the 15 room keys in the file. This session already had the others.",
    )?;
    Ok(())
}
