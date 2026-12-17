use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::calls::{LIVE, call_in, call_where, chosen, join, option, tiles};
use u2dm_e2e::demo::{CALLS, Demo};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, RUST};
use u2dm_probe::command::{CallDeviceKind, JoinCall, ProbeCommand as Op};
use u2dm_probe::timeline::call::CallDeviceDump;
use u2dm_probe::view::calls::DeviceNewsDto;

const HEADSET: &str = "USB Headset";
const HDMI: &str = "HDMI / DisplayPort";
const WEBCAM: &str = "usb-Demo_USB_Webcam-video-index0";
const USES_ANOTHER: &str = "demo: the call uses another device";
const CAMERA_STARTS: &str = "demo: the camera uses a device";
const CAMERA_FOLLOWS_CHOICE: &str = "demo: the camera switches to the one you chose";

fn calls(flags: &str) -> Result<App, Failure> {
    App::launch(Demo::new().with(CALLS, flags).window(900, 760))
}

fn use_device(app: &App, kind: CallDeviceKind, key: &str) -> Outcome {
    app.op(Op::UseCallDevice {
        kind,
        key: Some(key.to_owned()),
    })?;
    Ok(())
}

fn uses(app: &App, kind: &str, device: &str) -> Outcome {
    app.until_logged_where(&format!("the {kind} on {device}"), USES_ANOTHER, |fields| {
        fields.get("kind").and_then(Value::as_str) == Some(kind)
            && fields.get("device").and_then(Value::as_str) == Some(device)
    })?;
    Ok(())
}

fn news(trouble: &DeviceNewsDto) -> (&str, &str, &str) {
    (
        trouble.kind.as_str(),
        trouble.name.as_str(),
        trouble.trouble.as_str(),
    )
}

#[test]
fn a_media_server_that_reconnects_says_reconnecting_and_the_call_goes_live_again() -> Outcome {
    let app = calls("active,reconnecting")?;
    join(&app, DESIGN)?;
    call_in(&app, DESIGN, "reconnecting")?;
    app.until_labelled("· Reconnecting...")?;
    call_where(&app, "the call live again with both tiles", |call| {
        call.phase == LIVE
            && tiles(call)
                .iter()
                .filter(|(_, state)| *state == LIVE)
                .count()
                == 2
    })?;
    Ok(())
}

#[test]
fn devices_chosen_while_muted_are_used_and_the_microphone_stays_muted() -> Outcome {
    let app = calls("active,speaking")?;
    app.select_room(RUST)?;
    app.op(Op::JoinCall(JoinCall {
        microphone: false,
        ..JoinCall::default()
    }))?;
    let call = call_in(&app, RUST, LIVE)?;
    assert_eq!(call.microphone, "off");
    assert_eq!(chosen(&call.devices.microphones), None);
    use_device(&app, CallDeviceKind::Microphone, HEADSET)?;
    use_device(&app, CallDeviceKind::Speaker, HDMI)?;
    let call = call_where(&app, "the headset and the HDMI output chosen", |call| {
        chosen(&call.devices.microphones) == Some(HEADSET)
            && chosen(&call.devices.speakers) == Some(HDMI)
    })?;
    assert_eq!(call.microphone, "off");
    uses(&app, "microphone", HEADSET)?;
    uses(&app, "speaker", HDMI)?;
    app.until_timeline("the Devices menu's rows checked", |timeline| {
        let checked = |rows: &[CallDeviceDump]| {
            rows.iter()
                .filter(|row| row.chosen)
                .map(|row| row.key.clone())
                .collect::<Vec<_>>()
        };
        (checked(&timeline.call.microphones) == [HEADSET]
            && checked(&timeline.call.speakers) == [HDMI])
        .then_some(())
    })?;
    assert!(!app.logged("demo: published the microphone"));
    Ok(())
}

#[test]
fn an_unplugged_headset_leaves_the_call_on_the_system_default_until_it_is_back() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(CALLS, "active,speaking,headset-unplugs")
            .window(900, 760)
            .pace(1.0),
    )?;
    join(&app, RUST)?;
    use_device(&app, CallDeviceKind::Microphone, HEADSET)?;
    uses(&app, "microphone", HEADSET)?;
    let call = call_where(&app, "the headset gone", |call| {
        option(&call.devices.microphones, HEADSET)
            .is_some_and(|headset| headset.status == "missing")
    })?;
    assert!(option(&call.devices.microphones, HEADSET).is_some_and(|headset| headset.chosen));
    assert_eq!(
        call.devices.news.as_ref().map(news),
        Some(("microphone", HEADSET, "disconnected"))
    );
    app.until_logged(
        "the system default in use",
        "demo: the call uses the system default",
    )?;
    app.until_labelled("USB Headset was disconnected, so the call uses the system default")?;
    call_where(&app, "the headset back and chosen", |call| {
        option(&call.devices.microphones, HEADSET)
            .is_some_and(|headset| headset.status == "connected" && headset.chosen)
    })?;
    app.until_logged_times("the headset used again", USES_ANOTHER, 2)?;
    Ok(())
}

#[test]
fn an_unplugged_webcam_stops_the_camera_try_again_starts_another_and_the_webcam_returns() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(CALLS, "active,cameras,webcam-unplugs")
            .window(900, 760)
            .pace(1.0),
    )?;
    app.select_room(DESIGN)?;
    app.op(Op::JoinCall(JoinCall {
        camera: true,
        ..JoinCall::default()
    }))?;
    call_where(&app, "your camera on", |call| {
        call.room_id == DESIGN && call.camera == "on"
    })?;
    use_device(&app, CallDeviceKind::Camera, WEBCAM)?;
    app.until_logged("the webcam in use", CAMERA_FOLLOWS_CHOICE)?;
    let call = call_where(&app, "the camera stopped with the webcam", |call| {
        call.camera == "failed"
    })?;
    assert_eq!(
        call.devices.news.as_ref().map(news),
        Some(("camera", "USB Webcam", "disconnected"))
    );
    assert!(
        option(&call.devices.cameras, WEBCAM)
            .is_some_and(|webcam| webcam.status == "missing" && webcam.chosen)
    );
    app.until_labelled("Your camera did not start")?;
    assert_eq!(app.logged_times(CAMERA_STARTS), 1);
    let retry = app.until_labelled("Try your camera again")?;
    let status_row = retry
        .iter()
        .find(|element| element.is("LinkButton"))
        .ok_or_else(|| Failure::new("the status row offers no Try again"))?;
    app.click_element(status_row)?;
    app.until_logged_times("another camera started", CAMERA_STARTS, 2)?;
    let call = call_where(&app, "your camera on again", |call| call.camera == "on")?;
    assert!(option(&call.devices.cameras, WEBCAM).is_some_and(|webcam| webcam.status == "missing"));
    app.until_logged_times("the webcam used again", CAMERA_FOLLOWS_CHOICE, 2)?;
    call_where(&app, "the webcam back and chosen", |call| {
        call.camera == "on"
            && option(&call.devices.cameras, WEBCAM)
                .is_some_and(|webcam| webcam.status == "connected" && webcam.chosen)
    })?;
    Ok(())
}
