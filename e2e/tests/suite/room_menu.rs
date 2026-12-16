use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_INFO};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{MATRIX_HQ, OHIO, RUST, TRIP};
use u2dm_e2e::lookup::{listed, room};
use u2dm_probe::command::ProbeCommand as Op;

const TRIP_NAME: &str = "weekend-trip 🏔️";
const TRIP_LINK: &str = "https://matrix.to/#/!trip:demo.local?via=demo.local";

#[test]
fn the_menu_marks_a_room_read_mutes_it_to_mentions_and_keeps_the_later_of_two_links() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(RUST)?;
    app.op(Op::OpenRoomMenu {
        room_id: Some(TRIP.into()),
    })?;
    let menu = app.until("the menu of the trip", |view| view.room_menu.clone())?;
    assert_eq!(menu.room_id, TRIP);
    assert!(menu.unread);
    assert_eq!(menu.notify, "all-messages");

    app.op(Op::MarkRoomRead {
        room_id: Some(TRIP.into()),
    })?;
    app.op(Op::SetRoomNotify {
        room_id: Some(TRIP.into()),
        mode: "mentions-only".to_owned(),
    })?;
    let asked = app.until("the notification change in flight", |view| {
        view.room_menu
            .as_ref()
            .filter(|menu| menu.notify_busy)
            .map(|menu| menu.notify.clone())
    })?;
    assert_eq!(asked, "mentions-only");
    let settled = app.until("the trip read and on mentions", |view| {
        let menu = view.room_menu.as_ref()?;
        let listed = room(view, TRIP)?;
        (!menu.unread
            && !menu.notify_busy
            && menu.notify == "mentions-only"
            && !listed.has_activity)
            .then(|| view.clone())
    })?;
    assert_eq!(settled.toast.kind, "none");

    app.op(Op::CopyRoomLink {
        room_id: Some(MATRIX_HQ.into()),
    })?;
    app.op(Op::CopyRoomLink {
        room_id: Some(TRIP.into()),
    })?;
    let link = app.until("a room link", |view| {
        (!view.room_link.url.is_empty()).then(|| view.room_link.clone())
    })?;
    assert_eq!(link.url, TRIP_LINK);
    assert_eq!(link.serial, 2);
    app.until_logged(
        "the first link dropped",
        "dropping a room link a later copy replaced",
    )?;
    assert_eq!(app.timeline()?.selected_room_id, RUST);
    Ok(())
}

#[test]
fn leaving_from_the_menu_drops_the_room_and_the_menu_and_keeps_the_selection() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(RUST)?;
    app.op(Op::OpenRoomMenu {
        room_id: Some(OHIO.into()),
    })?;
    app.op(Op::LeaveRoom {
        room_id: Some(OHIO.into()),
    })?;
    let leaving = app.until("the leave in flight", |view| {
        view.room_menu.as_ref().filter(|menu| menu.leaving).cloned()
    })?;
    assert_eq!(leaving.room_id, OHIO);

    app.until("the room gone from the list and the menu", |view| {
        (!listed(view, OHIO) && view.room_menu.is_none()).then_some(())
    })?;
    assert_eq!(app.timeline()?.selected_room_id, RUST);
    let selected = app.health()?.selected.map(|selected| selected.room_id);
    assert_eq!(selected.as_deref(), Some(RUST));
    Ok(())
}

#[test]
fn without_a_sheet_each_failed_menu_action_says_so_in_a_toast() -> Outcome {
    let app =
        App::launch(Demo::new().with(ROOM_INFO, "read-fails,link-fails,notify-fails,leave-fails"))?;
    app.until("the trip in the room list", |view| {
        listed(view, TRIP).then_some(())
    })?;
    app.op(Op::OpenRoomMenu {
        room_id: Some(TRIP.into()),
    })?;
    app.until("the menu of the trip", |view| {
        view.room_menu
            .as_ref()
            .is_some_and(|menu| menu.room_id == TRIP)
            .then_some(())
    })?;

    let toast = |kind: &'static str| {
        app.until(kind, |view| (view.toast.kind == kind).then(|| view.clone()))
    };

    app.op(Op::MarkRoomRead {
        room_id: Some(TRIP.into()),
    })?;
    let unread = toast("mark-read-failed")?;
    assert_eq!(unread.toast.detail.as_deref(), Some(TRIP_NAME));
    assert!(unread.room_menu.is_some_and(|menu| menu.unread));

    app.op(Op::CopyRoomLink {
        room_id: Some(TRIP.into()),
    })?;
    let unlinked = toast("room-link-failed")?;
    assert_eq!(unlinked.toast.detail.as_deref(), Some(TRIP_NAME));
    assert!(unlinked.room_link.url.is_empty());

    app.op(Op::SetRoomNotify {
        room_id: Some(TRIP.into()),
        mode: "muted".to_owned(),
    })?;
    let loud = toast("notify-change-failed")?;
    assert_eq!(loud.toast.detail.as_deref(), Some(TRIP_NAME));
    app.until("the menu back on all messages", |view| {
        view.room_menu
            .as_ref()
            .filter(|menu| menu.notify == "all-messages" && !menu.notify_busy)
            .map(drop)
    })?;

    app.op(Op::LeaveRoom {
        room_id: Some(TRIP.into()),
    })?;
    let stayed = toast("leave-room-failed")?;
    assert_eq!(stayed.toast.detail.as_deref(), Some(TRIP_NAME));
    assert!(listed(&stayed, TRIP));
    assert!(!stayed.room_info.open);
    Ok(())
}
