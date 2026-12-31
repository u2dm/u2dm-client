use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::RoomEditDto;

use crate::app::App;
use crate::element::Element;
use crate::failure::{Failure, Outcome};

pub const EVERYTHING: [&str; 6] = ["name", "topic", "avatar", "banner", "access", "addresses"];
pub const CARD: &str = "DialogCard";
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
pub const NOTHING_TO_EDIT: &str = "the room is not listed or nothing about it is yours to change";

const BAND: &str = "BannerImage";
const PICTURE: &str = "Image";
const BUTTON: &str = "Button";
const TEXT_INPUT: &str = "TextInput";
const TEXT_AREA: &str = "TextArea";
const FOCUS_RING: &str = "FocusRing";
const EVERY_CHANGE: [&str; 11] = [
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
];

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
