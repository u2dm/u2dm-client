use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{DEPARTURES, Demo, USER_INFO};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{CATS, DESIGN, JOBS, MARCUS, SPACE_DESIGN, SPACE_RUST, SQUARE};
use u2dm_e2e::lookup::{listed, plain, row};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::RemovalDto;

const BOOK: &str = "!book:demo.local";
const LINUX: &str = "!linux:demo.local";

fn removals(view: &ViewDto) -> Vec<&str> {
    view.directory
        .removals
        .iter()
        .map(|removal| removal.id.as_str())
        .collect()
}

fn removal_of<'a>(view: &'a ViewDto, room_id: &str) -> Result<&'a RemovalDto, Failure> {
    view.directory
        .removals
        .iter()
        .find(|removal| removal.id == room_id)
        .ok_or_else(|| Failure::new(format!("{room_id} is not listed as a removal")))
}

fn spaces(view: &ViewDto) -> Vec<&str> {
    view.directory
        .spaces
        .iter()
        .map(|space| space.id.as_str())
        .collect()
}

fn space_listed(app: &App, space_id: &str) -> Outcome {
    app.until(&format!("{space_id} in the rail"), |view| {
        spaces(view).contains(&space_id).then_some(())
    })
}

#[test]
fn stored_removals_list_from_the_start_a_forget_drops_one_and_a_kick_closes_the_open_room()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(DEPARTURES, "removed,kicked,slow")
            .window(900, 760)
            .pace(1.0),
    )?;
    let stored = app.until("the stored removals", |view| {
        (removals(view) == [JOBS, CATS]).then(|| view.clone())
    })?;
    let jobs = removal_of(&stored, JOBS)?;
    assert_eq!(jobs.kind, "kicked");
    assert_eq!(plain(&jobs.by_name), "Kai");
    assert_eq!(
        jobs.reason.as_deref(),
        Some("Off-topic links, please read the pinned rules")
    );
    let cats = removal_of(&stored, CATS)?;
    assert_eq!(cats.kind, "banned");
    assert_eq!(plain(&cats.by_name), "Nadia");
    assert_eq!(cats.reason, None);

    app.op(Op::OpenRemoval {
        room_id: JOBS.to_owned(),
    })?;
    app.op(Op::ForgetRoom {
        room_id: JOBS.to_owned(),
    })?;
    app.until("the forget under way", |view| {
        (view.removal.open && view.removal.forgetting).then_some(())
    })?;
    app.until("job hunt crashout forgotten", |view| {
        (!view.removal.open && removals(view) == [CATS]).then_some(())
    })?;

    app.select_room(DESIGN)?;
    let kicked = app.until(
        "Design Team's removal sheet, its removal row and the room gone from the list",
        |view| {
            let sheet = view
                .removal
                .removal
                .as_ref()
                .is_some_and(|removal| view.removal.open && removal.id == DESIGN);
            (sheet && removals(view).contains(&DESIGN) && !listed(view, DESIGN))
                .then(|| view.clone())
        },
    )?;
    let design = removal_of(&kicked, DESIGN)?;
    assert_eq!(design.kind, "kicked");
    assert_eq!(plain(&design.by_name), "Jordan");
    assert_eq!(
        design.reason.as_deref(),
        Some("Making room for the new team")
    );
    app.until_timeline("Design Team's timeline closed", |timeline| {
        timeline.selected_room_id.is_empty().then_some(())
    })?;
    Ok(())
}

#[test]
fn a_failed_forget_says_so_on_the_open_sheet_and_in_a_toast_once_it_is_closed() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(DEPARTURES, "removed,forget-fails")
            .window(900, 760),
    )?;
    app.until("the stored removals", |view| {
        (removals(view) == [JOBS, CATS]).then_some(())
    })?;
    app.op(Op::OpenRemoval {
        room_id: JOBS.to_owned(),
    })?;
    app.op(Op::ForgetRoom {
        room_id: JOBS.to_owned(),
    })?;
    let inline = app.until("the forget refused on its sheet", |view| {
        (view.removal.error.kind != "none").then(|| view.clone())
    })?;
    assert!(inline.removal.open);
    assert_eq!(inline.removal.error.kind, "forget-room-failed");
    assert_eq!(inline.toast.kind, "none");
    assert_eq!(removals(&inline), [JOBS, CATS]);

    app.op(Op::CloseRemoval)?;
    app.op(Op::ForgetRoom {
        room_id: CATS.to_owned(),
    })?;
    let toast = app.until("the forget refused in a toast", |view| {
        (view.toast.kind != "none").then(|| view.clone())
    })?;
    assert_eq!(toast.toast.kind, "forget-room-failed");
    assert_eq!(toast.toast.detail.as_deref(), Some("cat tax 🐈"));
    assert!(!toast.removal.open);
    assert_eq!(removals(&toast), [JOBS, CATS]);
    Ok(())
}

#[test]
fn leaving_a_space_with_its_rooms_keeps_a_room_another_space_lists_and_warns_its_only_admin()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(DEPARTURES, "slow,sole-admin")
            .window(900, 760),
    )?;
    space_listed(&app, SPACE_DESIGN)?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_DESIGN.to_owned()),
    })?;
    app.op(Op::OpenLeaveSpace {
        space_id: SPACE_DESIGN.to_owned(),
    })?;
    let dialog = app.until("the admin check done", |view| {
        view.leave_space
            .standing
            .is_some()
            .then(|| view.leave_space.clone())
    })?;
    assert!(dialog.open);
    assert_eq!(dialog.name.as_deref(), Some("Design"));
    assert_eq!(dialog.rooms, 1);
    assert_eq!(dialog.spaces, 0);
    assert_eq!(dialog.standing.as_deref(), Some("only-admin"));

    app.op(Op::LeaveSpace {
        space_id: SPACE_DESIGN.to_owned(),
        with_rooms: true,
    })?;
    app.until("the leave under way", |view| {
        view.leave_space.leaving.then_some(())
    })?;
    let left = app.until(
        "the Design space left with Book Club, Design Team kept and all rooms shown",
        |view| {
            (!view.leave_space.open
                && !spaces(view).contains(&SPACE_DESIGN)
                && view.directory.scope == "all"
                && !listed(view, BOOK)
                && listed(view, DESIGN))
            .then(|| view.clone())
        },
    )?;
    assert_eq!(left.toast.kind, "none");
    Ok(())
}

#[test]
fn a_room_that_refuses_to_be_left_stays_and_the_toast_says_some_rooms_stayed() -> Outcome {
    let app = App::launch(Demo::new().with(DEPARTURES, "room-stays").window(900, 760))?;
    space_listed(&app, SPACE_RUST)?;
    app.op(Op::OpenLeaveSpace {
        space_id: SPACE_RUST.to_owned(),
    })?;
    app.until("the Rust dialog", |view| {
        (view.leave_space.open && view.leave_space.standing.is_some()).then_some(())
    })?;
    app.op(Op::LeaveSpace {
        space_id: SPACE_RUST.to_owned(),
        with_rooms: true,
    })?;
    let left = app.until("the rooms kept", |view| {
        (view.toast.kind != "none" && !spaces(view).contains(&SPACE_RUST)).then(|| view.clone())
    })?;
    assert_eq!(left.toast.kind, "space-rooms-kept");
    assert_eq!(left.toast.detail.as_deref(), Some("Rust"));
    assert!(listed(&left, LINUX));
    Ok(())
}

#[test]
fn removals_in_a_room_show_their_reasons_and_removing_someone_sends_one() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(DEPARTURES, "reasons")
            .with(USER_INFO, "admin")
            .window(900, 760),
    )?;
    app.select_room(SQUARE)?;
    let timeline = app.until_timeline("the removal rows", |timeline| {
        row(timeline, "demo-square-banned-leo").map(|_| timeline.clone())
    })?;
    let reasons: Vec<(String, &str, String, String)> =
        ["demo-square-removed-leo", "demo-square-banned-leo"]
            .iter()
            .filter_map(|event_id| row(&timeline, event_id))
            .map(|service| {
                (
                    plain(&service.sender),
                    service.service_kind.as_str(),
                    plain(&service.service_target),
                    plain(&service.service_reason),
                )
            })
            .collect();
    assert_eq!(
        reasons,
        [
            (
                "Kai".to_owned(),
                "kicked",
                "Leo".to_owned(),
                "Spamming invite links".to_owned()
            ),
            (
                "Sarah Chen".to_owned(),
                "banned",
                "Leo".to_owned(),
                "Came back with the same links".to_owned()
            ),
        ]
    );

    app.op(Op::OpenUserInfo {
        user_id: MARCUS.to_owned(),
    })?;
    app.until("Marcus's sheet offering Remove", |view| {
        (view.user_info.user_id.as_deref() == Some(MARCUS)
            && view.user_info.status.as_deref() == Some("loaded")
            && view.user_info.may_kick)
            .then_some(())
    })?;
    app.op(Op::KickUser {
        user_id: MARCUS.to_owned(),
        reason: "Take the flame war elsewhere".to_owned(),
    })?;
    let sent = app.until_logged("the removal sent", "demo: moderating")?;
    assert_eq!(sent.get("action"), Some(&Value::from("Kick")));
    assert_eq!(sent.get("user_id"), Some(&Value::from(MARCUS)));
    assert_eq!(
        sent.get("reason"),
        Some(&Value::from("Take the flame war elsewhere"))
    );
    app.until("Marcus removed", |view| {
        (view.user_info.user_id.as_deref() == Some(MARCUS)
            && view.user_info.moderating == "none"
            && view.user_info.membership.as_deref() == Some("left"))
        .then_some(())
    })?;
    Ok(())
}
