use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, ROOM_BANNERS, ROOM_EDIT};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{MATRIX_HQ, RUST, SARAH_DM, TRIP};
use u2dm_e2e::key::{CONTROL, END, ENTER, ESCAPE, SHIFT, TAB};
use u2dm_e2e::lookup::room;
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::{ProbeCommand as Op, SaveRoomEdit};
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::RoomEditDto;

const SHEET_WINDOW: (u32, u32) = (900, 760);
const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
const SHOW_THE_PANE: &str = "Show the room info panel";
const CARD: &str = "DialogCard";
const PANE: &str = "RoomInfoPane";
const BAND: &str = "BannerImage";
const PICTURE: &str = "Image";
const BUTTON: &str = "Button";
const TEXT_INPUT: &str = "TextInput";
const TEXT_AREA: &str = "TextArea";
const FOCUS_RING: &str = "FocusRing";
const ROOM_ROW: &str = "RoomRow";
const BEHIND_THE_DIALOG: &str = "SidebarSearch";
const EDIT_ROOM: &str = "Edit room";
const EDIT_FROM_THE_MENU: &str = "Edit room...";
const NAME: &str = "Name";
const TOPIC: &str = "Topic";
const SAVE: &str = "Save";
const CANCEL: &str = "Cancel";
const CHOOSE_AVATAR: &str = "Choose avatar...";
const REMOVE_AVATAR: &str = "Remove avatar";
const CHOOSE_BANNER: &str = "Choose banner...";
const REMOVE_BANNER: &str = "Remove banner";
const PICKED_FILE: &str = "assets/demo/banner-book-club.png";
const PICK: &str = "pick=assets/demo/banner-book-club.png";
const FIRST_AVATAR: &str = "mxc://demo.local/avatar-upload-1";
const FIRST_BANNER: &str = "mxc://demo.local/banner-upload-1";
const RUST_NAME: &str = "Rust Programming";
const MATRIX_HQ_NAME: &str = "Matrix HQ";
const SARAH_NAME: &str = "Sarah Chen";
const TRIP_ROW: &str = "weekend-trip 🏔️";
const NEW_NAME: &str = "Rust & friends";
const NEW_TOPIC: &str = "Ask **anything** about Rust";
const NAME_CHANGED: &str = "demo: the room's name is changed";
const TOPIC_CHANGED: &str = "demo: the room's topic is changed";
const AVATAR_CHANGED: &str = "demo: the room's picture is changed";
const AVATAR_REMOVED: &str = "demo: the room's picture is removed";
const BANNER_CHANGED: &str = "demo: the room's banner is changed";
const CHANGE_REFUSED: &str = "failed to change the room";
const FIELD_INSET: f64 = 12.0;
const LEEWAY: f64 = 1.0;
const SCROLL_DOWN_A_LITTLE: f64 = -40.0;
const EVERY_CHANGE: [&str; 5] = [
    NAME_CHANGED,
    TOPIC_CHANGED,
    AVATAR_CHANGED,
    AVATAR_REMOVED,
    BANNER_CHANGED,
];

fn form_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&RoomEditDto) -> bool,
) -> Result<RoomEditDto, Failure> {
    app.until(what, |view| {
        view.room_edit.clone().filter(|form| holds(form))
    })
}

fn until_closed(app: &App) -> Result<ViewDto, Failure> {
    app.until("the form closed", |view| {
        view.room_edit.is_none().then(|| view.clone())
    })
}

fn open_info(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the room info", |view| {
        (view.room_info.open && view.room_info.room_id.as_deref() == Some(room_id)).then_some(())
    })
}

fn edit(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    app.click_element(&until_button(app, EDIT_ROOM)?)?;
    form_where(app, "the form", |form| form.room_id == room_id)
}

fn open_form(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    open_info(app, room_id)?;
    edit(app, room_id)
}

fn show_pane(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.click(SHOW_THE_PANE)?;
    until_pane_of(app, room_id)
}

fn until_pane_of(app: &App, room_id: &str) -> Outcome {
    app.until("the room in the pane", |view| {
        let info = &view.room_info;
        (info.placement == "pane" && info.room_id.as_deref() == Some(room_id)).then_some(())
    })
}

fn shown_buttons(app: &App, label: &str) -> Result<Vec<Element>, Failure> {
    Ok(app
        .labelled(label)?
        .into_iter()
        .filter(|element| element.shown() && element.role.as_deref() == Some(BUTTON))
        .collect())
}

fn until_button(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {label:?} button"), |app| {
        Ok(shown_buttons(app, label)?.into_iter().next())
    })
}

fn field(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {label:?} field"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.shown() && element.role.as_deref() == Some(TEXT_INPUT)))
    })
}

fn typed(app: &App, label: &str) -> Result<String, Failure> {
    Ok(field(app, label)?.value.unwrap_or_default())
}

fn until_typed(app: &App, label: &str, text: &str) -> Outcome {
    app.until_inspected(&format!("{text:?} in the {label:?} field"), |app| {
        Ok((typed(app, label)? == text).then_some(()))
    })
}

fn fill(app: &App, label: &str, text: &str) -> Outcome {
    app.fill(&field(app, label)?, text)?;
    until_typed(app, label, text)
}

fn press(app: &App, label: &str) -> Outcome {
    app.click_element(&until_button(app, label)?)
}

fn topic_ringed(app: &App) -> Outcome {
    app.until_inspected("the focus ring on the topic", |app| {
        let areas = app.elements(TEXT_AREA)?;
        let rings = app.elements(FOCUS_RING)?;
        let on_it = rings
            .iter()
            .filter(|ring| ring.shown())
            .any(|ring| areas.iter().any(|area| ring.covers(area)));
        Ok(on_it.then_some(()))
    })
}

fn choose_avatar(app: &App) -> Result<RoomEditDto, Failure> {
    press(app, CHOOSE_AVATAR)?;
    form_where(app, "the picked avatar", |form| {
        form.avatar.state == "picked" && form.picking.is_none()
    })
}

fn choose_banner(app: &App) -> Result<RoomEditDto, Failure> {
    press(app, CHOOSE_BANNER)?;
    form_where(app, "the picked banner", |form| {
        form.banner.state == "picked" && form.picking.is_none()
    })
}

fn until_band_pictured(app: &App) -> Outcome {
    app.until_inspected("a banner with its picture", |app| {
        for band in app.elements(BAND)?.iter().filter(|band| band.shown()) {
            let pictures = app.descendants(band, PICTURE)?;
            if pictures.iter().any(Element::shown) {
                return Ok(Some(()));
            }
        }
        Ok(None)
    })
}

fn until_no_band(app: &App) -> Outcome {
    app.until_inspected("no banner", |app| {
        Ok(app
            .elements(BAND)?
            .iter()
            .all(|band| !band.shown())
            .then_some(()))
    })
}

fn refusals(form: &RoomEditDto) -> Vec<&str> {
    form.errors
        .iter()
        .map(|error| error.kind.as_str())
        .collect()
}

fn changes_sent(app: &App) -> Vec<&'static str> {
    EVERY_CHANGE
        .into_iter()
        .filter(|change| app.logged_times(change) > 0)
        .collect()
}

#[test]
fn saving_shows_the_new_name_topic_and_picture_everywhere_and_closes_the_form() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    let opened = open_form(&app, RUST)?;
    assert_eq!(opened.name, RUST_NAME);
    assert_eq!(opened.may_change, ["name", "topic", "avatar", "banner"]);
    assert!(opened.avatar.removable && !opened.banner.removable);
    until_typed(&app, NAME, RUST_NAME)?;
    until_typed(&app, TOPIC, &opened.topic)?;
    ringed(&app, NAME)?;
    app.golden_of("form", CARD)?;

    fill(&app, NAME, NEW_NAME)?;
    fill(&app, TOPIC, NEW_TOPIC)?;
    let picked = choose_avatar(&app)?;
    assert_eq!(picked.avatar.file.as_deref(), Some(PICKED_FILE));
    press(&app, SAVE)?;
    let saving = form_where(&app, "the form saving", |form| form.saving)?;
    assert!(saving.errors.is_empty());
    let saved = until_closed(&app)?;
    assert_eq!(saved.room_info.name.as_deref(), Some(NEW_NAME));
    assert_eq!(saved.room_info.topic.as_deref(), Some(NEW_TOPIC));
    let listed = room(&saved, RUST).ok_or_else(|| Failure::new("Rust is not listed"))?;
    assert_eq!(listed.name, NEW_NAME);
    assert_eq!(saved.toast.kind, "none");
    assert_eq!(
        changes_sent(&app),
        [NAME_CHANGED, TOPIC_CHANGED, AVATAR_CHANGED]
    );
    app.until("the topic formatted", |view| {
        view.room_info
            .topic_html
            .as_deref()
            .is_some_and(|html| html.contains("<strong>anything</strong>"))
            .then_some(())
    })?;

    let again = edit(&app, RUST)?;
    assert_eq!(again.avatar.mxc.as_deref(), Some(FIRST_AVATAR));
    until_typed(&app, NAME, NEW_NAME)?;
    until_typed(&app, TOPIC, NEW_TOPIC)
}

#[test]
fn save_sends_only_what_changed_and_nothing_when_nothing_did() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    let form = open_form(&app, RUST)?;
    press(&app, SAVE)?;
    app.op(Op::DismissToast)?;
    app.until_handled("the harmless command taken", "DismissToast")?;
    assert_eq!(app.handled_times("SaveRoomEdit"), 0);

    app.op(Op::SaveRoomEdit(SaveRoomEdit {
        room_id: None,
        name: format!(" {RUST_NAME} "),
        topic: form.topic,
    }))?;
    until_closed(&app)?;
    app.until_logged("nothing to write", "nothing about the room was changed")?;
    assert!(changes_sent(&app).is_empty());

    edit(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    until_closed(&app)?;
    assert_eq!(changes_sent(&app), [NAME_CHANGED]);
    Ok(())
}

#[test]
fn by_keyboard_the_name_comes_first_enter_saves_escape_cancels_and_the_pencil_takes_over() -> Outcome
{
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_info(&app, RUST)?;
    until_button(&app, EDIT_ROOM)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, EDIT_ROOM)?;
    app.key(ENTER)?;
    form_where(&app, "the form", |form| form.room_id == RUST)?;
    ringed(&app, NAME)?;
    app.key(END)?;
    app.type_text(" 2")?;
    until_typed(&app, NAME, "Rust Programming 2")?;
    app.key(ENTER)?;
    let saved = until_closed(&app)?;
    assert_eq!(saved.room_info.name.as_deref(), Some("Rust Programming 2"));
    ringed(&app, EDIT_ROOM)?;

    app.key(ENTER)?;
    form_where(&app, "the form again", |form| form.room_id == RUST)?;
    ringed(&app, NAME)?;
    app.key(TAB)?;
    topic_ringed(&app)?;
    app.key(ESCAPE)?;
    let cancelled = until_closed(&app)?;
    assert!(cancelled.room_info.open);
    ringed(&app, EDIT_ROOM)?;
    app.key(ESCAPE)?;
    app.until("the room info closed", |view| {
        (!view.room_info.open).then_some(())
    })
}

#[test]
fn cancel_drops_the_name_the_topic_and_both_pictures() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(ATTACHMENTS, PICK).window(width, height))?;
    let before = open_form(&app, MATRIX_HQ)?;
    assert!(before.banner.removable);
    until_band_pictured(&app)?;
    app.golden_of("banner", CARD)?;
    fill(&app, NAME, NEW_NAME)?;
    fill(&app, TOPIC, "")?;
    choose_avatar(&app)?;
    press(&app, REMOVE_BANNER)?;
    form_where(&app, "the banner taken off", |form| {
        form.banner.state == "removed" && !form.banner.removable
    })?;
    until_no_band(&app)?;
    press(&app, CANCEL)?;
    let kept = until_closed(&app)?;
    assert_eq!(kept.room_info.name.as_deref(), Some(MATRIX_HQ_NAME));
    assert_eq!(kept.room_info.banner.state, "ready");

    let again = edit(&app, MATRIX_HQ)?;
    assert_eq!(again.avatar.state, "kept");
    assert_eq!(again.banner.state, "kept");
    until_typed(&app, NAME, MATRIX_HQ_NAME)?;
    until_typed(&app, TOPIC, &before.topic)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn a_click_outside_leaves_the_form_open_and_closes_the_room_info_after_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    let outside = app.element(BEHIND_THE_DIALOG)?;
    app.click_element(&outside)?;
    app.op(Op::DismissToast)?;
    app.until_handled("the harmless command taken", "DismissToast")?;
    let after = app.view()?;
    assert!(after.room_info.open);
    assert!(after.room_edit.is_some());
    assert_eq!(typed(&app, NAME)?, NEW_NAME);

    press(&app, CANCEL)?;
    until_closed(&app)?;
    app.click_element(&outside)?;
    app.until("the room info closed", |view| {
        (!view.room_info.open).then_some(())
    })
}

#[test]
fn an_unfinished_edit_waits_in_the_pane_while_you_look_at_another_room() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    show_pane(&app, RUST)?;
    edit(&app, RUST)?;
    app.golden_of("pane", PANE)?;
    fill(&app, NAME, NEW_NAME)?;

    app.select_room(MATRIX_HQ)?;
    until_pane_of(&app, MATRIX_HQ)?;
    until_button(&app, EDIT_ROOM)?;
    assert!(shown_buttons(&app, SAVE)?.is_empty());
    form_where(&app, "Rust still being edited", |form| form.room_id == RUST)?;

    app.select_room(RUST)?;
    until_pane_of(&app, RUST)?;
    until_typed(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    let saved = until_closed(&app)?;
    assert_eq!(saved.room_info.name.as_deref(), Some(NEW_NAME));
    Ok(())
}

#[test]
fn editing_another_room_drops_the_unfinished_edit() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    show_pane(&app, RUST)?;
    edit(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;

    app.select_room(MATRIX_HQ)?;
    until_pane_of(&app, MATRIX_HQ)?;
    edit(&app, MATRIX_HQ)?;
    until_typed(&app, NAME, MATRIX_HQ_NAME)?;

    app.select_room(RUST)?;
    until_pane_of(&app, RUST)?;
    edit(&app, RUST)?;
    until_typed(&app, NAME, RUST_NAME)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn what_the_homeserver_refuses_is_named_and_kept_to_save_again_while_the_rest_goes_through()
-> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "name-fails,topic-too-long")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    fill(&app, TOPIC, NEW_TOPIC)?;
    choose_avatar(&app)?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "both refusals and the new picture", |form| {
        form.errors.len() == 2 && !form.saving
    })?;
    assert_eq!(
        refusals(&refused),
        ["room-name-change-failed", "room-topic-too-long"]
    );
    assert_eq!(refused.avatar.state, "kept");
    assert_eq!(refused.avatar.mxc.as_deref(), Some(FIRST_AVATAR));
    app.until_labelled(&format!("Could not change the name of {RUST_NAME}"))?;
    app.until_labelled("The topic is too long")?;
    assert_eq!(typed(&app, NAME)?, NEW_NAME);
    assert_eq!(typed(&app, TOPIC)?, NEW_TOPIC);
    app.golden_of("refused", CARD)?;

    press(&app, SAVE)?;
    app.until_logged_times("both refused a second time", CHANGE_REFUSED, 4)?;
    form_where(&app, "both refusals again", |form| {
        form.errors.len() == 2 && !form.saving
    })?;
    assert_eq!(app.logged_times(AVATAR_CHANGED), 1);
    Ok(())
}

#[test]
fn a_change_the_room_never_shows_keeps_the_form_saving_until_you_cancel_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(ROOM_EDIT, "no-echo").window(width, height))?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    app.until_logged("the name accepted", NAME_CHANGED)?;
    app.op(Op::DismissToast)?;
    app.until_handled("the harmless command taken", "DismissToast")?;
    form_where(&app, "the form still saving", |form| form.saving)?;
    assert!(field(&app, NAME)?.read_only);
    press(&app, CANCEL)?;
    let cancelled = until_closed(&app)?;
    assert_eq!(cancelled.room_info.name.as_deref(), Some(RUST_NAME));
    assert_eq!(cancelled.toast.kind, "none");
    Ok(())
}

#[test]
fn a_change_refused_after_the_form_is_cancelled_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,name-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    press(&app, CANCEL)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "room-name-change-failed").then(|| view.clone())
    })?;
    assert_eq!(toasted.toast.detail.as_deref(), Some(RUST_NAME));
    assert!(toasted.room_edit.is_none());
    Ok(())
}

#[test]
fn a_picture_over_the_homeservers_upload_limit_is_refused_with_the_limit() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ATTACHMENTS, &format!("{PICK},too-large"))
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    choose_avatar(&app)?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "the picture refused", |form| {
        !form.errors.is_empty() && !form.saving
    })?;
    let [error] = refused.errors.as_slice() else {
        return Err(Failure::new(format!("{:?}", refused.errors)));
    };
    assert_eq!(error.kind, "attachment-too-large");
    assert_eq!(error.detail, "1.0 KB");
    assert_eq!(refused.avatar.state, "picked");

    press(&app, REMOVE_AVATAR)?;
    let removed = form_where(&app, "the picture taken off", |form| {
        form.avatar.state == "removed"
    })?;
    assert!(removed.errors.is_empty());
    press(&app, SAVE)?;
    until_closed(&app)?;
    assert_eq!(changes_sent(&app), [AVATAR_REMOVED]);
    Ok(())
}

#[test]
fn taking_off_a_refused_picture_leaves_what_else_was_refused_named() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "name-fails")
            .with(ATTACHMENTS, &format!("{PICK},too-large"))
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    choose_avatar(&app)?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "the name and the picture refused", |form| {
        form.errors.len() == 2 && !form.saving
    })?;
    assert_eq!(
        refusals(&refused),
        ["room-name-change-failed", "attachment-too-large"]
    );
    press(&app, REMOVE_AVATAR)?;
    let removed = form_where(&app, "the picture taken off", |form| {
        form.avatar.state == "removed"
    })?;
    assert_eq!(refusals(&removed), ["room-name-change-failed"]);
    Ok(())
}

#[test]
fn without_any_power_neither_the_room_info_nor_the_menu_offers_to_edit() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "no-permission")
            .window(width, height),
    )?;
    open_info(&app, RUST)?;
    let info = app.until("the members", |view| {
        (view.room_info.roster == "ready").then(|| view.room_info.clone())
    })?;
    assert!(!info.may_edit);
    until_button(&app, "Close the room info")?;
    assert!(shown_buttons(&app, EDIT_ROOM)?.is_empty());
    app.op(Op::EditRoom { room_id: None })?;
    app.until_logged(
        "the edit refused",
        "the room is not listed or nothing about it is yours to change",
    )?;
    assert!(app.view()?.room_edit.is_none());

    app.op(Op::CloseRoomInfo)?;
    open_menu(&app)?;
    assert!(shown_buttons(&app, EDIT_FROM_THE_MENU)?.is_empty());
    Ok(())
}

#[test]
fn what_you_may_not_change_is_disabled_and_the_keyboard_starts_at_what_you_may() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "only-topic")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    let form = open_form(&app, MATRIX_HQ)?;
    assert_eq!(form.may_change, ["topic"]);
    topic_ringed(&app)?;
    until_band_pictured(&app)?;
    app.golden_of("only-topic", CARD)?;
    for refused in [CHOOSE_AVATAR, REMOVE_AVATAR, CHOOSE_BANNER, REMOVE_BANNER] {
        press(&app, refused)?;
    }
    fill(&app, TOPIC, NEW_TOPIC)?;
    press(&app, SAVE)?;
    until_closed(&app)?;
    assert_eq!(changes_sent(&app), [TOPIC_CHANGED]);
    Ok(())
}

#[test]
fn a_banner_you_may_not_change_stays_while_the_rest_is_yours() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "no-permission")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    let form = open_form(&app, MATRIX_HQ)?;
    assert_eq!(form.may_change, ["name", "topic", "avatar"]);
    press(&app, CHOOSE_BANNER)?;
    press(&app, REMOVE_BANNER)?;
    let picked = choose_avatar(&app)?;
    assert_eq!(picked.banner.state, "kept");
    assert_eq!(app.handled_times("PickRoomPicture"), 1);
    assert_eq!(app.handled_times("RemoveRoomPicture"), 0);
    Ok(())
}

fn open_menu(app: &App) -> Outcome {
    let row = app.until_inspected("the trip's row", |app| {
        Ok(app.elements(ROOM_ROW)?.into_iter().find(|row| {
            row.shown()
                && row
                    .label
                    .as_deref()
                    .is_some_and(|label| label.starts_with(TRIP_ROW))
        }))
    })?;
    app.hover(&row)?;
    app.op(Op::ContextPress)?;
    until_button(app, "Copy link").map(drop)
}

#[test]
fn the_room_menu_opens_the_form_of_a_room_you_were_not_looking_at() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(RUST)?;
    open_menu(&app)?;
    press(&app, EDIT_FROM_THE_MENU)?;
    form_where(&app, "the trip's form", |form| form.room_id == TRIP)?;
    let shown = app.until("the trip's info behind it", |view| {
        (view.room_info.room_id.as_deref() == Some(TRIP)).then(|| view.clone())
    })?;
    assert_eq!(shown.room_info.placement, "dialog");
    assert_eq!(app.timeline()?.selected_room_id, TRIP);
    ringed(&app, NAME)?;
    press(&app, CANCEL)?;
    until_closed(&app)?;
    until_button(&app, EDIT_ROOM).map(drop)
}

#[test]
fn with_the_pane_up_the_room_menu_edits_there_and_the_name_takes_the_keyboard() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    show_pane(&app, RUST)?;
    app.focus_composer()?;
    open_menu(&app)?;
    press(&app, EDIT_FROM_THE_MENU)?;
    form_where(&app, "the trip's form", |form| form.room_id == TRIP)?;
    until_pane_of(&app, TRIP)?;
    ringed(&app, NAME)?;
    app.key(ESCAPE)?;
    let cancelled = until_closed(&app)?;
    assert_eq!(cancelled.room_info.placement, "pane");
    ringed(&app, EDIT_ROOM)
}

#[test]
fn a_direct_chat_takes_a_name_and_a_picture_of_its_own_and_gives_them_up_again() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(ATTACHMENTS, PICK).window(width, height))?;
    let form = open_form(&app, SARAH_DM)?;
    assert_eq!(form.name, "");
    assert_eq!(form.shown_name, SARAH_NAME);
    assert!(!form.avatar.removable);
    app.until_labelled("Without a name, the room is listed by its address or its members")?;
    fill(&app, NAME, "Climbing")?;
    choose_avatar(&app)?;
    press(&app, SAVE)?;
    let named = until_closed(&app)?;
    assert_eq!(named.room_info.name.as_deref(), Some("Climbing"));

    let form = edit(&app, SARAH_DM)?;
    assert_eq!(form.name, "Climbing");
    assert_eq!(form.avatar.mxc.as_deref(), Some(FIRST_AVATAR));
    fill(&app, NAME, "")?;
    press(&app, REMOVE_AVATAR)?;
    press(&app, SAVE)?;
    until_closed(&app)?;
    app.until("the chat named after Sarah again", |view| {
        (view.room_info.name.as_deref() == Some(SARAH_NAME)).then_some(())
    })?;
    assert_eq!(
        changes_sent(&app),
        [NAME_CHANGED, AVATAR_CHANGED, AVATAR_REMOVED]
    );
    Ok(())
}

#[test]
fn a_chosen_banner_tops_the_room_info_once_the_room_has_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        (view.room_info.banner.state == "none").then_some(())
    })?;
    choose_banner(&app)?;
    until_band_pictured(&app)?;
    press(&app, SAVE)?;
    form_where(&app, "the form saving", |form| form.saving)?;
    let saved = until_closed(&app)?;
    assert_eq!(saved.room_info.banner.state, "ready");
    assert_eq!(saved.room_info.banner.mxc.as_deref(), Some(FIRST_BANNER));
    assert_eq!(app.logged_times(BANNER_CHANGED), 1);
    until_band_pictured(&app)
}

#[test]
fn a_banner_is_removed_by_keyboard_and_the_way_to_choose_one_keeps_the_focus() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_form(&app, MATRIX_HQ)?;
    until_band_pictured(&app)?;
    ringed(&app, NAME)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, CHOOSE_BANNER)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, REMOVE_BANNER)?;
    app.key(ENTER)?;
    form_where(&app, "the banner taken off", |form| {
        form.banner.state == "removed"
    })?;
    ringed(&app, CHOOSE_BANNER)?;
    assert!(shown_buttons(&app, REMOVE_BANNER)?.is_empty());
    until_no_band(&app)?;
    press(&app, SAVE)?;
    let saved = until_closed(&app)?;
    assert_eq!(saved.room_info.banner.state, "none");
    ringed(&app, EDIT_ROOM)
}

#[test]
fn a_banner_or_its_removal_the_homeserver_refuses_says_so_in_the_form() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "change-fails,remove-fails")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    open_form(&app, MATRIX_HQ)?;
    until_band_pictured(&app)?;
    press(&app, REMOVE_BANNER)?;
    press(&app, SAVE)?;
    form_where(&app, "the removal refused", |form| {
        !form.saving
            && form
                .errors
                .iter()
                .any(|error| error.kind == "banner-remove-failed" && error.detail == MATRIX_HQ_NAME)
    })?;
    choose_banner(&app)?;
    press(&app, SAVE)?;
    let refused = form_where(&app, "the change refused", |form| {
        !form.saving
            && form
                .errors
                .iter()
                .any(|error| error.kind == "banner-change-failed" && error.detail == MATRIX_HQ_NAME)
    })?;
    assert_eq!(refused.errors.len(), 1);
    assert_eq!(app.view()?.room_info.banner.state, "ready");
    Ok(())
}

#[test]
fn a_banner_whose_form_was_closed_early_shows_at_once_when_the_room_info_opens_again() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK)
            .window(width, height),
    )?;
    open_form(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        (view.room_info.banner.state == "none").then_some(())
    })?;
    choose_banner(&app)?;
    press(&app, SAVE)?;
    press(&app, CANCEL)?;
    until_closed(&app)?;
    app.op(Op::CloseRoomInfo)?;
    app.until("the room info closed", |view| {
        (!view.room_info.open).then_some(())
    })?;
    app.until_logged("the banner sent with the room info closed", BANNER_CHANGED)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    let reopened = app.until("the room info open again", |view| {
        (view.room_info.open && view.room_info.banner.state != "unknown")
            .then(|| view.room_info.clone())
    })?;
    assert_eq!(reopened.banner.mxc.as_deref(), Some(FIRST_BANNER));
    until_band_pictured(&app)
}

#[test]
fn a_long_topic_scrolls_inside_its_field_and_control_enter_saves_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_form(&app, RUST)?;
    ringed(&app, NAME)?;
    let rules = (1..=20)
        .map(|n| format!("{n}. rule"))
        .collect::<Vec<_>>()
        .join("\n");
    fill(&app, TOPIC, &rules)?;
    app.key(TAB)?;
    topic_ringed(&app)?;
    let area = app.element(TEXT_AREA)?;
    let top = field(&app, TOPIC)?.y;
    assert!((top - (area.y + FIELD_INSET)).abs() < LEEWAY);
    app.scroll_over(&area, 0.0, SCROLL_DOWN_A_LITTLE)?;
    app.until_inspected("the topic scrolled in its field", |app| {
        Ok((field(app, TOPIC)?.y < top - LEEWAY).then_some(()))
    })?;
    assert!((app.element(TEXT_AREA)?.y - area.y).abs() < LEEWAY);

    app.chord(&[CONTROL], END)?;
    app.type_text("!")?;
    until_typed(&app, TOPIC, &format!("{rules}!"))?;
    app.until_inspected("the end of the topic in sight", |app| {
        let end = field(app, TOPIC)?;
        let bottom = area.y + area.height - FIELD_INSET;
        Ok(((end.y + end.height - bottom).abs() < LEEWAY).then_some(()))
    })?;
    app.chord(&[CONTROL], ENTER)?;
    let saved = until_closed(&app)?;
    assert_eq!(
        saved.room_info.topic.as_deref(),
        Some(format!("{rules}!").as_str())
    );
    Ok(())
}
