use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, PRESENCE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, PRIYA, PRIYA_DM, SARAH, SARAH_DM};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::people::{PartnerPresenceDto, PersonPresenceDto, PresenceDto};

const REACHES_THE_HOMESERVER: &str = "demo: presence reaches the homeserver";
const KEEPS_NO_PRESENCE: &str = "the homeserver keeps no presence; not asking again this session";
const HIDDEN: &str = "hidden";

fn partner(view: &ViewDto, room_id: &str) -> Option<PartnerPresenceDto> {
    view.presence
        .partner
        .clone()
        .filter(|partner| partner.room_id == room_id)
}

fn person(view: &ViewDto, user_id: &str) -> Option<PersonPresenceDto> {
    view.presence
        .person
        .clone()
        .filter(|person| person.user_id == user_id)
}

fn announced(app: &App, availability: &str) -> Outcome {
    app.until_logged_where(
        &format!("{availability} said to the homeserver"),
        REACHES_THE_HOMESERVER,
        |fields| fields.get("availability") == Some(&Value::from(availability)),
    )
    .map(drop)
}

fn shown_labelled(app: &App, label: &str) -> Result<usize, Failure> {
    Ok(app
        .labelled(label)?
        .iter()
        .filter(|element| element.shown())
        .count())
}

fn open_sheet(app: &App, user_id: &str) -> Outcome {
    app.op(Op::OpenUserInfo {
        user_id: user_id.to_owned(),
    })
    .map(drop)
}

#[test]
fn a_chat_reads_its_partners_presence_and_their_sheet_adds_their_status() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(PRESENCE, "partners,status")
            .window(900, 760),
    )?;
    app.select_room(PRIYA_DM)?;
    let priya = app.until("Priya's presence", |view| partner(view, PRIYA_DM))?;
    assert_eq!(priya.user_id, PRIYA);
    assert_eq!(priya.line, "away");
    app.until_labelled("Away")?;

    app.select_room(SARAH_DM)?;
    let sarah = app.until("Sarah's presence", |view| partner(view, SARAH_DM))?;
    assert_eq!(sarah.user_id, SARAH);
    assert_eq!(sarah.line, "online");
    app.until_labelled("Online")?;

    open_sheet(&app, SARAH)?;
    let sheet = app.until("Sarah's presence on her sheet", |view| person(view, SARAH))?;
    assert_eq!(sheet.line, "online");
    assert_eq!(sheet.status.as_deref(), Some("In a meeting until 3"));
    app.until_labelled("In a meeting until 3")?;
    app.until_inspected("Online in the header and on the sheet", |app| {
        Ok((shown_labelled(app, "Online")? == 2).then_some(()))
    })?;
    Ok(())
}

#[test]
fn an_idle_window_turns_your_own_presence_away() -> Outcome {
    let app = App::launch(Demo::new().with(PRESENCE, "partners").window(900, 760))?;
    app.select_room(SARAH_DM)?;
    announced(&app, "Online")?;
    app.op(Op::UserActivity { active: false })?;
    announced(&app, "Unavailable")?;

    open_sheet(&app, ALEX)?;
    let own = app.until("your own sheet reading away", |view| {
        person(view, ALEX).filter(|own| own.line != HIDDEN)
    })?;
    assert_eq!(own.line, "away");
    assert_eq!(own.status, None);
    app.until_labelled("Away")?;
    Ok(())
}

#[test]
fn a_homeserver_without_presence_shows_no_line() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(SARAH_DM)?;
    open_sheet(&app, SARAH)?;
    let presence: PresenceDto = app.until("Sarah looked up", |view| {
        (person(view, SARAH).is_some() || app.logged(KEEPS_NO_PRESENCE))
            .then(|| view.presence.clone())
    })?;
    assert!(
        presence
            .partner
            .iter()
            .all(|partner| partner.user_id == SARAH && partner.line == HIDDEN)
    );
    assert!(
        presence
            .person
            .iter()
            .all(|person| person.line == HIDDEN && person.status.is_none())
    );
    assert_eq!(shown_labelled(&app, "Online")?, 0);
    assert_eq!(shown_labelled(&app, "Away")?, 0);
    Ok(())
}

#[test]
fn a_homeserver_that_refuses_presence_shows_nothing_and_says_nothing() -> Outcome {
    let app = App::launch(Demo::new().with(PRESENCE, "refused").window(900, 760))?;
    app.until_logged("presence given up for the session", KEEPS_NO_PRESENCE)?;
    app.select_room(SARAH_DM)?;
    open_sheet(&app, SARAH)?;
    let view = app.until("Sarah's sheet", |view| {
        (view.user_info.open && view.user_info.user_id.as_deref() == Some(SARAH))
            .then(|| view.clone())
    })?;
    assert_eq!(view.presence.partner, None);
    assert_eq!(view.presence.person, None);
    assert_eq!(view.toast.kind, "none");
    assert!(!app.logged(REACHES_THE_HOMESERVER));
    Ok(())
}
