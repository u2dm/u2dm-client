use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, LOGOUT};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::account::LifecycleDto;

const LEFT_BEHIND: &str = "Your homeserver may still list session DEMODEVICE, which U2DM could not sign out. Remove it from the sessions list in another Matrix client.";
const NOT_CONFIRMED: &str = "demo mode: the homeserver did not confirm the logout";
const SIGNED_OUT: &str = "demo mode: the homeserver signed this device out";

fn logged_out_slowly(app: &App) -> Result<LifecycleDto, Failure> {
    app.until("the chat", |view| {
        (view.lifecycle.step == "logged-in" && !view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::Logout)?;
    let signing_out = app.until("signing out", |view| {
        (view.lifecycle.activity == "signing-out").then(|| view.lifecycle.clone())
    })?;
    assert_eq!(signing_out.step, "homeserver");
    app.until("the login form", |view| {
        (view.lifecycle.step == "homeserver" && view.lifecycle.activity == "idle")
            .then(|| view.lifecycle.clone())
    })
}

fn messages(lifecycle: &LifecycleDto) -> Vec<(&str, &str)> {
    lifecycle
        .messages
        .iter()
        .map(|message| (message.kind.as_str(), message.detail.as_str()))
        .collect()
}

#[test]
fn a_logout_the_homeserver_never_confirms_names_the_device_left_behind_on_the_login_form() -> Outcome
{
    let app = App::launch(Demo::new().with(LOGOUT, "slow,fails"))?;
    logged_out_slowly(&app)?;
    let form = app.until("the left-behind notice", |view| {
        (!view.lifecycle.messages.is_empty()).then(|| view.lifecycle.clone())
    })?;
    assert_eq!(form.step, "homeserver");
    assert_eq!(messages(&form), [("device-left-behind", "DEMODEVICE")]);
    app.until_labelled(LEFT_BEHIND)?;
    app.until_logged("the unconfirmed logout", NOT_CONFIRMED)?;
    Ok(())
}

#[test]
fn a_logout_the_homeserver_confirms_late_leaves_the_login_form_without_a_notice() -> Outcome {
    let app = App::launch(Demo::new().with(LOGOUT, "slow"))?;
    let form = logged_out_slowly(&app)?;
    assert!(form.messages.is_empty());
    app.until_logged("the confirmed logout", SIGNED_OUT)?;
    Ok(())
}
