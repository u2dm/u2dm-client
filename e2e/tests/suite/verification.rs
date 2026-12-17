use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ENCRYPTION, LOGIN, LOGOUT, VERIFY};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::SARAH;

const ACCEPT: &str = "Accept";
const COMPARE_THE_EMOJI: &str =
    "Check that the same emoji appear in the same order on both devices.";
const THEY_MATCH: &str = "They match";
const USER_VERIFICATION: &str = "User verification";
const DEVICE_VERIFICATION: &str = "Device verification";

#[test]
fn a_restore_that_finds_another_signing_key_signs_the_device_out_and_the_form_says_both() -> Outcome
{
    let app = App::launch(Demo::new().with(LOGIN, "diverged").with(LOGOUT, "fails"))?;
    let form = app.until("the login form with its two notices", |view| {
        (view.lifecycle.step == "homeserver" && view.lifecycle.messages.len() == 2)
            .then(|| view.clone())
    })?;
    let messages: Vec<(&str, &str)> = form
        .lifecycle
        .messages
        .iter()
        .map(|message| (message.kind.as_str(), message.detail.as_str()))
        .collect();
    assert_eq!(
        messages,
        [
            ("identity-diverged", ""),
            ("device-left-behind", "DEMODEVICE")
        ]
    );
    assert!(form.directory.rooms.is_empty());
    app.until_labelled(
        "This session's encryption keys no longer match the ones on the server. Log in again to create a new session.",
    )?;
    app.until_labelled(
        "Your homeserver may still list session DEMODEVICE, which U2DM could not sign out. Remove it from the sessions list in another Matrix client.",
    )?;
    Ok(())
}

#[test]
fn your_other_session_asks_to_verify_this_one_and_they_match_ends_it_verified() -> Outcome {
    let app = App::launch(Demo::new().with(VERIFY, "self"))?;
    app.until_labelled(DEVICE_VERIFICATION)?;
    app.until_labelled(
        "Accept to compare a row of emoji with your other device and unlock your encrypted history.",
    )?;
    app.click(ACCEPT)?;
    app.until_labelled(COMPARE_THE_EMOJI)?;
    app.click(THEY_MATCH)?;
    app.until_labelled("Session verified")?;
    app.until_labelled("This session is now verified and can read encrypted messages.")?;
    app.click("Done")?;
    app.until_inspected("the dialog closed", |app| {
        Ok((!app
            .labelled(DEVICE_VERIFICATION)?
            .iter()
            .any(Element::shown))
        .then_some(()))
    })
}

#[test]
fn an_unverified_session_declines_a_persons_request_with_a_toast_and_no_dialog() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(VERIFY, "other")
            .with(ENCRYPTION, "unverified")
            .window(900, 760),
    )?;
    let toast = app.until("the refusal's toast", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.kind, "verification-refused-cannot-sign");
    assert_eq!(toast.detail.as_deref(), Some(SARAH));
    app.until_labelled(
        "Declined a verification request from @sarah:matrix.org: this session cannot verify people until it is verified itself.",
    )?;
    app.until_logged_where(
        "the request declined as the adapter would",
        "demo mode: declining the request as the adapter would",
        |fields| fields.get("refusal") == Some(&Value::from("CannotSign")),
    )?;
    assert!(!app.labelled(USER_VERIFICATION)?.iter().any(Element::shown));
    Ok(())
}

#[test]
fn a_person_answering_from_a_session_that_does_not_trust_their_identity_ends_on_only_their_session_was_checked()
-> Outcome {
    let app = App::launch(Demo::new().with(VERIFY, "session-only").window(900, 760))?;
    app.until_labelled(USER_VERIFICATION)?;
    app.until_labelled(
        "@sarah:matrix.org wants to verify this session. Accept to compare a row of emoji with them.",
    )?;
    app.click(ACCEPT)?;
    app.until_labelled(COMPARE_THE_EMOJI)?;
    app.click(THEY_MATCH)?;
    app.until_labelled("Only their session was checked")?;
    app.until_labelled(
        "@sarah:matrix.org answered from a session that does not trust their own identity, so their identity is not verified. Ask them to verify that session first, then verify them again.",
    )?;
    app.golden_of("session-only", "DialogCard")
}
