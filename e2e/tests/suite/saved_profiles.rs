use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, PROFILES};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::DESIGN;
use u2dm_e2e::lookup::plain;
use u2dm_probe::command::{ProbeCommand as Op, SendAs, SendMessage};
use u2dm_probe::timeline::row::TimelineRowDump;

const CHOOSER: &str = "Choose who to send as";
const FACE: &str = "SendAsButton";
const NIGHT_SHIFT: &str = "night-shift";
const DAY_SHIFT: &str = "day-shift";
const BY_DEFAULT: &str = "Back on the night desk";
const BY_TRIGGER: &str = "Handing over to the day team";

fn sending_as(app: &App, words: &str) -> Outcome {
    app.until_inspected(&format!("the composer {words}"), |app| {
        Ok(app
            .labelled(CHOOSER)?
            .into_iter()
            .find(Element::shown)
            .and_then(|button| button.description)
            .filter(|said| plain(said) == words)
            .map(drop))
    })
}

fn send(app: &App, typed: &str) -> Outcome {
    app.op(Op::SendMessage(SendMessage {
        body: typed.to_owned(),
        ..SendMessage::default()
    }))
    .map(drop)
}

fn sent(app: &App, body: &str) -> Result<TimelineRowDump, Failure> {
    app.until_timeline(&format!("{body:?} sent"), |timeline| {
        timeline
            .rows
            .iter()
            .find(|message| message.is_own && message.body == body && message.send_state == "sent")
            .cloned()
    })
}

fn signed(message: &TimelineRowDump) -> (String, &str, &str) {
    (
        plain(&message.profile_name),
        message.profile_id.as_str(),
        message.sender_initial.as_str(),
    )
}

#[test]
fn a_room_sends_as_its_default_profile_a_trigger_picks_another_and_a_new_default_follows() -> Outcome
{
    let app = App::launch(Demo::new().with(PROFILES, "saved").window(900, 760))?;
    app.select_room(DESIGN)?;
    let shelf = app.until("the room's profiles", |view| {
        let shelf = &view.sending_profiles;
        (shelf.room_id.as_deref() == Some(DESIGN) && shelf.known).then(|| shelf.clone())
    })?;
    assert_eq!(shelf.default.as_deref(), Some(NIGHT_SHIFT));
    let offered: Vec<&str> = shelf
        .rows
        .iter()
        .map(|profile| profile.id.as_str())
        .collect();
    assert_eq!(offered, [NIGHT_SHIFT, DAY_SHIFT]);
    sending_as(&app, "Sending as Night shift")?;
    app.focus_composer()?;
    app.golden_of("night-shift", FACE)?;

    send(&app, BY_DEFAULT)?;
    assert_eq!(
        signed(&sent(&app, BY_DEFAULT)?),
        ("Night shift".to_owned(), NIGHT_SHIFT, "NS")
    );
    send(&app, &format!("ds: {BY_TRIGGER}"))?;
    assert_eq!(
        signed(&sent(&app, BY_TRIGGER)?),
        ("Day shift".to_owned(), DAY_SHIFT, "DS")
    );
    assert!(
        !app.timeline()?
            .rows
            .iter()
            .any(|message| message.body.starts_with("ds: "))
    );

    app.op(Op::SendAs(SendAs {
        profile: Some(DAY_SHIFT.to_owned()),
        ..SendAs::default()
    }))?;
    app.until("Day shift the room's default", |view| {
        (view.sending_profiles.default.as_deref() == Some(DAY_SHIFT)).then_some(())
    })?;
    app.until_logged(
        "the room's default written",
        "demo: a room's default profile is written",
    )?;
    sending_as(&app, "Sending as Day shift")?;
    app.golden_of("day-shift", FACE)
}
