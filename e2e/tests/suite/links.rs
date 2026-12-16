use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, LINKS};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{MATRIX_HQ, RUST};
use u2dm_e2e::lookup::listed;
use u2dm_probe::command::{OpenRoomLink, ProbeCommand as Op};
use u2dm_probe::view::rooms::sheets::RoomPreviewDto;

const WASM: &str = "!rust-wasm:demo.local";
const WASM_ADDRESS: &str = "#rust-wasm:demo.local";
const CORE_TEAM: &str = "!matrix-core:demo.local";
const LINKED_MESSAGE: &str = "demo-rust-12";

fn open_link(app: &App, url: &str) -> Outcome {
    app.op(Op::OpenLink {
        url: url.to_owned(),
    })
    .map(drop)
}

fn previewed(preview: &RoomPreviewDto) -> Option<&str> {
    preview.room.as_ref().map(|room| room.room_id.as_str())
}

#[test]
fn links_open_a_room_and_a_message_and_preview_a_room_to_join_or_one_that_needs_an_invite()
-> Outcome {
    let app = App::launch(Demo::new().with(LINKS, "slow").window(900, 760))?;
    app.until("the room list", |view| {
        listed(view, MATRIX_HQ).then_some(())
    })?;
    open_link(&app, "https://matrix.to/#/%23matrix:demo.local")?;
    app.until_timeline("Matrix HQ open from its alias", |timeline| {
        (timeline.selected_room_id == MATRIX_HQ).then_some(())
    })?;

    app.op(Op::OpenRoomLink(OpenRoomLink {
        room_id: Some(RUST.to_owned()),
        event_id: Some(LINKED_MESSAGE.to_owned()),
        ..OpenRoomLink::default()
    }))?;
    app.until_timeline("Rust Programming open at the message", |timeline| {
        (timeline.selected_room_id == RUST
            && timeline.focus_event_id == LINKED_MESSAGE
            && timeline.anchor_index >= 0)
            .then_some(())
    })?;

    open_link(&app, "matrix:r/rust-wasm:demo.local?action=join")?;
    let looking_up = app.until("the preview looking the room up", |view| {
        (view.room_preview.status == "loading").then(|| view.room_preview.clone())
    })?;
    assert_eq!(looking_up.address.as_deref(), Some(WASM_ADDRESS));
    let preview = app.until("WebAssembly previewed", |view| {
        (view.room_preview.status == "loaded").then(|| view.room_preview.clone())
    })?;
    let room = preview
        .room
        .clone()
        .ok_or_else(|| Failure::new("the loaded preview names no room"))?;
    assert_eq!(room.room_id, WASM);
    assert_eq!(room.name, "WebAssembly");
    assert_eq!(room.membership, "outsider");
    assert_eq!(preview.access, "join");
    app.op(Op::JoinPreviewedRoom {
        address: WASM_ADDRESS.to_owned(),
    })?;
    app.until("WebAssembly joined", |view| {
        (view.room_preview.status == "closed" && listed(view, WASM)).then_some(())
    })?;
    app.until_timeline("WebAssembly open", |timeline| {
        (timeline.selected_room_id == WASM).then_some(())
    })?;

    open_link(
        &app,
        "https://matrix.to/#/!matrix-core:demo.local?via=demo.local",
    )?;
    let invite_only = app.until("Core Team previewed", |view| {
        (view.room_preview.status == "loaded" && previewed(&view.room_preview) == Some(CORE_TEAM))
            .then(|| view.room_preview.clone())
    })?;
    assert_eq!(invite_only.access, "invite-only");
    assert_eq!(
        invite_only.room.and_then(|room| room.join_rule).as_deref(),
        Some("invite")
    );
    Ok(())
}

#[test]
fn join_a_room_refuses_a_word_and_previews_an_address_on_the_compact_layout() -> Outcome {
    let app = App::launch(Demo::new().with(LINKS, "slow").window(700, 900))?;
    app.until("the room list", |view| {
        listed(view, MATRIX_HQ).then_some(())
    })?;
    app.op(Op::OpenRoomFinder)?;
    let finder = app.until("the room finder", |view| {
        view.room_preview.entry.then(|| view.room_preview.clone())
    })?;
    assert_eq!(finder.status, "idle");

    app.op(Op::FindRoom {
        address: "rust".to_owned(),
    })?;
    let refused = app.until("rust refused as an address", |view| {
        (view.room_preview.error.kind != "none").then(|| view.room_preview.clone())
    })?;
    assert_eq!(refused.error.kind, "room-address-invalid");
    assert_eq!(refused.status, "idle");

    app.op(Op::FindRoom {
        address: "#matrix-dev:demo.local".to_owned(),
    })?;
    app.until("the address looked up", |view| {
        (view.room_preview.status == "loading").then_some(())
    })?;
    let found = app.until("Matrix Dev previewed", |view| {
        (view.room_preview.status == "loaded").then(|| view.room_preview.clone())
    })?;
    assert!(found.entry);
    assert_eq!(
        found.room.map(|room| room.name).as_deref(),
        Some("Matrix Dev")
    );
    Ok(())
}

#[test]
fn a_failed_preview_loads_on_retry_a_refused_join_stays_inline_and_an_unknown_alias_is_missing()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(LINKS, "preview-fails,join-fails")
            .window(900, 760),
    )?;
    app.until("the room list", |view| {
        listed(view, MATRIX_HQ).then_some(())
    })?;
    open_link(&app, "matrix:r/rust-wasm:demo.local")?;
    let failed = app.until("the first preview failed", |view| {
        (view.room_preview.status == "failed").then(|| view.room_preview.clone())
    })?;
    assert_eq!(failed.error.kind, "room-preview-failed");
    app.op(Op::RetryRoomPreview)?;
    app.until("the retry loaded", |view| {
        (view.room_preview.status == "loaded" && previewed(&view.room_preview) == Some(WASM))
            .then_some(())
    })?;

    app.op(Op::JoinPreviewedRoom {
        address: WASM_ADDRESS.to_owned(),
    })?;
    let refused = app.until("the join refused inline", |view| {
        (view.room_preview.error.kind != "none").then(|| view.clone())
    })?;
    assert_eq!(refused.room_preview.error.kind, "join-room-failed");
    assert_eq!(refused.room_preview.status, "loaded");
    assert_eq!(refused.toast.kind, "none");
    assert!(!listed(&refused, WASM));

    open_link(&app, "https://matrix.to/#/%23nope:demo.local")?;
    app.until("the unknown alias's first preview failed", |view| {
        (view.room_preview.status == "failed"
            && view.room_preview.address.as_deref() == Some("#nope:demo.local"))
        .then_some(())
    })?;
    app.op(Op::RetryRoomPreview)?;
    let missing = app.until("the unknown alias missing", |view| {
        (view.room_preview.status == "missing").then(|| view.room_preview.clone())
    })?;
    assert_eq!(missing.error.kind, "room-not-found");
    assert_eq!(missing.room, None);
    Ok(())
}
