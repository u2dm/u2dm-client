use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, ROOM_BANNERS, ROOM_EDIT};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{RUST, SPACE_RUST, SPACE_RUST_WEB, SPACE_SOCIAL};
use u2dm_e2e::key::{DOWN, END, ENTER, ESCAPE, MENU};
use u2dm_e2e::room_form::{
    AVATAR_CHANGED, BANNER_CHANGED, BANNER_REMOVED, CANCEL, CARD, FIRST_AVATAR, FIRST_BANNER, NAME,
    NAME_CHANGED, NOTHING_TO_EDIT, PICK, REMOVE_BANNER, SAVE, TOPIC_CHANGED, changes_sent,
    choose_avatar, choose_banner, fill, form_where, press, refusals, shown_buttons, typed,
    until_band_pictured, until_button, until_closed, until_typed,
};
use u2dm_e2e::sidebar::{list_space, until_row_ringed};
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::SpaceDto;
use u2dm_probe::view::rooms::sheets::RoomEditDto;

const WINDOW: (u32, u32) = (900, 760);
const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
const SHOW_THE_PANE: &str = "Show the room info panel";
const TILE: &str = "SpaceTile";
const BEHIND_THE_DIALOG: &str = "SidebarSearch";
const EDIT_SPACE: &str = "Edit space...";
const EDIT_ROOM: &str = "Edit room";
const COPY_LINK: &str = "Copy link";
const DESCRIPTION: &str = "Description";
const ENTER_A_NAME: &str = "Enter a name";
const RUST_NAME: &str = "Rust";
const RUST_DESCRIPTION: &str = "Rooms for everyone who writes Rust";
const SOCIAL_NAME: &str = "Social";
const SOCIAL_BANNER: &str = "banner-social";
const NEW_NAME: &str = "Ferris & friends";
const NEW_DESCRIPTION: &str = "Ask **anything** about Rust";
const FIRST_ROW_OF_RUST: &str = "1 invite";
const WEB_ROW: &str = "Web, subspace, 2 rooms, 1 subspace, mentions you";
const RENAMED_WEB_ROW: &str = "Web 2, subspace, 2 rooms, 1 subspace, mentions you";
const ROWS_DOWN_TO_EDIT: usize = 3;

fn space<'a>(view: &'a ViewDto, space_id: &str) -> Result<&'a SpaceDto, Failure> {
    view.directory
        .spaces
        .iter()
        .find(|space| space.id == space_id)
        .ok_or_else(|| Failure::new(format!("{space_id} is not listed")))
}

fn until_tile(app: &App, name: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("{name}'s tile in the rail"), |app| {
        Ok(app.elements(TILE)?.into_iter().find(|tile| {
            tile.shown()
                && tile
                    .label
                    .as_deref()
                    .is_some_and(|label| label.starts_with(name))
        }))
    })
}

fn open_tile_menu(app: &App, name: &str) -> Outcome {
    app.hover(&until_tile(app, name)?)?;
    app.op(Op::ContextPress)?;
    until_button(app, COPY_LINK).map(drop)
}

fn until_form(app: &App, space_id: &str) -> Result<RoomEditDto, Failure> {
    form_where(app, "the form of the space", |form| {
        form.room_id == space_id
    })
}

fn edit_from_tile(app: &App, name: &str, space_id: &str) -> Result<RoomEditDto, Failure> {
    open_tile_menu(app, name)?;
    press(app, EDIT_SPACE)?;
    until_form(app, space_id)
}

fn past_a_harmless_command(app: &App) -> Outcome {
    app.op(Op::DismissToast)?;
    app.until_handled("the harmless command taken", "DismissToast")
}

#[test]
fn saving_a_space_shows_its_name_and_pictures_in_its_header_and_the_rail() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    list_space(&app, SPACE_RUST)?;
    app.click(&format!("Actions for the space {RUST_NAME}"))?;
    press(&app, EDIT_SPACE)?;
    let opened = until_form(&app, SPACE_RUST)?;
    assert!(opened.is_space);
    assert_eq!(opened.may_change, ["name", "topic", "avatar", "banner"]);
    until_typed(&app, NAME, RUST_NAME)?;
    until_typed(&app, DESCRIPTION, RUST_DESCRIPTION)?;
    ringed(&app, NAME)?;
    app.golden_of("form", CARD)?;

    fill(&app, NAME, NEW_NAME)?;
    fill(&app, DESCRIPTION, NEW_DESCRIPTION)?;
    choose_avatar(&app)?;
    choose_banner(&app)?;
    press(&app, SAVE)?;
    form_where(&app, "the form saving", |form| form.saving)?;
    let saved = until_closed(&app)?;
    let heading = &saved.directory.listed_space;
    assert_eq!(heading.name, NEW_NAME);
    assert_eq!(heading.banner.state, "ready");
    assert_eq!(heading.banner.mxc.as_deref(), Some(FIRST_BANNER));
    assert_eq!(space(&saved, SPACE_RUST)?.name, NEW_NAME);
    assert_eq!(saved.toast.kind, "none");
    assert_eq!(
        changes_sent(&app),
        [NAME_CHANGED, TOPIC_CHANGED, AVATAR_CHANGED, BANNER_CHANGED]
    );

    let again = edit_from_tile(&app, NEW_NAME, SPACE_RUST)?;
    assert_eq!(again.avatar.mxc.as_deref(), Some(FIRST_AVATAR));
    assert_eq!(again.banner.mxc.as_deref(), Some(FIRST_BANNER));
    until_typed(&app, NAME, NEW_NAME)?;
    until_typed(&app, DESCRIPTION, NEW_DESCRIPTION)?;
    press(&app, REMOVE_BANNER)?;
    press(&app, SAVE)?;
    let bare = until_closed(&app)?;
    assert_eq!(bare.directory.listed_space.banner.state, "none");
    assert_eq!(app.logged_times(BANNER_REMOVED), 1);
    Ok(())
}

#[test]
fn by_keyboard_a_subspace_is_renamed_from_its_row_which_has_the_keyboard_again() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    list_space(&app, SPACE_RUST)?;
    until_row_ringed(&app, FIRST_ROW_OF_RUST)?;
    app.key(DOWN)?;
    until_row_ringed(&app, WEB_ROW)?;
    app.key(MENU)?;
    until_button(&app, EDIT_SPACE)?;
    for _ in 0..ROWS_DOWN_TO_EDIT {
        app.key(DOWN)?;
    }
    app.key(ENTER)?;
    until_form(&app, SPACE_RUST_WEB)?;
    ringed(&app, NAME)?;
    app.key(END)?;
    app.type_text(" 2")?;
    until_typed(&app, NAME, "Web 2")?;
    app.key(ENTER)?;
    let saved = until_closed(&app)?;
    let renamed = saved
        .directory
        .space_rows
        .iter()
        .find(|row| row.id == SPACE_RUST_WEB)
        .map(|row| row.name.as_str());
    assert_eq!(renamed, Some("Web 2"));
    until_row_ringed(&app, RENAMED_WEB_ROW)
}

#[test]
fn a_space_is_not_saved_without_a_name() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    edit_from_tile(&app, SOCIAL_NAME, SPACE_SOCIAL)?;
    ringed(&app, NAME)?;
    fill(&app, NAME, "")?;
    app.until_labelled(ENTER_A_NAME)?;
    press(&app, SAVE)?;
    app.key(ENTER)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("SaveRoomEdit"), 0);

    fill(&app, NAME, "   ")?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "the blank name refused", |form| {
        !form.errors.is_empty()
    })?;
    assert_eq!(refusals(&refused), ["room-name-missing"]);
    assert!(changes_sent(&app).is_empty());

    fill(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    let saved = until_closed(&app)?;
    assert_eq!(space(&saved, SPACE_SOCIAL)?.name, NEW_NAME);
    assert_eq!(changes_sent(&app), [NAME_CHANGED]);
    Ok(())
}

#[test]
fn a_space_that_is_not_listed_is_edited_with_its_own_banner() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    list_space(&app, SPACE_RUST)?;
    edit_from_tile(&app, SOCIAL_NAME, SPACE_SOCIAL)?;
    let known = form_where(&app, "Social's own banner", |form| {
        form.banner.mxc.is_some()
    })?;
    assert_eq!(known.banner.mxc.as_deref(), Some(SOCIAL_BANNER));
    assert!(known.banner.removable);
    until_band_pictured(&app)?;

    choose_banner(&app)?;
    press(&app, SAVE)?;
    form_where(&app, "the form saving", |form| form.saving)?;
    let saved = until_closed(&app)?;
    assert_eq!(saved.directory.listed_space.id, SPACE_RUST);
    assert_eq!(saved.toast.kind, "none");
    list_space(&app, SPACE_SOCIAL)?;
    let listed = app.until("Social's chosen banner", |view| {
        let heading = &view.directory.listed_space;
        (heading.id == SPACE_SOCIAL && heading.banner.state == "ready").then(|| heading.clone())
    })?;
    assert_eq!(listed.banner.mxc.as_deref(), Some(FIRST_BANNER));
    Ok(())
}

#[test]
fn a_description_the_homeserver_refuses_is_named_in_the_form_and_kept() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "topic-too-long")
            .window(width, height),
    )?;
    edit_from_tile(&app, RUST_NAME, SPACE_RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    fill(&app, DESCRIPTION, NEW_DESCRIPTION)?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "the refusal and the new name", |form| {
        !form.errors.is_empty() && !form.saving
    })?;
    assert_eq!(refusals(&refused), ["space-description-too-long"]);
    assert_eq!(refused.name, NEW_NAME);
    app.until_labelled("The description is too long")?;
    assert_eq!(typed(&app, DESCRIPTION)?, NEW_DESCRIPTION);
    Ok(())
}

#[test]
fn a_description_refused_after_the_form_is_cancelled_says_so_in_a_toast() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,topic-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    edit_from_tile(&app, RUST_NAME, SPACE_RUST)?;
    fill(&app, DESCRIPTION, NEW_DESCRIPTION)?;
    press(&app, SAVE)?;
    press(&app, CANCEL)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "space-description-change-failed").then(|| view.clone())
    })?;
    assert_eq!(toasted.toast.detail.as_deref(), Some(RUST_NAME));
    assert!(toasted.room_edit.is_none());
    Ok(())
}

#[test]
fn a_click_outside_keeps_a_spaces_form_and_escape_drops_it() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    edit_from_tile(&app, SOCIAL_NAME, SPACE_SOCIAL)?;
    fill(&app, NAME, NEW_NAME)?;
    app.click_element(&app.element(BEHIND_THE_DIALOG)?)?;
    past_a_harmless_command(&app)?;
    assert!(app.view()?.room_edit.is_some());
    assert_eq!(typed(&app, NAME)?, NEW_NAME);

    app.key(ESCAPE)?;
    let kept = until_closed(&app)?;
    assert_eq!(space(&kept, SPACE_SOCIAL)?.name, SOCIAL_NAME);
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn without_any_power_a_spaces_menu_does_not_offer_to_edit_it() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "no-permission")
            .window(width, height),
    )?;
    open_tile_menu(&app, SOCIAL_NAME)?;
    let menu = app.until("Social's menu", |view| view.room_menu.clone())?;
    assert_eq!(menu.room_id, SPACE_SOCIAL);
    assert!(!menu.may_edit);
    assert!(shown_buttons(&app, EDIT_SPACE)?.is_empty());
    app.op(Op::EditRoom {
        room_id: Some(SPACE_SOCIAL.to_owned()),
    })?;
    app.until_logged("the edit refused", NOTHING_TO_EDIT)?;
    assert!(app.view()?.room_edit.is_none());
    Ok(())
}

#[test]
fn a_space_you_are_no_longer_in_closes_its_form() -> Outcome {
    let (width, height) = WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    edit_from_tile(&app, SOCIAL_NAME, SPACE_SOCIAL)?;
    fill(&app, NAME, NEW_NAME)?;
    app.op(Op::OpenLeaveSpace {
        space_id: SPACE_SOCIAL.to_owned(),
    })?;
    app.until("the space offered to leave", |view| {
        view.leave_space.standing.is_some().then_some(())
    })?;
    app.op(Op::LeaveSpace {
        space_id: SPACE_SOCIAL.to_owned(),
        with_rooms: false,
    })?;
    let left = until_closed(&app)?;
    assert!(space(&left, SPACE_SOCIAL).is_err());
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn editing_a_space_drops_a_rooms_unfinished_edit() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    app.click(SHOW_THE_PANE)?;
    press(&app, EDIT_ROOM)?;
    form_where(&app, "the form of the room", |form| form.room_id == RUST)?;
    fill(&app, NAME, NEW_NAME)?;

    edit_from_tile(&app, SOCIAL_NAME, SPACE_SOCIAL)?;
    until_typed(&app, NAME, SOCIAL_NAME)?;
    ringed(&app, NAME)?;
    press(&app, CANCEL)?;
    let kept = until_closed(&app)?;
    assert_eq!(kept.room_info.placement, "pane");
    until_button(&app, EDIT_ROOM)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}
