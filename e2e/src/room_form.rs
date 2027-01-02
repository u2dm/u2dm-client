use serde_json::Value;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::RoomEditDto;

use crate::app::App;
use crate::demo::{Demo, ROOM_EDIT};
use crate::element::Element;
use crate::failure::{Failure, Outcome};
use crate::fixture::demo_data_ranking;
use crate::key::TAB;
use crate::zoom::Point;

pub const SHEET_WINDOW: (u32, u32) = (900, 760);
pub const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
pub const EVERYTHING: [&str; 8] = [
    "name",
    "topic",
    "avatar",
    "banner",
    "access",
    "addresses",
    "history",
    "encryption",
];
pub const EVERYTHING_OF_A_SPACE: [&str; 6] =
    ["name", "topic", "avatar", "banner", "access", "addresses"];
pub const CARD: &str = "DialogCard";
pub const PANE: &str = "RoomInfoPane";
pub const EDIT_ROOM: &str = "Edit room";
pub const BACK: &str = "Back";
pub const FORM: &str = "form";
pub const RADIO_BUTTON: &str = "RadioButton";
pub const SWITCH: &str = "Switch";
pub const NAME: &str = "Name";
pub const SAVE: &str = "Save";
pub const CANCEL: &str = "Cancel";
pub const CHOOSE_AVATAR: &str = "Choose avatar...";
pub const REMOVE_AVATAR: &str = "Remove avatar";
pub const CHOOSE_BANNER: &str = "Choose banner...";
pub const REMOVE_BANNER: &str = "Remove banner";
pub const PICKED_FILE: &str = "assets/demo/banner-book-club.png";
pub const PICK: &str = "pick=assets/demo/banner-book-club.png";
pub const FIRST_AVATAR: &str = "mxc://demo.local/avatar-upload-1";
pub const FIRST_BANNER: &str = "mxc://demo.local/banner-upload-1";
pub const NAME_CHANGED: &str = "demo: the room's name is changed";
pub const TOPIC_CHANGED: &str = "demo: the room's topic is changed";
pub const AVATAR_CHANGED: &str = "demo: the room's picture is changed";
pub const AVATAR_REMOVED: &str = "demo: the room's picture is removed";
pub const BANNER_CHANGED: &str = "demo: the room's banner is changed";
pub const BANNER_REMOVED: &str = "demo: the room's banner is removed";
pub const ACCESS_CHANGED: &str = "demo: who can join the room is changed";
pub const ADDRESS_CREATED: &str = "demo: the address is created";
pub const ADDRESS_DELETED: &str = "demo: the address is deleted";
pub const PUBLISHED_CHANGED: &str = "demo: the room's published addresses are changed";
pub const LISTING_CHANGED: &str = "demo: the room's directory listing is changed";
pub const HISTORY_CHANGED: &str = "demo: who can read the room's history is changed";
pub const ENCRYPTION_TURNED_ON: &str = "demo: the room's encryption is turned on";
pub const ROLE_CHANGED: &str = "demo: someone's role is changed";
pub const PERMISSION_CHANGED: &str = "demo: what each role may do is changed";
pub const AT_ONCE_REFUSED: &str = "failed to change the room at once";
pub const NOTHING_TO_EDIT: &str = "the room is not listed or nothing about it is yours to change";

const SHOW_THE_PANE: &str = "Show the room info panel";
const HARMLESS: &str = "DismissToast";
const CHOICE: &str = "ChoiceLine";
const BAND: &str = "BannerImage";
const PICTURE: &str = "Image";
const BUTTON: &str = "Button";
const TEXT_INPUT: &str = "TextInput";
const TEXT_AREA: &str = "TextArea";
const CLICK_AREA: &str = "ClickArea";
const FOCUS_RING: &str = "FocusRing";
const MOST_TAB_STOPS: usize = 20;
const BESIDE_THE_DIALOG: Point = (5.0, 5.0);
const EVERY_CHANGE: [&str; 15] = [
    NAME_CHANGED,
    TOPIC_CHANGED,
    AVATAR_CHANGED,
    AVATAR_REMOVED,
    BANNER_CHANGED,
    BANNER_REMOVED,
    ACCESS_CHANGED,
    ADDRESS_CREATED,
    ADDRESS_DELETED,
    PUBLISHED_CHANGED,
    LISTING_CHANGED,
    HISTORY_CHANGED,
    ENCRYPTION_TURNED_ON,
    ROLE_CHANGED,
    PERMISSION_CHANGED,
];

pub fn launch(window: (u32, u32), flags: &str) -> Result<App, Failure> {
    let demo = Demo::new().window(window.0, window.1);
    App::launch(if flags.is_empty() {
        demo
    } else {
        demo.with(ROOM_EDIT, flags)
    })
}

pub fn launch_ranking(room_id: &str, roles: &Value, permissions: &Value) -> Result<App, Failure> {
    let (width, height) = SHEET_WINDOW;
    App::launch(
        Demo::new()
            .fixture(demo_data_ranking(room_id, roles, permissions)?)
            .window(width, height),
    )
}

pub fn open_info(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the room info", |view| {
        (view.room_info.open && view.room_info.room_id.as_deref() == Some(room_id)).then_some(())
    })
}

pub fn edit(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    press(app, EDIT_ROOM)?;
    form_where(app, "the form", |form| form.room_id == room_id)
}

pub fn open_form(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    open_info(app, room_id)?;
    edit(app, room_id)
}

pub fn open_space_form(app: &App, space_id: &str) -> Result<RoomEditDto, Failure> {
    app.until("the spaces", |view| {
        let mut spaces = view.directory.spaces.iter();
        spaces.any(|space| space.id == space_id).then_some(())
    })?;
    app.op(Op::EditRoom {
        room_id: Some(space_id.to_owned()),
    })?;
    form_where(app, "the form of the space", |form| {
        form.is_space && form.room_id == space_id
    })
}

pub fn show_pane(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.click(SHOW_THE_PANE)?;
    until_pane_of(app, room_id)
}

pub fn until_pane_of(app: &App, room_id: &str) -> Outcome {
    app.until("the room in the pane", |view| {
        let info = &view.room_info;
        (info.placement == "pane" && info.room_id.as_deref() == Some(room_id)).then_some(())
    })
}

pub fn until_page(app: &App, page: &str) -> Result<RoomEditDto, Failure> {
    form_where(app, &format!("the {page} page"), |form| form.page == page)
}

pub fn show_page(app: &App, page: &str) -> Result<RoomEditDto, Failure> {
    app.op(Op::ShowRoomEditPage {
        page: page.to_owned(),
    })?;
    until_page(app, page)
}

pub fn menu_row(app: &App, card: &str, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("{label:?} in the menu"), |app| {
        let card = app.element(card)?;
        Ok(app
            .descendants(&card, CLICK_AREA)?
            .into_iter()
            .filter(Element::shown)
            .find(|row| row.label.as_deref() == Some(label)))
    })
}

pub fn until_menu_gone(app: &App, card: &str) -> Outcome {
    app.until_inspected("no menu on screen", |app| {
        Ok(app.elements(card)?.is_empty().then_some(()))
    })
}

pub fn back(app: &App) -> Outcome {
    press(app, BACK)?;
    until_page(app, FORM).map(drop)
}

pub fn refused(app: &App, kind: &str) -> Result<RoomEditDto, Failure> {
    form_where(app, kind, |form| form.page_error.kind == kind)
}

pub fn take_the_pointer_away(app: &App) -> Outcome {
    app.point_at(BESIDE_THE_DIALOG)
}

pub fn past_a_harmless_command(app: &App) -> Outcome {
    let before = app.handled_times(HARMLESS);
    app.op(Op::DismissToast)?;
    app.until_handled_times("the harmless command taken", HARMLESS, before + 1)
}

pub fn control(app: &App, role: &str, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {role} {label:?}"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.shown() && element.role.as_deref() == Some(role)))
    })
}

pub fn controls(app: &App, role: &str, labels: &[&str]) -> Result<usize, Failure> {
    let mut shown = 0;
    for label in labels {
        shown += app
            .labelled(label)?
            .iter()
            .filter(|element| element.shown() && element.role.as_deref() == Some(role))
            .count();
    }
    Ok(shown)
}

pub fn until_checked(app: &App, option: &str) -> Outcome {
    app.until_inspected(&format!("{option:?} alone checked"), |app| {
        let checked: Vec<_> = app
            .elements(CHOICE)?
            .into_iter()
            .filter(|line| line.shown() && line.checked)
            .filter_map(|line| line.label)
            .collect();
        Ok((checked == [option]).then_some(()))
    })
}

pub fn choose(app: &App, option: &str) -> Outcome {
    app.click_element(&control(app, RADIO_BUTTON, option)?)
}

pub fn form_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&RoomEditDto) -> bool,
) -> Result<RoomEditDto, Failure> {
    app.until(what, |view| {
        view.room_edit.clone().filter(|form| holds(form))
    })
}

pub fn until_closed(app: &App) -> Result<ViewDto, Failure> {
    app.until("the form closed", |view| {
        view.room_edit.is_none().then(|| view.clone())
    })
}

pub fn shown_buttons(app: &App, label: &str) -> Result<Vec<Element>, Failure> {
    Ok(app
        .labelled(label)?
        .into_iter()
        .filter(|element| element.shown() && element.role.as_deref() == Some(BUTTON))
        .collect())
}

pub fn until_button(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {label:?} button"), |app| {
        Ok(shown_buttons(app, label)?.into_iter().next())
    })
}

pub fn press(app: &App, label: &str) -> Outcome {
    app.click_element(&until_button(app, label)?)
}

pub fn field(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the {label:?} field"), |app| {
        Ok(app
            .labelled(label)?
            .into_iter()
            .find(|element| element.shown() && element.role.as_deref() == Some(TEXT_INPUT)))
    })
}

pub fn typed(app: &App, label: &str) -> Result<String, Failure> {
    Ok(field(app, label)?.value.unwrap_or_default())
}

pub fn until_typed(app: &App, label: &str, text: &str) -> Outcome {
    app.until_inspected(&format!("{text:?} in the {label:?} field"), |app| {
        Ok((typed(app, label)? == text).then_some(()))
    })
}

pub fn fill(app: &App, label: &str, text: &str) -> Outcome {
    app.fill(&field(app, label)?, text)?;
    until_typed(app, label, text)
}

pub fn text_area_ringed(app: &App) -> Outcome {
    app.until_inspected("the focus ring on the multi-line field", |app| {
        let areas = app.elements(TEXT_AREA)?;
        let rings = app.elements(FOCUS_RING)?;
        let on_it = rings
            .iter()
            .filter(|ring| ring.shown())
            .any(|ring| areas.iter().any(|area| ring.covers(area)));
        Ok(on_it.then_some(()))
    })
}

fn ringed_now(app: &App, label: &str) -> Result<bool, Failure> {
    let rings = app.elements(FOCUS_RING)?;
    Ok(app
        .labelled(label)?
        .iter()
        .filter(|element| element.shown())
        .any(|element| {
            rings
                .iter()
                .any(|ring| ring.shown() && ring.inside(element))
        }))
}

pub fn tab_to(app: &App, label: &str) -> Outcome {
    for _ in 0..MOST_TAB_STOPS {
        app.key(TAB)?;
        if ringed_now(app, label)? {
            return Ok(());
        }
    }
    Err(Failure::new(format!("Tab never reached {label:?}")))
}

pub fn choose_avatar(app: &App) -> Result<RoomEditDto, Failure> {
    press(app, CHOOSE_AVATAR)?;
    form_where(app, "the picked avatar", |form| {
        form.avatar.state == "picked" && form.picking.is_none()
    })
}

pub fn choose_banner(app: &App) -> Result<RoomEditDto, Failure> {
    press(app, CHOOSE_BANNER)?;
    form_where(app, "the picked banner", |form| {
        form.banner.state == "picked" && form.picking.is_none()
    })
}

pub fn until_band_pictured(app: &App) -> Outcome {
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

pub fn until_no_band(app: &App) -> Outcome {
    app.until_inspected("no banner", |app| {
        Ok(app
            .elements(BAND)?
            .iter()
            .all(|band| !band.shown())
            .then_some(()))
    })
}

pub fn refusals(form: &RoomEditDto) -> Vec<&str> {
    form.errors
        .iter()
        .map(|error| error.kind.as_str())
        .collect()
}

pub fn changes_sent(app: &App) -> Vec<&'static str> {
    EVERY_CHANGE
        .into_iter()
        .filter(|change| app.logged_times(change) > 0)
        .collect()
}
