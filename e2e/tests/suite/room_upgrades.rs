use std::time::{Duration, Instant};

use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_EDIT, ROOM_INFO, UPGRADES, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{BOOK, CATS, FRONTEND, MUSIC, RETRO, RUST, SPACE_SOCIAL, SQUARE};
use u2dm_e2e::key::{ENTER, ESCAPE, SHIFT, SPACE, TAB};
use u2dm_e2e::lookup::{listed, plain};
use u2dm_e2e::room_form::{
    BACK, CANCEL, CARD, FORM, NAME, PANE, SAVE, SHEET_WINDOW, SWITCH, WIDE_ENOUGH_FOR_THE_PANE,
    back, control, edit, fill, form_where, open_form, open_space_form, past_a_harmless_command,
    press, refused, show_page, show_pane, shown_buttons, take_the_pointer_away, until_button,
    until_closed, until_page, until_pane_of,
};
use u2dm_e2e::sidebar::guards_presses;
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::{RoomEditDto, UpgradeDto, UpgradeInvitesDto};

const RETRO_NEXT: &str = "!retro-next:demo.local";
const FRONTEND_OLD: &str = "!frontend-old:demo.local";
const UPGRADED: &str = "!upgraded-1:demo.local";

const VERSION: &str = "version";
const VERSION_11: &str = "Room version: 11";
const VERSION_12: &str = "Room version: 12";
const UPGRADE: &str = "Upgrade the room...";
const UPGRADING: &str = "Upgrading the room...";
const QUESTION: &str = "Upgrade to version 12?";
const ONLY_OWNER: &str = "You become the only owner of the new room. Admins stay admins.";
const INVITE_MEMBERS: &str = "Invite members";
const CONFIRM: &str = "Upgrade room";
const NOT_YOURS: &str = "You do not have permission to upgrade this room";
const UNCHECKED: &str = "Could not check the default version of your homeserver";
const SAVE_FIRST: &str = "Save your other changes to this room before you upgrade it";
const STOP: &str = "Stop inviting members";
const INVITE_AGAIN: &str = "Invite them again";
const DISMISS: &str = "Dismiss";
const BANNER: &str = "UpgradeInvitesBanner";

const ROOM_UPGRADED: &str = "demo: the room is upgraded";
const INVITED: &str = "demo: inviting someone";
const INVITES_LIMITED: &str = "demo: the homeserver limits the invites";
const NOT_OFFERED: &str = "no upgrade is offered for the room";
const OTHER_MEMBERS_OF_CATS: usize = 50;
const LATE_PRESS_TRIES: usize = 5;
const INVITES_TAKE_AT_MOST: Duration = Duration::from_secs(20);
const SECOND_PRESS: Duration = Duration::from_millis(300);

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

fn launch(flags: &str) -> Result<App, Failure> {
    let (width, height) = SHEET_WINDOW;
    let demo = Demo::new().window(width, height);
    App::launch(if flags.is_empty() {
        demo
    } else {
        demo.with(UPGRADES, flags)
    })
}

fn open_version(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    show_page(app, VERSION)?;
    form_where(app, "the default version", |form| {
        form.version.default.is_some()
    })
}

fn until_upgrade(app: &App, state: &str) -> Result<RoomEditDto, Failure> {
    form_where(app, &format!("an upgrade {state}"), |form| {
        form.version.upgrade == state
    })
}

fn asked(app: &App) -> Result<bool, Failure> {
    Ok(app.labelled(QUESTION)?.iter().any(Element::shown))
}

fn ask(app: &App) -> Outcome {
    press(app, UPGRADE)?;
    app.until_labelled(QUESTION).map(drop)
}

fn until_not_asked(app: &App) -> Outcome {
    app.until_inspected("the question taken back", |app| {
        Ok((!asked(app)?).then_some(()))
    })
}

fn upgrade(app: &App) -> Outcome {
    ask(app)?;
    press(app, CONFIRM)
}

fn upgrade_cats(app: &App) -> Outcome {
    open_version(app, CATS)?;
    upgrade(app)
}

fn until_the_new_room_is_open(app: &App) -> Result<ViewDto, Failure> {
    app.until("the new room open", |view| {
        upgrade_of(view, UPGRADED).map(|_| view.clone())
    })
}

fn invites_where(
    app: &App,
    what: &str,
    mut hold: impl FnMut(&UpgradeInvitesDto) -> bool,
) -> Result<UpgradeInvitesDto, Failure> {
    app.until(what, |view| {
        Some(view.upgrade_invites.clone()).filter(|invites| hold(invites))
    })
}

fn until_no_invites(app: &App) -> Outcome {
    invites_where(app, "no invites on their way", |invites| {
        invites.stage == "none"
    })
    .map(drop)
}

fn until_presses_are_taken(app: &App) -> Outcome {
    app.until_inspected("the banner taking presses", |app| {
        Ok((!guards_presses(app)?).then_some(()))
    })
}

fn invites_members(app: &App) -> Result<bool, Failure> {
    Ok(control(app, SWITCH, INVITE_MEMBERS)?.checked)
}

#[test]
fn upgrading_a_room_asks_first_then_opens_the_new_one_and_invites_its_members() -> Outcome {
    let app = launch("slow")?;
    open_form(&app, CATS)?;
    back_to_its_row(&app, VERSION_11)?;
    press(&app, VERSION_11)?;
    let page = until_upgrade(&app, "offered")?;
    assert_eq!(page.version.present, "11");
    assert_eq!(page.version.default.as_deref(), Some("12"));
    assert!(page.version.makes_you_the_only_owner);
    ringed(&app, BACK)?;
    take_the_pointer_away(&app)?;
    app.golden_of("version", CARD)?;

    ask(&app)?;
    app.until_labelled(ONLY_OWNER)?;
    assert!(invites_members(&app)?);
    take_the_pointer_away(&app)?;
    app.golden_of("question", CARD)?;
    press(&app, CANCEL)?;
    until_not_asked(&app)?;
    ask(&app)?;
    app.key(ESCAPE)?;
    until_not_asked(&app)?;
    until_page(&app, VERSION)?;
    assert!(!app.logged(ROOM_UPGRADED));

    upgrade(&app)?;
    until_upgrade(&app, "upgrading")?;
    until_button(&app, UPGRADING)?;
    let view = until_the_new_room_is_open(&app)?;
    assert!(view.room_edit.is_none() && !view.room_info.open);
    assert_eq!(view.toast.kind, "none");
    assert!(listed(&view, UPGRADED) && !listed(&view, CATS));
    assert_eq!(view.upgrade.predecessor, "open");
    assert_eq!(view.upgrade.predecessor_id.as_deref(), Some(CATS));
    let social = view
        .directory
        .spaces
        .iter()
        .find(|space| space.id == SPACE_SOCIAL)
        .ok_or_else(|| Failure::new("Social is not listed"))?;
    assert!(social.child_room_ids.iter().any(|id| id == UPGRADED));
    assert!(!social.child_room_ids.iter().any(|id| id == CATS));

    until_no_invites(&app)?;
    announced(&app, "Members invited")?;
    assert_eq!(app.logged_times(INVITED), OTHER_MEMBERS_OF_CATS);
    assert_eq!(app.logged_times(ROOM_UPGRADED), 1);

    let new = open_version(&app, UPGRADED)?;
    assert_eq!(new.version.present, "12");
    assert_eq!(new.version.upgrade, "none-newer");
    let you = new.roles.rows.iter().find(|row| row.role.is_some());
    assert!(you.is_none_or(|row| row.role.as_deref() == Some("owner")));
    assert!(shown_buttons(&app, UPGRADE)?.is_empty());
    Ok(())
}

fn back_to_its_row(app: &App, row: &str) -> Outcome {
    show_page(app, VERSION)?;
    back(app)?;
    ringed(app, row)
}

#[test]
fn the_old_room_stays_open_until_the_homeserver_is_done_with_the_upgrade() -> Outcome {
    let app = launch("answer-late")?;
    upgrade_cats(&app)?;
    let view = app.until("the new room in the list and the old one open", |view| {
        let waits = upgrade_of(view, CATS).is_some_and(|upgrade| upgrade.successor == "joining");
        (waits && listed(view, UPGRADED)).then(|| view.clone())
    })?;
    assert!(!listed(&view, CATS));
    let form = until_upgrade(&app, "upgrading")?;
    assert_eq!(form.room_id, CATS);
    assert_eq!(view.upgrade_invites.stage, "none");
    assert!(!app.logged(INVITED));
    let view = until_the_new_room_is_open(&app)?;
    assert!(view.room_edit.is_none());
    Ok(())
}

#[test]
fn a_room_anyone_can_join_invites_nobody_unless_you_ask_for_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let admin = Demo::new().with(USER_INFO, "admin").window(width, height);
    let app = App::launch(admin)?;
    open_version(&app, SQUARE)?;
    ask(&app)?;
    let switch = control(&app, SWITCH, INVITE_MEMBERS)?;
    assert!(!switch.checked);
    assert_eq!(
        switch.description.as_deref(),
        Some("Anyone can also join the new room without an invite")
    );
    app.click_element(&switch)?;
    app.until_inspected("the switch on", |app| {
        Ok(invites_members(app)?.then_some(()))
    })?;
    press(&app, CANCEL)?;
    until_not_asked(&app)?;

    upgrade(&app)?;
    let view = until_the_new_room_is_open(&app)?;
    assert_eq!(view.upgrade_invites.stage, "none");
    past_a_harmless_command(&app)?;
    assert!(!app.logged(INVITED));
    Ok(())
}

#[test]
fn people_who_could_not_be_invited_are_named_and_can_be_invited_again() -> Outcome {
    let app = launch("invites-blocked")?;
    upgrade_cats(&app)?;
    until_the_new_room_is_open(&app)?;
    let left = invites_where(&app, "the people left", |invites| invites.stage == "failed")?;
    assert_eq!(left.done, OTHER_MEMBERS_OF_CATS);
    assert_eq!(left.total, OTHER_MEMBERS_OF_CATS);
    assert_eq!(left.uninvited, OTHER_MEMBERS_OF_CATS / 4);
    assert_eq!(left.names.len(), 3);
    app.until_labelled("12 people could not be invited")?;
    let named: Vec<String> = left.names.iter().map(|name| plain(name)).collect();
    let sentence = format!("{} and 9 others", named.join(", "));
    app.until_inspected("their names", |app| {
        let texts = app.elements("Text")?;
        let named = texts
            .iter()
            .filter_map(|text| text.label.as_deref())
            .any(|label| plain(label) == sentence);
        Ok(named.then_some(()))
    })?;
    app.focus_composer()?;
    take_the_pointer_away(&app)?;
    app.golden_of("uninvited", BANNER)?;

    until_presses_are_taken(&app)?;
    app.double_click(&until_button(&app, INVITE_AGAIN)?)?;
    until_no_invites(&app)?;
    announced(&app, "Members invited")?;
    assert_eq!(app.logged_times(INVITED), OTHER_MEMBERS_OF_CATS);
    Ok(())
}

fn last_seen_inviting(app: &App) -> Result<Instant, Failure> {
    let started = Instant::now();
    let mut seen = started;
    while started.elapsed() < INVITES_TAKE_AT_MOST {
        let asked = Instant::now();
        if app.view()?.upgrade_invites.stage == "failed" {
            return Ok(seen);
        }
        seen = asked;
    }
    Err(Failure::new("the invites never came to an end"))
}

#[test]
fn a_press_meant_for_stop_does_not_dismiss_the_people_left() -> Outcome {
    for _ in 0..LATE_PRESS_TRIES {
        let app = launch("invites-blocked")?;
        upgrade_cats(&app)?;
        until_the_new_room_is_open(&app)?;
        until_button(&app, STOP)?;
        let inviting = last_seen_inviting(&app)?;
        press(&app, DISMISS)?;
        if inviting.elapsed() > SECOND_PRESS {
            continue;
        }
        past_a_harmless_command(&app)?;
        assert_eq!(app.view()?.upgrade_invites.stage, "failed");
        return Ok(());
    }
    Err(Failure::new(format!(
        "none of {LATE_PRESS_TRIES} presses came soon enough after the last invite"
    )))
}

#[test]
fn the_people_left_can_be_dismissed_and_the_others_stay_invited() -> Outcome {
    let app = launch("invites-blocked")?;
    upgrade_cats(&app)?;
    until_the_new_room_is_open(&app)?;
    invites_where(&app, "the people left", |invites| invites.stage == "failed")?;
    let sent = app.logged_times(INVITED);
    until_presses_are_taken(&app)?;
    press(&app, DISMISS)?;
    until_no_invites(&app)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.logged_times(INVITED), sent);
    Ok(())
}

#[test]
fn inviting_members_can_be_stopped() -> Outcome {
    let app = launch("invites-slow")?;
    upgrade_cats(&app)?;
    until_the_new_room_is_open(&app)?;
    let first = invites_where(&app, "the first invites", |invites| {
        invites.stage == "inviting" && invites.done > 0
    })?;
    assert_eq!(first.total, OTHER_MEMBERS_OF_CATS);
    assert_eq!(first.uninvited, 0);
    press(&app, STOP)?;
    until_no_invites(&app)?;
    assert!(app.composer_focused()?);
    let sent = app.logged_times(INVITED);
    assert!(sent < OTHER_MEMBERS_OF_CATS);
    app.op(Op::RetryUpgradeInvites { room_id: None })?;
    app.until_handled("nobody left to invite", "RetryUpgradeInvites")?;
    until_no_invites(&app)?;
    assert!(app.logged_times(INVITED) <= sent + 1);
    Ok(())
}

#[test]
fn a_limit_on_invites_is_waited_out_while_the_others_are_invited() -> Outcome {
    let app = launch("invites-limited")?;
    upgrade_cats(&app)?;
    until_the_new_room_is_open(&app)?;
    let limited = invites_where(&app, "the long wait", |invites| invites.stage == "limited")?;
    assert_eq!(limited.done, OTHER_MEMBERS_OF_CATS - 1);
    assert_eq!(limited.uninvited, 0);
    assert_eq!(app.logged_times(INVITES_LIMITED), 2);
    app.until_labelled("Inviting members, 49 of 50")?;
    app.until_labelled("Your homeserver limits how fast people can be invited")?;
    Ok(())
}

#[test]
fn an_upgrade_that_fails_says_so_on_its_page_and_changes_nothing() -> Outcome {
    for (flag, kind, words) in [
        ("upgrade-fails", "room-upgrade-failed", "Could not upgrade"),
        (
            "upgrade-refused",
            "room-upgrade-refused",
            "Your homeserver does not let you upgrade",
        ),
    ] {
        let app = launch(flag)?;
        upgrade_cats(&app)?;
        let page = refused(&app, kind)?;
        assert_eq!(page.page_error.detail, "cat tax 🐈");
        app.until_labelled(&format!("{words} cat tax 🐈"))?;
        until_upgrade(&app, "offered")?;
        until_not_asked(&app)?;
        assert!(listed(&app.view()?, CATS) && !app.logged(ROOM_UPGRADED));
        ask(&app)?;
    }
    Ok(())
}

#[test]
fn an_upgrade_refused_once_its_page_is_closed_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(UPGRADES, "slow,upgrade-refused")
            .pace(1.0)
            .window(width, height),
    )?;
    upgrade_cats(&app)?;
    until_upgrade(&app, "upgrading")?;
    back(&app)?;
    app.until("the refusal in a toast", |view| {
        (view.toast.kind == "room-upgrade-refused").then_some(())
    })?;
    assert_eq!(until_page(&app, FORM)?.page_error.kind, "none");
    Ok(())
}

#[test]
fn members_that_do_not_load_keep_the_room_from_being_upgraded() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let unread = Demo::new()
        .with(ROOM_INFO, "roster-fails")
        .window(width, height);
    let app = App::launch(unread)?;
    app.select_room(CATS)?;
    app.op(Op::EditRoom { room_id: None })?;
    form_where(&app, "the form", |form| form.room_id == CATS)?;
    show_page(&app, VERSION)?;
    until_upgrade(&app, "offered")?;
    let with_invites = Op::UpgradeRoom {
        room_id: None,
        invites_members: true,
    };
    app.op(with_invites.clone())?;
    refused(&app, "room-upgrade-members-unknown")?;
    until_upgrade(&app, "offered")?;
    assert!(!app.logged(ROOM_UPGRADED));

    app.op(with_invites)?;
    until_the_new_room_is_open(&app)?;
    until_no_invites(&app)?;
    assert_eq!(app.logged_times(INVITED), OTHER_MEMBERS_OF_CATS);
    Ok(())
}

#[test]
fn a_space_that_does_not_take_the_new_room_is_named_in_a_toast() -> Outcome {
    let app = launch("spaces-fail")?;
    upgrade_cats(&app)?;
    let view = until_the_new_room_is_open(&app)?;
    assert_eq!(view.toast.kind, "upgraded-room-not-added");
    assert_eq!(view.toast.detail.as_deref(), Some("Social"));
    assert!(listed(&view, UPGRADED));
    Ok(())
}

#[test]
fn an_upgrade_that_never_lists_stays_on_its_way_and_is_not_sent_twice() -> Outcome {
    let app = launch("no-echo")?;
    upgrade_cats(&app)?;
    app.until_logged("the upgrade accepted", ROOM_UPGRADED)?;
    press(&app, UPGRADING)?;
    app.op(Op::UpgradeRoom {
        room_id: None,
        invites_members: true,
    })?;
    past_a_harmless_command(&app)?;
    until_upgrade(&app, "upgrading")?;
    assert!(!asked(&app)?);
    assert_eq!(app.logged_times(ROOM_UPGRADED), 1);
    take_the_pointer_away(&app)?;
    app.golden_of("upgrading", CARD)?;
    press(&app, BACK)?;
    press(&app, CANCEL)?;
    until_closed(&app)?;
    edit(&app, CATS)?;
    show_page(&app, VERSION)?;
    until_upgrade(&app, "upgrading").map(drop)
}

#[test]
fn whoever_moved_on_is_not_pulled_into_the_new_room() -> Outcome {
    let app = launch("slow")?;
    upgrade_cats(&app)?;
    until_upgrade(&app, "upgrading")?;
    app.select_room(RUST)?;
    app.until("the new room listed", |view| {
        listed(view, UPGRADED).then_some(())
    })?;
    past_a_harmless_command(&app)?;
    let view = app.view()?;
    assert_eq!(view.upgrade.room_id.as_deref(), Some(RUST));
    assert_eq!(view.upgrade_invites.stage, "none");
    assert!(view.room_edit.is_none());
    app.until_logged_times("everyone invited", INVITED, OTHER_MEMBERS_OF_CATS)?;
    app.op(Op::SelectRoom {
        room_id: CATS.to_owned(),
    })?;
    app.until("the old room leading to the new one", |view| {
        upgrade_of(view, CATS).filter(|upgrade| upgrade.successor == "open")
    })?;
    Ok(())
}

#[test]
fn a_room_that_needs_no_upgrade_or_is_not_yours_offers_none() -> Outcome {
    for (flags, room_id, state, words) in [
        (
            "",
            BOOK,
            "none-newer",
            "The default version of your homeserver",
        ),
        ("", MUSIC, "not-yours", NOT_YOURS),
        ("", RETRO, "replaced", "This room has been replaced"),
        ("version-unknown", CATS, "unchecked", UNCHECKED),
    ] {
        let app = launch(flags)?;
        open_form(&app, room_id)?;
        show_page(&app, VERSION)?;
        until_upgrade(&app, state)?;
        app.until_labelled(words)?;
        let offered = shown_buttons(&app, UPGRADE)?;
        assert!(offered.iter().all(|button| !button.enabled), "{room_id}");
        assert_eq!(
            offered.len(),
            usize::from(state == "not-yours"),
            "{room_id}"
        );
        app.op(Op::UpgradeRoom {
            room_id: None,
            invites_members: false,
        })?;
        app.until_logged("no upgrade", NOT_OFFERED)?;
        assert!(!app.logged(ROOM_UPGRADED));
    }
    Ok(())
}

#[test]
fn a_space_has_no_version_to_upgrade() -> Outcome {
    let app = launch("")?;
    let form = open_space_form(&app, SPACE_SOCIAL)?;
    assert_eq!(form.version.upgrade, "none-newer");
    show_page(&app, "banned")?;
    back(&app)?;
    ringed(&app, "Banned people: 1")?;
    for version in [VERSION_11, VERSION_12] {
        assert!(app.labelled(version)?.is_empty());
    }
    Ok(())
}

#[test]
fn what_you_typed_is_saved_before_the_room_is_upgraded() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(ROOM_EDIT, "slow").window(width, height))?;
    open_form(&app, CATS)?;
    fill(&app, NAME, "cat tax office")?;
    show_page(&app, VERSION)?;
    until_upgrade(&app, "offered")?;
    app.until_labelled(SAVE_FIRST)?;
    assert!(!until_button(&app, UPGRADE)?.enabled);
    press(&app, UPGRADE)?;
    assert!(!asked(&app)?);
    back(&app)?;
    press(&app, SAVE)?;
    until_closed(&app)?;
    edit(&app, CATS)?;
    show_page(&app, VERSION)?;
    until_upgrade(&app, "offered")?;
    upgrade(&app)?;
    until_the_new_room_is_open(&app)?;
    app.until("the new name", |view| {
        let rooms = &view.directory.rooms;
        let new = rooms.iter().find(|room| room.id == UPGRADED)?;
        (new.name == "cat tax office").then_some(())
    })
}

#[test]
fn by_keyboard_the_question_is_answered_and_the_switch_turned() -> Outcome {
    let app = launch("slow,answer-late")?;
    open_form(&app, CATS)?;
    back_to_its_row(&app, VERSION_11)?;
    app.key(ENTER)?;
    until_upgrade(&app, "offered")?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, UPGRADE)?;
    app.key(ENTER)?;
    app.until_labelled(QUESTION)?;
    ringed(&app, CANCEL)?;
    app.key(TAB)?;
    ringed(&app, INVITE_MEMBERS)?;
    app.key(SPACE)?;
    app.until_inspected("the switch off", |app| {
        Ok((!invites_members(app)?).then_some(()))
    })?;
    app.key(TAB)?;
    ringed(&app, CONFIRM)?;
    app.key(ESCAPE)?;
    until_not_asked(&app)?;
    ringed(&app, UPGRADE)?;

    app.key(ENTER)?;
    app.until_labelled(QUESTION)?;
    assert!(invites_members(&app)?);
    app.key(TAB)?;
    app.key(SPACE)?;
    app.key(TAB)?;
    ringed(&app, CONFIRM)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, INVITE_MEMBERS)?;
    app.key(TAB)?;
    app.key(ENTER)?;
    until_upgrade(&app, "upgrading")?;
    ringed(&app, UPGRADING)?;
    let view = until_the_new_room_is_open(&app)?;
    assert_eq!(view.upgrade_invites.stage, "none");
    app.until_inspected("the keyboard in the composer", |app| {
        Ok(app.composer_focused()?.then_some(()))
    })?;
    Ok(())
}

#[test]
fn in_the_pane_the_new_room_takes_the_place_of_the_old_one() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    show_page(&app, VERSION)?;
    until_upgrade(&app, "offered")?;
    app.focus_composer()?;
    ask(&app)?;
    take_the_pointer_away(&app)?;
    app.golden_of("pane", PANE)?;
    press(&app, CONFIRM)?;
    until_the_new_room_is_open(&app)?;
    until_closed(&app)?;
    until_pane_of(&app, UPGRADED)?;
    assert!(app.composer_focused()?);
    app.until("the invited members", |view| {
        view.room_info
            .rows
            .iter()
            .any(|row| row.invited)
            .then_some(())
    })
}
