use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, LOGIN, SYNC};
use u2dm_e2e::failure::Outcome;
use u2dm_probe::command::ProbeCommand as Op;

const UNSUPPORTED: &str = "sliding-sync-unsupported";
const NO_SLIDING_SYNC: &str = "This homeserver does not support sliding sync (MSC4186), which U2DM requires. Ask its administrator to enable it.";
const REFUSES: &str = "demo: the homeserver refuses sliding sync";
const DRAWER_STATUS: &str = "Homeserver lacks sliding sync";

#[test]
fn the_server_check_refuses_a_homeserver_without_sliding_sync() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LOGIN, "password")
            .with(SYNC, "no-sliding-sync"),
    )?;
    app.until("the homeserver step", |view| {
        (view.lifecycle.step == "homeserver").then_some(())
    })?;
    app.op(Op::CheckServer {
        homeserver: "demo.local".to_owned(),
    })?;
    let refused = app.until("the refusal", |view| {
        (!view.lifecycle.messages.is_empty()).then(|| view.lifecycle.clone())
    })?;
    assert_eq!(refused.step, "homeserver");
    assert_eq!(refused.activity, "idle");
    assert_eq!(refused.method, "none");
    let kinds: Vec<&str> = refused
        .messages
        .iter()
        .map(|message| message.kind.as_str())
        .collect();
    assert_eq!(kinds, [UNSUPPORTED]);
    app.until_labelled(NO_SLIDING_SYNC)?;
    Ok(())
}

#[test]
fn a_restored_session_without_sliding_sync_says_so_in_the_drawer_and_a_dismissed_toast_stays_away()
-> Outcome {
    let app = App::launch(Demo::new().with(SYNC, "no-sliding-sync"))?;
    let refused = app.until("the refusal", |view| {
        (view.connection.status == UNSUPPORTED && view.toast.kind == UNSUPPORTED)
            .then(|| view.clone())
    })?;
    assert_eq!(refused.lifecycle.step, "logged-in");
    app.until("the stored rooms", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.until_labelled(NO_SLIDING_SYNC)?;
    app.op(Op::DismissToast)?;
    app.until("the toast dismissed", |view| {
        (view.toast.kind == "none").then_some(())
    })?;
    let refusals = app.logged_times(REFUSES);
    app.until_logged_times("two refusals after the dismissal", REFUSES, refusals + 2)?;
    let after = app.view()?;
    assert_eq!(after.toast.kind, "none");
    assert_eq!(after.connection.status, UNSUPPORTED);
    app.click("Menu")?;
    app.until_labelled(DRAWER_STATUS)?;
    Ok(())
}
