use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, UPGRADES};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{FRONTEND, RETRO};
use u2dm_e2e::lookup::listed;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::UpgradeDto;

const RETRO_NEXT: &str = "!retro-next:demo.local";
const FRONTEND_OLD: &str = "!frontend-old:demo.local";

fn upgrade_of(view: &ViewDto, room_id: &str) -> Option<UpgradeDto> {
    (view.upgrade.room_id.as_deref() == Some(room_id)).then(|| view.upgrade.clone())
}

fn service_kinds(app: &App, room_id: &str) -> Result<Vec<String>, Failure> {
    app.until_timeline(&format!("{room_id} open"), |timeline| {
        (timeline.selected_room_id == room_id && !timeline.rows.is_empty()).then(|| {
            timeline
                .rows
                .iter()
                .filter(|row| row.service_kind != "none")
                .map(|row| row.service_kind.clone())
                .collect()
        })
    })
}

#[test]
fn joining_across_an_upgrade_opens_the_other_room_and_the_replaced_one_leaves_the_list() -> Outcome
{
    let app = App::launch(Demo::new().with(UPGRADES, "slow").window(900, 760))?;
    app.select_room(RETRO)?;
    let banner = app.until("Retro Gaming's banner", |view| upgrade_of(view, RETRO))?;
    assert_eq!(banner.successor, "join");
    assert_eq!(banner.successor_id.as_deref(), Some(RETRO_NEXT));
    app.focus_composer()?;
    app.golden_of("banner", "UpgradeBanner")?;

    app.op(Op::JoinSuccessor { room_id: None })?;
    app.until("joining the new room", |view| {
        upgrade_of(view, RETRO).filter(|upgrade| upgrade.successor == "joining")
    })?;
    let joined = app.until("the new room open", |view| {
        upgrade_of(view, RETRO_NEXT).map(|upgrade| (upgrade, view.clone()))
    })?;
    assert_eq!(joined.0.predecessor, "open");
    assert_eq!(joined.0.predecessor_id.as_deref(), Some(RETRO));
    assert!(listed(&joined.1, RETRO_NEXT));
    assert!(!listed(&joined.1, RETRO));
    service_kinds(&app, RETRO_NEXT)?;

    app.op(Op::SelectRoom {
        room_id: RETRO.to_owned(),
    })?;
    let old = app.until("the replaced room open again", |view| {
        upgrade_of(view, RETRO)
    })?;
    assert_eq!(old.successor, "open");
    assert!(service_kinds(&app, RETRO)?.contains(&"room-upgraded".to_owned()));

    app.select_room(FRONTEND)?;
    let creation = app.until("Frontend Guild's link back", |view| {
        upgrade_of(view, FRONTEND)
    })?;
    assert_eq!(creation.predecessor, "join");
    assert_eq!(creation.predecessor_id.as_deref(), Some(FRONTEND_OLD));
    assert!(service_kinds(&app, FRONTEND)?.contains(&"upgraded-room-created".to_owned()));

    app.op(Op::JoinPredecessor { room_id: None })?;
    app.until("joining the old room", |view| {
        upgrade_of(view, FRONTEND).filter(|upgrade| upgrade.predecessor == "joining")
    })?;
    let continued = app.until("the old room open", |view| {
        upgrade_of(view, FRONTEND_OLD).map(|upgrade| (upgrade, view.clone()))
    })?;
    assert_eq!(continued.0.successor, "open");
    assert!(!listed(&continued.1, FRONTEND_OLD));
    assert!(listed(&continued.1, FRONTEND));
    app.until_timeline("the old room's timeline", |timeline| {
        (timeline.selected_room_id == FRONTEND_OLD).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_refused_join_across_an_upgrade_says_so_in_a_toast_either_way() -> Outcome {
    let app = App::launch(Demo::new().with(UPGRADES, "join-fails").window(900, 760))?;
    app.select_room(RETRO)?;
    app.until("Retro Gaming's banner", |view| upgrade_of(view, RETRO))?;
    app.op(Op::JoinSuccessor { room_id: None })?;
    let toast = app.until("the join refused", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.kind, "join-new-room-failed");
    assert_eq!(toast.detail.as_deref(), Some("Retro Gaming"));
    let kept = app.until("the banner offering the join again", |view| {
        upgrade_of(view, RETRO)
            .filter(|upgrade| upgrade.successor == "join")
            .map(|_| view.clone())
    })?;
    assert!(listed(&kept, RETRO));

    app.op(Op::DismissToast)?;
    app.select_room(FRONTEND)?;
    app.until("Frontend Guild's link back", |view| {
        upgrade_of(view, FRONTEND)
    })?;
    app.op(Op::JoinPredecessor { room_id: None })?;
    let toast = app.until("the join refused", |view| {
        (view.toast.kind != "none").then(|| view.toast.clone())
    })?;
    assert_eq!(toast.kind, "join-old-room-failed");
    assert_eq!(toast.detail.as_deref(), Some("Frontend Guild"));
    app.until("the link back offering the join again", |view| {
        upgrade_of(view, FRONTEND)
            .filter(|upgrade| upgrade.predecessor == "join")
            .map(drop)
    })?;
    Ok(())
}
