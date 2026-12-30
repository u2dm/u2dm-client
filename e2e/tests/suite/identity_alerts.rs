use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, IDENTITY};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    DESIGN, JORDAN, NADIA, SARAH, SARAH_DM, demo_data_naming, word_longer_than_a_line,
};
use u2dm_probe::command::{ProbeCommand as Op, SendMessage};
use u2dm_probe::view::account::IdentityAlertDto;

const HELD: &str = "held until you withdraw";
const SENT: &str = "sent once withdrawn";
const BANNER: &str = "IdentityBanner";
const BANNER_PARTS: [&str; 2] = ["Text", "LinkButton"];

fn identified(name: &str, user_id: &str) -> String {
    format!("\u{2068}\u{2068}{name}\u{2069} ({user_id})\u{2069}")
}

fn alert_about(app: &App, user_id: &str) -> Result<IdentityAlertDto, Failure> {
    app.until(&format!("the alert about {user_id}"), |view| {
        (view.identity_alert.user_id.as_deref() == Some(user_id) && !view.identity_alert.busy)
            .then(|| view.identity_alert.clone())
    })
}

fn answered(app: &App, what: &str, needle: &str, user_id: &str) -> Outcome {
    app.until_logged_where(what, needle, |fields| {
        fields.get("user_id") == Some(&Value::from(user_id))
    })
    .map(drop)
}

#[test]
fn your_own_reset_shows_first_then_each_members_reset_in_turn() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(IDENTITY, "reset,own-reset")
            .window(900, 760),
    )?;
    let own = app.until("your own reset", |view| {
        (view.identity_alert.kind != "none").then(|| view.identity_alert.clone())
    })?;
    assert_eq!(own.kind, "own-identity-reset");
    assert_eq!(own.user_id, None);
    app.select_room(DESIGN)?;
    app.until_labelled("Your identity was reset")?;
    app.click("Acknowledge that your identity was reset")?;
    app.until_logged(
        "your reset acknowledged",
        "demo: acknowledging the reset of your identity",
    )?;

    let jordan = alert_about(&app, JORDAN)?;
    assert_eq!(jordan.kind, "identity-reset");
    let jordan_named = identified("Jordan", JORDAN);
    assert_eq!(jordan.name.as_deref(), Some(jordan_named.as_str()));
    app.until_labelled(&format!(
        "The identity of {jordan_named} was reset. If you did not expect that, check with them. U2DM will not send encrypted messages here until you accept it."
    ))?;
    app.click(&format!("Accept the new identity of {jordan_named}"))?;
    answered(
        &app,
        "Jordan's identity accepted",
        "demo: accepting a new identity",
        JORDAN,
    )?;

    let nadia = alert_about(&app, NADIA)?;
    assert_eq!(nadia.kind, "identity-reset");
    app.until_labelled(&format!(
        "Accept the new identity of {}",
        identified("Nadia", NADIA)
    ))?;
    Ok(())
}

#[test]
fn a_lost_verification_holds_sends_until_withdrawn_and_the_sheet_says_no_longer_verified() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(IDENTITY, "verified-reset")
            .window(900, 760),
    )?;
    app.select_room(SARAH_DM)?;
    let lost = alert_about(&app, SARAH)?;
    assert_eq!(lost.kind, "no-longer-verified");
    app.until_labelled("Verification lost")?;

    app.op(Op::SendMessage(SendMessage {
        body: HELD.to_owned(),
        ..SendMessage::default()
    }))?;
    let held = app.until("the send held", |view| {
        view.unsent
            .clone()
            .map(|unsent| (unsent, view.toast.clone()))
    })?;
    assert_eq!(held.0.room_id, SARAH_DM);
    assert_eq!(held.0.body, HELD);
    assert_eq!(held.1.kind, "none");
    app.until_labelled("Put the unsent message back in the composer")?;
    app.until_logged_where(
        "the send held before the queue",
        "demo: an identity alert holds the encrypted send",
        |fields| fields.get("room_id") == Some(&Value::from(SARAH_DM)),
    )?;

    app.op(Op::OpenUserInfo {
        user_id: SARAH.to_owned(),
    })?;
    let sheet = app.until("Sarah's sheet", |view| {
        let sheet = &view.user_info;
        (sheet.open
            && sheet.status.as_deref() == Some("loaded")
            && sheet.user_id.as_deref() == Some(SARAH))
        .then(|| sheet.clone())
    })?;
    assert_eq!(sheet.identity, "no-longer-verified");
    app.op(Op::CloseUserInfo)?;

    app.click(&format!(
        "Withdraw your verification of {}",
        identified("Sarah Chen", SARAH)
    ))?;
    answered(
        &app,
        "the verification withdrawn",
        "demo: withdrawing a verification",
        SARAH,
    )?;
    app.until("the alert gone", |view| {
        (view.identity_alert.kind == "none").then_some(())
    })?;
    app.op(Op::SendMessage(SendMessage {
        body: SENT.to_owned(),
        ..SendMessage::default()
    }))?;
    app.until_timeline("the next send in the timeline", |timeline| {
        timeline
            .rows
            .iter()
            .any(|row| row.is_own && row.body == SENT)
            .then_some(())
    })
}

#[test]
fn a_long_name_wraps_in_the_alert_beside_a_button_in_reach() -> Outcome {
    let name = word_longer_than_a_line();
    let app = App::launch(
        Demo::new()
            .with(IDENTITY, "reset")
            .window(900, 760)
            .fixture(demo_data_naming(JORDAN, &name)?),
    )?;
    app.select_room(DESIGN)?;
    alert_about(&app, JORDAN)?;
    app.holding_inside(BANNER, &BANNER_PARTS)?;

    app.click(&format!(
        "Accept the new identity of {}",
        identified(&name, JORDAN)
    ))?;
    answered(
        &app,
        "the new identity accepted",
        "demo: accepting a new identity",
        JORDAN,
    )
}
