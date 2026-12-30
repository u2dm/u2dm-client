use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_INFO};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{
    MATRIX_HQ, NADIA, OHIO, RUST, TRIP, demo_data_naming_room, word_longer_than_a_line,
};
use u2dm_e2e::key::{ENTER, ESCAPE, F6, SHIFT, TAB};
use u2dm_e2e::lookup::{listed, plain};
use u2dm_e2e::viewer::{VIEW_AVATAR, closed, ringed, views_picture};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::RoomInfoDto;

const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
const SHOW_THE_PANE: &str = "Show the room info panel";
const SHORT_WINDOW: (u32, u32) = (900, 480);
const RUST_NAME: &str = "Rust Programming";
const NOTIFICATIONS: &str = "Notifications: All messages";
const AVATAR_SIZE: (i32, i32) = (256, 256);
const SHEET: &str = "RoomInfoSheet";
const ERROR: &str = "ErrorBanner";

fn names(info: &RoomInfoDto) -> Vec<String> {
    info.rows
        .iter()
        .filter_map(|row| row.name.as_deref())
        .map(plain)
        .collect()
}

fn avatars_landing(info: &RoomInfoDto) -> bool {
    info.roster == "ready" && info.avatars_ready > 0
}

#[test]
fn a_large_rooms_sheet_loads_slowly_pages_filters_and_turns_to_mentions() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(RUST)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;

    let loading = app.until("the sheet open", |view| {
        view.room_info.open.then(|| view.room_info.clone())
    })?;
    assert_eq!(loading.placement, "dialog");
    assert_eq!(loading.room_id.as_deref(), Some(RUST));
    assert_eq!(loading.member_count, Some(1243));
    assert_eq!(loading.roster, "loading");
    assert!(loading.rows.is_empty());

    let first = app.until("the first page of members", |view| {
        (view.room_info.roster == "ready").then(|| view.room_info.clone())
    })?;
    assert_eq!(first.rows.len(), 50);
    assert!(first.has_more);

    app.op(Op::PageRoomMembers)?;
    let second = app.until("the second page of members", |view| {
        (view.room_info.rows.len() > first.rows.len()).then(|| view.room_info.clone())
    })?;
    assert_eq!(second.rows.len(), 100);
    assert!(second.has_more);

    app.op(Op::FilterRoomMembers {
        query: "sa".to_owned(),
    })?;
    let filtered = app.until("the filtered members", |view| {
        (view.room_info.rows.len() < second.rows.len()).then(|| view.room_info.clone())
    })?;
    assert_eq!(names(&filtered), ["Sarah Chen"]);
    assert!(!filtered.has_more);

    app.op(Op::SetRoomNotify {
        room_id: None,
        mode: "mentions-only".to_owned(),
    })?;
    let asked = app.until("the notification change in flight", |view| {
        view.room_info
            .notify_busy
            .then(|| view.room_info.notify.clone())
    })?;
    assert_eq!(asked, "mentions-only");
    app.until("the notification change settled", |view| {
        (!view.room_info.notify_busy && view.room_info.notify == "mentions-only").then_some(())
    })?;
    Ok(())
}

#[test]
fn leaving_from_the_sheet_drops_the_room_on_the_echo_and_closes_its_timeline() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(OHIO)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the sheet open", |view| view.room_info.open.then_some(()))?;

    app.op(Op::LeaveRoom { room_id: None })?;
    let leaving = app.until("the leave in flight", |view| {
        view.room_info.leaving.then(|| view.room_info.clone())
    })?;
    assert_eq!(leaving.room_id.as_deref(), Some(OHIO));

    let after = app.until("the room gone from the list", |view| {
        (!listed(view, OHIO)).then(|| view.clone())
    })?;
    assert!(!after.room_info.open);
    assert_eq!(after.room_info.placement, "closed");
    app.until_timeline("the timeline closed", |timeline| {
        (timeline.selected_room_id.is_empty() && timeline.rows.is_empty()).then_some(())
    })?;
    let selected = app.health()?.selected.map(|selected| selected.room_id);
    assert!(selected.is_none_or(|room| room.is_empty()));
    Ok(())
}

#[test]
fn a_failed_member_list_is_retried_and_failed_changes_stay_on_the_sheet() -> Outcome {
    let app = App::launch(Demo::new().with(ROOM_INFO, "roster-fails,notify-fails,leave-fails"))?;
    app.select_room(TRIP)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    let failed = app.until("the member list failed", |view| {
        (view.room_info.roster == "failed").then(|| view.room_info.clone())
    })?;
    assert!(failed.rows.is_empty());

    app.op(Op::RetryRoomMembers)?;
    let ready = app.until("the retried member list", |view| {
        (view.room_info.roster == "ready").then(|| view.room_info.clone())
    })?;
    let first = ready.rows.first().and_then(|row| row.user_id.as_deref());
    assert_eq!(first, Some(NADIA));
    assert_eq!(ready.rows.len(), 9);

    app.op(Op::SetRoomNotify {
        room_id: None,
        mode: "muted".to_owned(),
    })?;
    let refused = app.until("the notification change failed", |view| {
        (view.room_info.error.kind == "notify-change-failed").then(|| view.room_info.clone())
    })?;
    assert_eq!(refused.error.detail, "weekend-trip 🏔️");
    assert_eq!(refused.notify, "all-messages");
    assert!(!refused.notify_busy);

    app.op(Op::LeaveRoom { room_id: None })?;
    let stayed = app.until("the leave failed", |view| {
        (view.room_info.error.kind == "leave-room-failed").then(|| view.clone())
    })?;
    assert_eq!(stayed.room_info.error.detail, "weekend-trip 🏔️");
    assert!(stayed.room_info.open);
    assert!(!stayed.room_info.leaving);
    assert!(listed(&stayed, TRIP));
    assert_eq!(stayed.toast.kind, "none");
    Ok(())
}

#[test]
fn a_long_room_name_wraps_in_the_error_of_a_leave_that_failed() -> Outcome {
    let name = word_longer_than_a_line();
    let app = App::launch(
        Demo::new()
            .with(ROOM_INFO, "leave-fails")
            .window(900, 760)
            .fixture(demo_data_naming_room(TRIP, &name)?),
    )?;
    app.select_room(TRIP)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.op(Op::LeaveRoom { room_id: None })?;
    app.until("the leave failed", |view| {
        (view.room_info.error.kind == "leave-room-failed").then_some(())
    })?;

    let error = app.holding_inside(ERROR, &["Text"])?;
    let sheet = app.element(SHEET)?;
    assert!(error.inside(&sheet), "{error:?} past {sheet:?}");
    Ok(())
}

#[test]
fn the_docked_pane_follows_two_room_switches_and_ignores_a_close_meant_for_the_dialog() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow").window(width, height))?;
    app.select_room(RUST)?;
    app.click(SHOW_THE_PANE)?;
    app.until("the pane on Rust", |view| {
        (view.room_info.placement == "pane" && view.room_info.room_id.as_deref() == Some(RUST))
            .then_some(())
    })?;

    app.select_room(TRIP)?;
    app.until("the pane on the trip", |view| {
        (view.room_info.placement == "pane" && view.room_info.room_id.as_deref() == Some(TRIP))
            .then_some(())
    })?;

    app.op(Op::CloseRoomInfo)?;
    app.select_room(MATRIX_HQ)?;
    let followed = app.until("the pane on Matrix HQ", |view| {
        (view.room_info.room_id.as_deref() == Some(MATRIX_HQ)).then(|| view.room_info.clone())
    })?;
    assert!(followed.open);
    assert_eq!(followed.placement, "pane");
    assert_eq!(followed.name.as_deref(), Some("Matrix HQ"));
    Ok(())
}

#[test]
fn the_docked_pane_shows_the_room_beside_its_chat() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    app.click(SHOW_THE_PANE)?;
    app.until("the pane's members and their avatars", |view| {
        (view.room_info.placement == "pane" && avatars_landing(&view.room_info)).then_some(())
    })?;
    app.golden_of("pane", "RoomInfoPane")
}

#[test]
fn the_rooms_avatar_opens_whole_over_a_short_sheet_and_closes_back_to_it() -> Outcome {
    let (width, height) = SHORT_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until_labelled(VIEW_AVATAR)?;
    app.key(TAB)?;
    ringed(&app, VIEW_AVATAR)?;
    app.key(ENTER)?;
    let avatar = views_picture(&app, "avatar", RUST_NAME)?;
    assert_eq!((avatar.source_width, avatar.source_height), AVATAR_SIZE);
    app.key(ESCAPE)?;
    closed(&app)?;
    assert!(app.view()?.room_info.open);
    ringed(&app, VIEW_AVATAR)?;

    app.click(VIEW_AVATAR)?;
    views_picture(&app, "avatar", RUST_NAME)?;
    Ok(())
}

#[test]
fn the_panes_avatar_opens_by_keyboard_and_gets_the_focus_back() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    app.click(SHOW_THE_PANE)?;
    app.until_labelled(VIEW_AVATAR)?;
    app.focus_composer()?;
    app.key(F6)?;
    ringed(&app, NOTIFICATIONS)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, VIEW_AVATAR)?;
    app.key(ENTER)?;
    views_picture(&app, "avatar", RUST_NAME)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    ringed(&app, VIEW_AVATAR)
}
