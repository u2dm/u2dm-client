use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, INVITE_PEOPLE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, JORDAN, KAI, MARCUS, NADIA, RUST, VERA};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::InviteeDto;

const RIVER: &str = "@river:example.org";
const INVITATION: &str = "Come help with the release";

fn states(people: &[InviteeDto]) -> Vec<(&str, &str)> {
    people
        .iter()
        .map(|person| (person.user_id.as_str(), person.state.as_str()))
        .collect()
}

fn search(app: &App, query: &str) -> Outcome {
    app.op(Op::SearchPeople {
        query: query.to_owned(),
    })
    .map(drop)
}

fn pick(app: &App, user_id: &str) -> Outcome {
    app.op(Op::PickInvitee {
        user_id: user_id.to_owned(),
    })
    .map(drop)
}

fn invited_logged(app: &App, user_id: &str) -> Result<Value, Failure> {
    app.until_logged_where(
        &format!("{user_id} invited"),
        "demo: inviting someone",
        |fields| fields.get("user_id") == Some(&Value::from(user_id)),
    )
}

#[test]
fn members_are_marked_outsiders_are_invited_with_a_message_and_a_typed_id_joins_the_roster()
-> Outcome {
    let app = App::launch(Demo::new().with(INVITE_PEOPLE, "slow").window(900, 760))?;
    app.select_room(RUST)?;
    app.op(Op::OpenInvitePeople { room_id: None })?;
    app.until("the invite dialog", |view| {
        (view.invite_people.open && view.invite_people.room_id.as_deref() == Some(RUST))
            .then_some(())
    })?;

    search(&app, "a")?;
    app.until("the search under way", |view| {
        (view.invite_people.search == "searching").then_some(())
    })?;
    let found = app.until("people with an a", |view| {
        (view.invite_people.search == "ready").then(|| view.invite_people.clone())
    })?;
    let results = states(&found.results);
    assert!(results.contains(&(KAI, "joined")), "{results:?}");
    assert!(results.contains(&(JORDAN, "available")), "{results:?}");
    assert!(results.contains(&(NADIA, "available")), "{results:?}");

    pick(&app, JORDAN)?;
    pick(&app, NADIA)?;
    search(&app, RIVER)?;
    let typed = app.until("the typed ID offered", |view| {
        (view.invite_people.search == "ready"
            && view
                .invite_people
                .results
                .iter()
                .any(|person| person.user_id == RIVER))
        .then(|| view.invite_people.clone())
    })?;
    assert_eq!(states(&typed.results), [(RIVER, "available")]);
    assert_eq!(
        states(&typed.picked),
        [(JORDAN, "picked"), (NADIA, "picked")]
    );
    pick(&app, RIVER)?;
    app.op(Op::SendInvites {
        reason: INVITATION.to_owned(),
    })?;
    app.until("the invites going out", |view| {
        view.invite_people.sending.then_some(())
    })?;
    app.until("the dialog closed once all are invited", |view| {
        (!view.invite_people.open).then_some(())
    })?;
    for user_id in [JORDAN, NADIA, RIVER] {
        let invited = invited_logged(&app, user_id)?;
        assert_eq!(invited.get("reason"), Some(&Value::from(INVITATION)));
        assert_eq!(invited.get("room_id"), Some(&Value::from(RUST)));
    }

    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the roster", |view| {
        (view.room_info.open && view.room_info.roster == "ready").then_some(())
    })?;
    app.op(Op::FilterRoomMembers {
        query: "river".to_owned(),
    })?;
    app.until("River listed as invited", |view| {
        view.room_info
            .rows
            .iter()
            .any(|member| member.user_id.as_deref() == Some(RIVER) && member.invited)
            .then_some(())
    })?;
    Ok(())
}

#[test]
fn each_failed_search_finds_on_retry_and_a_blocked_invite_keeps_its_row_with_the_reason() -> Outcome
{
    let app = App::launch(
        Demo::new()
            .with(INVITE_PEOPLE, "blocked,search-fails")
            .window(900, 760),
    )?;
    app.select_room(DESIGN)?;
    app.op(Op::OpenInvitePeople { room_id: None })?;
    app.until("the invite dialog", |view| {
        view.invite_people.open.then_some(())
    })?;

    for (query, person) in [("ver", VERA), ("mar", MARCUS)] {
        search(&app, query)?;
        let failed = app.until("the search failed", |view| {
            (view.invite_people.search == "failed").then(|| view.invite_people.clone())
        })?;
        assert_eq!(failed.error.kind, "people-search-failed");
        app.op(Op::RetryPeopleSearch)?;
        app.until("the retry found them", |view| {
            (view.invite_people.search == "ready"
                && view
                    .invite_people
                    .results
                    .iter()
                    .any(|found| found.user_id == person))
            .then_some(())
        })?;
        pick(&app, person)?;
    }
    app.op(Op::SendInvites {
        reason: String::new(),
    })?;
    let blocked = app.until("Vera's invite refused", |view| {
        (!view.invite_people.sending
            && view
                .invite_people
                .picked
                .iter()
                .any(|person| person.state == "failed"))
        .then(|| view.invite_people.clone())
    })?;
    assert!(blocked.open);
    assert_eq!(states(&blocked.picked), [(VERA, "failed")]);
    let reason = blocked
        .picked
        .first()
        .and_then(|person| person.failure.clone())
        .map(|failure| failure.kind);
    assert_eq!(reason.as_deref(), Some("invite-blocked"));
    invited_logged(&app, MARCUS)?;
    Ok(())
}
