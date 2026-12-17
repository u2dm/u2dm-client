use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, INVITES};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::lookup::listed;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;

const LEO: &str = "!invite-leo:demo.local";
const CLIMBING: &str = "!invite-climbing:demo.local";
const ASYNC_RUST: &str = "!invite-rust-async:demo.local";
const HIKING: &str = "!invite-hiking:demo.local";
const ACCEPTED_BEFORE_THE_ECHO: &str = "accepted, waiting for sync to list the room";

fn invites(view: &ViewDto) -> Vec<&str> {
    view.directory
        .invites
        .iter()
        .map(|invite| invite.id.as_str())
        .collect()
}

fn section(view: &ViewDto) -> (&str, &str, Vec<&str>) {
    (
        view.directory.invites_section.as_str(),
        view.directory.scope.as_str(),
        invites(view),
    )
}

#[test]
fn the_invites_row_unfolded_stays_so_through_dms_and_a_search_lists_its_matches_under_a_heading()
-> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    let folded = app.until("the invites listed", |view| {
        (invites(view).len() == 4).then(|| view.clone())
    })?;
    assert_eq!(
        section(&folded),
        ("folded", "all", vec![LEO, CLIMBING, ASYNC_RUST, HIKING])
    );
    assert!(folded.directory.invites_pending);

    app.op(Op::UnfoldInvites)?;
    app.until("the invites unfolded", |view| {
        (view.directory.invites_section == "unfolded").then_some(())
    })?;
    app.op(Op::SelectDirect)?;
    app.until("the chat invite alone under DMs, still unfolded", |view| {
        (section(view) == ("unfolded", "direct", vec![LEO])).then_some(())
    })?;
    app.op(Op::FilterRooms {
        query: "leo".to_owned(),
    })?;
    app.until("Leo's invite matched under its heading, no room", |view| {
        (section(view) == ("matches", "direct", vec![LEO]) && view.directory.rooms.is_empty())
            .then_some(())
    })?;

    app.op(Op::FilterRooms {
        query: String::new(),
    })?;
    app.op(Op::SelectSpace { space_id: None })?;
    app.until("every invite back in All, unfolded", |view| {
        (section(view) == ("unfolded", "all", vec![LEO, CLIMBING, ASYNC_RUST, HIKING]))
            .then_some(())
    })?;
    Ok(())
}

#[test]
fn a_late_chat_invite_accepted_opens_under_dms_a_decline_drops_one_and_a_space_opens_in_the_rail()
-> Outcome {
    let app = App::launch(Demo::new().with(INVITES, "slow,held").window(900, 760))?;
    app.until("the first invites, without Leo's", |view| {
        (invites(view) == [CLIMBING, ASYNC_RUST, HIKING]).then_some(())
    })?;
    app.op(Op::InviteArrived {
        room_id: LEO.to_owned(),
    })?;
    app.until("Leo's late invite", |view| {
        invites(view).contains(&LEO).then_some(())
    })?;

    app.op(Op::SelectDirect)?;
    app.op(Op::OpenInvite {
        room_id: LEO.to_owned(),
    })?;
    app.op(Op::AcceptInvite {
        room_id: LEO.to_owned(),
    })?;
    let joined = app.until("Leo's chat listed under DMs", |view| {
        (!view.invite.open && listed(view, LEO) && view.directory.invites.is_empty())
            .then(|| view.directory.scope.clone())
    })?;
    assert_eq!(joined, "direct");
    app.until_timeline("Leo's chat open", |timeline| {
        (timeline.selected_room_id == LEO).then_some(())
    })?;

    app.op(Op::SelectSpace { space_id: None })?;
    app.op(Op::DeclineInvite {
        room_id: ASYNC_RUST.to_owned(),
    })?;
    let declined = app.until("Async Rust declined, the rest in All", |view| {
        (view.directory.scope == "all" && invites(view) == [CLIMBING, HIKING]).then(|| view.clone())
    })?;
    assert_eq!(declined.toast.kind, "none");

    app.op(Op::OpenInvite {
        room_id: HIKING.to_owned(),
    })?;
    app.op(Op::AcceptInvite {
        room_id: HIKING.to_owned(),
    })?;
    let rail = app.until("Hiking Club open in the rail", |view| {
        (view.directory.space_id == HIKING
            && !view.invite.open
            && view.directory.spaces.iter().any(|space| space.id == HIKING))
        .then(|| view.directory.clone())
    })?;
    assert_eq!(rail.scope, "space");
    assert_eq!(
        rail.spaces.first().map(|space| space.id.as_str()),
        Some(HIKING)
    );
    Ok(())
}

#[test]
fn a_failed_accept_stays_on_its_sheet_a_failed_decline_toasts_and_a_withdrawn_invite_closes_its_sheet()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(INVITES, "accept-fails,decline-fails")
            .window(900, 760),
    )?;
    app.until("the invites listed", |view| {
        invites(view).contains(&CLIMBING).then_some(())
    })?;
    app.op(Op::OpenInvite {
        room_id: HIKING.to_owned(),
    })?;
    app.op(Op::AcceptInvite {
        room_id: HIKING.to_owned(),
    })?;
    let refused = app.until("the accept refused on its sheet", |view| {
        (view.invite.error.kind != "none").then(|| view.clone())
    })?;
    assert!(refused.invite.open);
    assert_eq!(refused.invite.error.kind, "join-room-failed");
    assert_eq!(refused.invite.error.detail, "Hiking Club");
    assert_eq!(refused.toast.kind, "none");

    app.op(Op::CloseInvite)?;
    app.op(Op::DeclineInvite {
        room_id: ASYNC_RUST.to_owned(),
    })?;
    let toast = app.until("the decline refused in a toast", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.kind, "decline-invite-failed");
    assert_eq!(toast.detail.as_deref(), Some("Async Rust"));
    assert!(invites(&app.view()?).contains(&ASYNC_RUST));

    app.op(Op::OpenInvite {
        room_id: CLIMBING.to_owned(),
    })?;
    app.until("Climbing Crew's sheet", |view| {
        view.invite
            .invite
            .as_ref()
            .filter(|invite| view.invite.open && invite.id == CLIMBING)
            .map(drop)
    })?;
    app.op(Op::InviteWithdrawn {
        room_id: CLIMBING.to_owned(),
    })?;
    app.until("the withdrawn invite's sheet closed", |view| {
        (!view.invite.open && !invites(view).contains(&CLIMBING)).then_some(())
    })?;
    Ok(())
}

#[test]
fn an_accepted_invite_whose_echo_is_lost_stays_busy_until_its_sheet_closes() -> Outcome {
    let app = App::launch(Demo::new().with(INVITES, "no-echo").window(900, 760))?;
    app.until("the invites listed", |view| {
        invites(view).contains(&CLIMBING).then_some(())
    })?;
    app.op(Op::OpenInvite {
        room_id: CLIMBING.to_owned(),
    })?;
    app.op(Op::AcceptInvite {
        room_id: CLIMBING.to_owned(),
    })?;
    app.until_logged_where(
        "Climbing Crew accepted before its echo",
        ACCEPTED_BEFORE_THE_ECHO,
        |fields| fields.get("room_id").and_then(Value::as_str) == Some(CLIMBING),
    )?;
    let busy = app.view()?;
    assert!(busy.invite.open);
    assert_eq!(busy.invite.answer, "accept");
    assert!(!listed(&busy, CLIMBING));

    app.op(Op::CloseInvite)?;
    app.op(Op::OpenInvite {
        room_id: CLIMBING.to_owned(),
    })?;
    app.until("Climbing Crew's sheet offering Accept again", |view| {
        view.invite
            .invite
            .as_ref()
            .filter(|invite| {
                view.invite.open && view.invite.answer == "none" && invite.id == CLIMBING
            })
            .map(drop)
    })?;
    Ok(())
}
