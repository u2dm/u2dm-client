use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{CREATE_ROOM, Demo};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{PRIYA, SPACE_MATRIX, SPACE_RUST};
use u2dm_e2e::lookup::listed;
use u2dm_probe::command::{CreateRoom, ProbeCommand as Op};

const CREATING: &str = "demo: creating a room";
const FIRST_CREATED: &str = "!created-1:demo.local";
const SECOND_CREATED: &str = "!created-2:demo.local";

fn create(app: &App, room: CreateRoom) -> Outcome {
    app.op(Op::CreateRoom(room)).map(drop)
}

fn in_the_rail(app: &App, space_id: &str) -> Outcome {
    app.until(&format!("{space_id} in the rail"), |view| {
        view.directory
            .spaces
            .iter()
            .any(|space| space.id == space_id)
            .then_some(())
    })
}

#[test]
fn a_new_room_is_created_slowly_opens_under_the_invite_dialog_and_priya_is_invited_with_a_message()
-> Outcome {
    let app = App::launch(Demo::new().with(CREATE_ROOM, "slow").window(900, 760))?;
    app.until("the room list", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::OpenCreateRoom)?;
    let form = app.until("the New room form", |view| {
        (view.create_room.status == "editing").then(|| view.create_room.clone())
    })?;
    assert_eq!(form.kind, "room");
    assert_eq!(form.parent, None);
    create(
        &app,
        CreateRoom {
            name: "Weekend hikes".to_owned(),
            topic: "Trails and meetups".to_owned(),
            ..CreateRoom::default()
        },
    )?;
    app.until("the room being created", |view| {
        (view.create_room.status == "creating" || app.logged(CREATING)).then_some(())
    })?;
    let created = app.until("the invite dialog over the new room", |view| {
        (view.invite_people.open && listed(view, FIRST_CREATED)).then(|| view.invite_people.clone())
    })?;
    assert_eq!(created.room_id.as_deref(), Some(FIRST_CREATED));
    assert_eq!(created.room_name.as_deref(), Some("Weekend hikes"));
    app.until_timeline("the new room open", |timeline| {
        (timeline.selected_room_id == FIRST_CREATED).then_some(())
    })?;

    app.op(Op::SearchPeople {
        query: "pri".to_owned(),
    })?;
    app.until("Priya found", |view| {
        view.invite_people
            .results
            .iter()
            .any(|person| person.user_id == PRIYA && person.state == "available")
            .then_some(())
    })?;
    app.op(Op::PickInvitee {
        user_id: PRIYA.to_owned(),
    })?;
    app.op(Op::SendInvites {
        reason: "Join us on Saturday".to_owned(),
    })?;
    let invited = app.until_logged("Priya invited", "demo: inviting someone")?;
    assert_eq!(invited.get("room_id"), Some(&Value::from(FIRST_CREATED)));
    assert_eq!(invited.get("user_id"), Some(&Value::from(PRIYA)));
    assert_eq!(
        invited.get("reason"),
        Some(&Value::from("Join us on Saturday"))
    );
    app.until("the invite dialog closed", |view| {
        (!view.invite_people.open).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_new_space_opens_in_the_rail_and_a_room_created_there_opens_inside_it() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.until("the room list", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::OpenCreateSpace)?;
    app.until("the New space form", |view| {
        (view.create_room.status == "editing" && view.create_room.kind == "space").then_some(())
    })?;
    create(
        &app,
        CreateRoom {
            name: "Hiking club".to_owned(),
            kind: "space".to_owned(),
            ..CreateRoom::default()
        },
    )?;
    let space = app.until("the new space open in the rail", |view| {
        (view.directory.space_id == FIRST_CREATED && view.invite_people.open).then(|| view.clone())
    })?;
    assert_eq!(space.directory.scope, "space");
    assert!(space.invite_people.is_space);
    assert_eq!(
        space
            .directory
            .spaces
            .first()
            .map(|first| first.name.as_str()),
        Some("Hiking club")
    );

    app.op(Op::CloseInvitePeople)?;
    app.op(Op::OpenCreateRoom)?;
    let form = app.until("the New room form inside the space", |view| {
        (view.create_room.status == "editing" && !view.invite_people.open)
            .then(|| view.create_room.clone())
    })?;
    assert_eq!(form.parent.as_deref(), Some("Hiking club"));
    create(
        &app,
        CreateRoom {
            name: "Trail talk".to_owned(),
            access: "space-members".to_owned(),
            ..CreateRoom::default()
        },
    )?;
    let inside = app.until("Trail talk listed inside the space", |view| {
        (view.directory.space_id == FIRST_CREATED && listed(view, SECOND_CREATED))
            .then(|| view.clone())
    })?;
    let rooms: Vec<&str> = inside
        .directory
        .rooms
        .iter()
        .map(|room| room.name.as_str())
        .collect();
    assert_eq!(rooms, ["Trail talk"]);
    app.until_timeline("Trail talk open", |timeline| {
        (timeline.selected_room_id == SECOND_CREATED).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_room_created_in_the_selected_space_waits_until_the_space_lists_it() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(CREATE_ROOM, "parent-late")
            .window(900, 760),
    )?;
    in_the_rail(&app, SPACE_RUST)?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_RUST.to_owned()),
    })?;
    app.until("Rust's rooms", |view| {
        (view.directory.space_id == SPACE_RUST).then_some(())
    })?;
    app.op(Op::OpenCreateRoom)?;
    let form = app.until("the New room form in Rust", |view| {
        (view.create_room.status == "editing").then(|| view.create_room.clone())
    })?;
    assert_eq!(form.parent.as_deref(), Some("Rust"));
    create(
        &app,
        CreateRoom {
            name: "Embedded Rust".to_owned(),
            access: "space-members".to_owned(),
            ..CreateRoom::default()
        },
    )?;
    let creating = app.until("the room created but not yet in Rust", |view| {
        (view.create_room.status == "creating").then(|| view.clone())
    })?;
    assert!(!listed(&creating, FIRST_CREATED));
    let done = app.until("Embedded Rust listed in Rust", |view| {
        (view.create_room.status == "closed" && listed(view, FIRST_CREATED)).then(|| view.clone())
    })?;
    assert_eq!(done.directory.space_id, SPACE_RUST);
    assert!(done.directory.spaces.iter().any(|space| {
        space.id == SPACE_RUST
            && space
                .child_room_ids
                .iter()
                .any(|child| child == FIRST_CREATED)
    }));
    app.until_timeline("Embedded Rust open", |timeline| {
        (timeline.selected_room_id == FIRST_CREATED).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_taken_and_an_unusable_address_are_refused_inline_and_a_room_the_space_cannot_hold_opens_in_all()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(CREATE_ROOM, "child-fails")
            .window(900, 760),
    )?;
    in_the_rail(&app, SPACE_MATRIX)?;
    app.op(Op::SelectSpace {
        space_id: Some(SPACE_MATRIX.to_owned()),
    })?;
    app.until("Matrix's rooms", |view| {
        (view.directory.space_id == SPACE_MATRIX).then_some(())
    })?;
    app.op(Op::OpenCreateRoom)?;
    app.until("the New room form in Matrix", |view| {
        (view.create_room.status == "editing").then_some(())
    })?;
    let lounge = |address: &str| CreateRoom {
        name: "Lounge".to_owned(),
        access: "public".to_owned(),
        address: address.to_owned(),
        ..CreateRoom::default()
    };
    create(&app, lounge("matrix"))?;
    let taken = app.until("the taken address refused", |view| {
        (view.create_room.error.kind != "none").then(|| view.create_room.clone())
    })?;
    assert_eq!(taken.status, "editing");
    assert_eq!(taken.error.kind, "room-address-taken");
    create(&app, lounge("bad name"))?;
    let unusable = app.until("the unusable address refused", |view| {
        (view.create_room.error.kind == "room-address-unusable").then(|| view.create_room.clone())
    })?;
    assert_eq!(unusable.status, "editing");

    create(&app, lounge("lounge"))?;
    let toast = app.until("the space refusing the room", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.kind, "add-to-space-failed");
    assert_eq!(toast.detail.as_deref(), Some("Matrix"));
    let opened = app.until("Lounge open under All", |view| {
        (view.directory.scope == "all"
            && listed(view, FIRST_CREATED)
            && view.create_room.status == "closed")
            .then(|| view.clone())
    })?;
    assert_eq!(opened.directory.space_id, "");
    app.until_timeline("Lounge open", |timeline| {
        (timeline.selected_room_id == FIRST_CREATED).then_some(())
    })?;
    Ok(())
}
