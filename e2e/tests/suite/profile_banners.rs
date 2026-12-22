use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, PROFILE_BANNERS, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, KAI, MATRIX_HQ, SQUARE, VERA};
use u2dm_e2e::key::{DOWN, ENTER, ESCAPE, TAB};
use u2dm_e2e::lookup::plain;
use u2dm_e2e::viewer::{VIEW_AVATAR, VIEW_BANNER, closed, ringed, viewed, views_picture};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::people::UserInfoDto;

const BAND: &str = "BannerImage";
const BANNER_COVER: &str = "ProfileBannerCover";
const PLAIN_COVER: &str = "ProfileCover";
const TILE: &str = "ActionTile";
const TEXT: &str = "Text";
const AVATAR: &str = "Avatar";
const PICTURE: &str = "Image";
const LOADED: &str = "loaded";
const VERA_NAME: &str = "\u{2068}Vera \u{1F3F3}\u{FE0F}\u{200D}\u{26A7}\u{FE0F}\u{2069}";
const VERA_BANNER: &str = "profile-banner-vera";
const SHEET_WINDOW: (u32, u32) = (900, 760);
const SHORT_WINDOW: (u32, u32) = (900, 480);
const FIVE_BY_TWO: f64 = 5.0 / 2.0;
const LEEWAY: f64 = 1.0;
const NAME_INSET: f64 = 16.0;
const OPAQUE: f64 = 0.99;
const SCROLL_DOWN_A_LITTLE: f64 = -60.0;
const PROFILE_READ: &str = "demo: read the person's profile";
const ALEX_NAME: &str = "\u{2068}Alex\u{2069}";
const ALEX_BANNER: &str = "profile-banner-alex";
const ADD_A_BANNER: &str = "Add a banner...";
const EDIT_BANNER: &str = "Edit banner";
const CHOOSE_BANNER: &str = "Choose banner...";
const REMOVE_BANNER: &str = "Remove banner";
const BUTTON: &str = "Button";
const FOCUS_RING: &str = "FocusRing";
const PICK_A_BANNER: &str = "pick=assets/demo/profile-banner-nina.png";
const FIRST_UPLOAD: &str = "mxc://demo.local/banner-upload-1";
const CHANGED: &str = "demo: your banner is changed";
const PERMISSION_READ: &str = "read whether your banner can be changed";
const NOT_YOURS_TO_CHANGE: &str = "your banner cannot be changed on this homeserver";
const BANNER_SIZE: (i32, i32) = (1500, 500);

fn sheet_of<'a>(view: &'a ViewDto, user_id: &str) -> Option<&'a UserInfoDto> {
    let sheet = &view.user_info;
    (sheet.open
        && sheet.status.as_deref() == Some(LOADED)
        && sheet.user_id.as_deref() == Some(user_id))
    .then_some(sheet)
}

fn shows_banner(view: &ViewDto, user_id: &str, state: &str) -> bool {
    sheet_of(view, user_id).is_some_and(|sheet| sheet.banner.state == state)
}

fn open_sheet(app: &App, room_id: &str, user_id: &str) -> Result<UserInfoDto, Failure> {
    app.select_room(room_id)?;
    app.op(Op::OpenUserInfo {
        user_id: user_id.to_owned(),
    })?;
    app.until(&format!("{user_id}'s sheet"), |view| {
        sheet_of(view, user_id).cloned()
    })
}

fn open_own_sheet(app: &App) -> Result<UserInfoDto, Failure> {
    open_sheet(app, MATRIX_HQ, ALEX)
}

fn close_sheet(app: &App) -> Outcome {
    app.op(Op::CloseUserInfo)?;
    app.until("the sheet closed", |view| {
        (!view.user_info.open).then_some(())
    })
}

fn shown_of(app: &App, type_name: &str) -> Result<Vec<Element>, Failure> {
    let mut shown: Vec<Element> = app
        .elements(type_name)?
        .into_iter()
        .filter(Element::shown)
        .collect();
    shown.sort_by(|above, below| above.y.total_cmp(&below.y));
    Ok(shown)
}

fn pictured(app: &App, element: &Element) -> Result<bool, Failure> {
    Ok(app
        .descendants(element, PICTURE)?
        .iter()
        .any(Element::shown))
}

fn until_pictured(app: &App, type_name: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("a {type_name} with its picture"), |app| {
        for element in shown_of(app, type_name)? {
            if pictured(app, &element)? {
                return Ok(Some(element));
            }
        }
        Ok(None)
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

fn until_ringed(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the focus ring on {label:?}"), |app| {
        let rings = app.elements(FOCUS_RING)?;
        Ok(shown_buttons(app, label)?
            .into_iter()
            .find(|button| rings.iter().any(|ring| ring.shown() && ring.covers(button))))
    })
}

fn until_permission_read(app: &App) -> Result<bool, Failure> {
    let read = app.until_logged("whether your banner can be changed", PERMISSION_READ)?;
    read.get("may_change")
        .and_then(Value::as_bool)
        .ok_or_else(|| Failure::new(format!("no may_change in {read}")))
}

fn cover_name(app: &App, cover: &Element, name: &str) -> Result<Option<Element>, Failure> {
    Ok(app
        .descendants(cover, TEXT)?
        .into_iter()
        .find(|text| text.shown() && text.label.as_deref() == Some(name)))
}

fn unfolded(app: &App, name: &str) -> Result<Option<Element>, Failure> {
    let (Some(band), Some(cover)) = (
        shown_of(app, BAND)?.into_iter().next(),
        shown_of(app, BANNER_COVER)?.into_iter().next(),
    ) else {
        return Ok(None);
    };
    let tiles_bottom = shown_of(app, TILE)?
        .iter()
        .map(|tile| tile.y + tile.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let avatar_hidden = app
        .descendants(&cover, AVATAR)?
        .iter()
        .all(|avatar| !avatar.shown());
    let name_at_left = cover_name(app, &cover, name)?
        .is_some_and(|text| (text.x - (band.x + NAME_INSET)).abs() < LEEWAY);
    Ok((band.height > band.width / FIVE_BY_TWO + LEEWAY
        && band.y + band.height > tiles_bottom
        && avatar_hidden
        && name_at_left)
        .then_some(band))
}

fn folded(app: &App, name: &str) -> Result<Option<Element>, Failure> {
    let (Some(band), Some(cover)) = (
        shown_of(app, BAND)?.into_iter().next(),
        shown_of(app, BANNER_COVER)?.into_iter().next(),
    ) else {
        return Ok(None);
    };
    let Some(avatar) = app
        .descendants(&cover, AVATAR)?
        .into_iter()
        .find(|avatar| avatar.opacity > OPAQUE)
    else {
        return Ok(None);
    };
    let (_, centre) = avatar.centre();
    let (middle, _) = band.centre();
    let name_centred = cover_name(app, &cover, name)?
        .is_some_and(|text| (text.centre().0 - middle).abs() < LEEWAY);
    Ok(((band.height - band.width / FIVE_BY_TWO).abs() < LEEWAY
        && (centre - (band.y + band.height)).abs() < LEEWAY
        && name_centred)
        .then_some(band))
}

fn until_unfolded(app: &App, name: &str) -> Result<Element, Failure> {
    app.until_inspected(
        &format!("{name}'s banner unfolded over their profile"),
        |app| unfolded(app, name),
    )
}

fn until_folded(app: &App, name: &str) -> Result<Element, Failure> {
    app.until_inspected(
        &format!("{name}'s banner folded to 5:2 with the avatar on its edge"),
        |app| folded(app, name),
    )
}

#[test]
fn a_persons_banner_unfolds_over_their_profile_and_folds_to_five_by_two_as_it_scrolls() -> Outcome {
    let (width, height) = SHORT_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    let sheet = app.until("Vera's banner and sessions", |view| {
        sheet_of(view, VERA)
            .filter(|sheet| sheet.banner.state == "ready" && sheet.sessions.is_some())
            .cloned()
    })?;
    assert_eq!(sheet.banner.mxc.as_deref(), Some(VERA_BANNER));
    until_pictured(&app, BAND)?;
    let band = until_unfolded(&app, VERA_NAME)?;
    app.golden_of("unfolded", "DialogCard")?;

    app.scroll_over(&band, 0.0, SCROLL_DOWN_A_LITTLE)?;
    let folded = until_folded(&app, VERA_NAME)?;
    assert!(
        (folded.y - (band.y + SCROLL_DOWN_A_LITTLE)).abs() < LEEWAY,
        "the folded banner starts at {}, scrolled from {}",
        folded.y,
        band.y
    );
    app.golden_of("folded", "DialogCard")?;

    app.scroll_over(&folded, 0.0, -SCROLL_DOWN_A_LITTLE)?;
    until_unfolded(&app, VERA_NAME)?;
    Ok(())
}

#[test]
fn a_person_without_a_banner_keeps_the_plain_profile() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, SQUARE, KAI)?;
    app.until("Kai's profile read without a banner", |view| {
        shows_banner(view, KAI, "none").then_some(())
    })?;
    until_pictured(&app, PLAIN_COVER)?;
    assert!(shown_of(&app, BAND)?.is_empty());
    assert!(shown_of(&app, BANNER_COVER)?.is_empty());
    Ok(())
}

#[test]
fn a_banner_learnt_with_the_profile_unfolds_when_it_lands_and_at_once_when_opened_again() -> Outcome
{
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(USER_INFO, "slow").window(width, height))?;
    let first = open_sheet(&app, MATRIX_HQ, VERA)?;
    assert_eq!(first.banner.state, "unknown");
    assert!(shown_of(&app, BAND)?.is_empty());
    app.until("Vera's banner learnt with her profile", |view| {
        shows_banner(view, VERA, "ready").then_some(())
    })?;
    until_unfolded(&app, VERA_NAME)?;
    assert_eq!(app.logged_times(PROFILE_READ), 1);

    close_sheet(&app)?;
    let again = open_sheet(&app, MATRIX_HQ, VERA)?;
    assert_ne!(again.banner.state, "unknown");
    until_unfolded(&app, VERA_NAME)?;
    app.until("her profile read again", |view| {
        (app.logged_times(PROFILE_READ) == 2 && shows_banner(view, VERA, "ready")).then_some(())
    })?;
    Ok(())
}

#[test]
fn a_slow_picture_holds_the_persons_colour_until_it_lands() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "slow")
            .window(width, height),
    )?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    app.until("the banner known, its picture on its way", |view| {
        shows_banner(view, VERA, "loading").then_some(())
    })?;
    let bands = shown_of(&app, BAND)?;
    let [band] = bands.as_slice() else {
        return Err(Failure::new(format!(
            "{} banners shown, not one",
            bands.len()
        )));
    };
    assert!(!pictured(&app, band)?);
    app.until("the picture landed", |view| {
        shows_banner(view, VERA, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    Ok(())
}

#[test]
fn a_banner_whose_picture_does_not_download_leaves_the_sheet_without_one() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "fetch-fails")
            .window(width, height),
    )?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    let sheet = app.until("the banner failed", |view| {
        sheet_of(view, VERA)
            .filter(|sheet| sheet.banner.state == "failed")
            .cloned()
    })?;
    assert_eq!(sheet.banner.mxc.as_deref(), Some(VERA_BANNER));
    until_pictured(&app, PLAIN_COVER)?;
    assert!(shown_of(&app, BAND)?.is_empty());
    Ok(())
}

#[test]
fn add_a_banner_chooses_a_picture_that_unfolds_over_your_profile_and_nobody_elses_sheet_offers_it()
-> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "slow")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    assert!(until_permission_read(&app)?);
    let sheet = app.until("your profile read without a banner", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "none" && sheet.may_change_banner)
            .cloned()
    })?;
    assert!(sheet.is_self);
    assert!(shown_buttons(&app, EDIT_BANNER)?.is_empty());
    let add = until_button(&app, ADD_A_BANNER)?;
    app.click_element(&add)?;
    app.until("the change under way", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "none" && sheet.banner.busy)
            .map(|_| ())
    })?;
    let chosen = app.until("your chosen banner shown", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "ready" && !sheet.banner.busy)
            .cloned()
    })?;
    assert_eq!(chosen.banner.mxc.as_deref(), Some(FIRST_UPLOAD));
    assert_eq!(chosen.error.kind, "none");
    assert_eq!(app.logged_times(CHANGED), 1);
    until_pictured(&app, BAND)?;
    until_unfolded(&app, ALEX_NAME)?;
    until_button(&app, EDIT_BANNER)?;
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());

    close_sheet(&app)?;
    let vera = open_sheet(&app, MATRIX_HQ, VERA)?;
    assert!(!vera.may_change_banner);
    app.until("Vera's banner", |view| {
        shows_banner(view, VERA, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    assert!(shown_buttons(&app, EDIT_BANNER)?.is_empty());
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn edit_banner_removes_your_banner_by_keyboard_and_its_chip_keeps_the_focus() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "own")
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    let sheet = app.until("your banner", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "ready" && sheet.may_change_banner)
            .cloned()
    })?;
    assert_eq!(sheet.banner.mxc.as_deref(), Some(ALEX_BANNER));
    until_pictured(&app, BAND)?;
    until_button(&app, EDIT_BANNER)?;
    app.key(TAB)?;
    ringed(&app, VIEW_BANNER)?;
    app.key(TAB)?;
    until_ringed(&app, EDIT_BANNER)?;

    app.key(ENTER)?;
    until_ringed(&app, CHOOSE_BANNER)?;
    app.key(DOWN)?;
    until_ringed(&app, REMOVE_BANNER)?;
    app.key(ENTER)?;
    let removed = app.until("your banner removed", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "none" && !sheet.banner.busy)
            .cloned()
    })?;
    assert_eq!(removed.error.kind, "none");
    app.until_inspected("the band gone", |app| {
        Ok(shown_of(app, BAND)?.is_empty().then_some(()))
    })?;
    until_pictured(&app, PLAIN_COVER)?;
    until_ringed(&app, ADD_A_BANNER)?;
    assert!(shown_buttons(&app, REMOVE_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn a_change_that_outlives_your_sheet_shows_at_once_when_it_opens_again() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "slow")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    app.until("your profile read without a banner", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "none" && sheet.may_change_banner)
            .map(|_| ())
    })?;
    app.op(Op::ChooseProfileBanner)?;
    app.until("the change under way", |view| {
        view.user_info.banner.busy.then_some(())
    })?;
    close_sheet(&app)?;
    app.until_logged("your banner sent with the sheet closed", CHANGED)?;
    let reopened = open_own_sheet(&app)?;
    assert_eq!(reopened.banner.mxc.as_deref(), Some(FIRST_UPLOAD));
    assert!(!reopened.banner.busy);
    app.until("its picture", |view| {
        shows_banner(view, ALEX, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    Ok(())
}

#[test]
fn a_change_or_removal_of_your_banner_the_homeserver_refuses_says_so_in_your_sheet() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "own,change-fails,remove-fails")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    app.until("your banner", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "ready" && sheet.may_change_banner)
            .map(|_| ())
    })?;
    app.click_element(&until_button(&app, EDIT_BANNER)?)?;
    app.click_element(&until_button(&app, CHOOSE_BANNER)?)?;
    let refused = app.until("the change refused", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.error.kind == "profile-banner-change-failed")
            .cloned()
    })?;
    assert_eq!(refused.banner.state, "ready");
    assert_eq!(refused.banner.mxc.as_deref(), Some(ALEX_BANNER));
    assert!(!refused.banner.busy);
    app.until_labelled("Could not change your banner")?;

    app.click_element(&until_button(&app, EDIT_BANNER)?)?;
    app.click_element(&until_button(&app, REMOVE_BANNER)?)?;
    let kept = app.until("the removal refused", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.error.kind == "profile-banner-remove-failed")
            .cloned()
    })?;
    assert_eq!(kept.banner.state, "ready");
    assert!(!kept.banner.busy);
    app.until_labelled("Could not remove your banner")?;
    until_pictured(&app, BAND)?;
    Ok(())
}

#[test]
fn a_picture_over_the_homeservers_upload_limit_is_refused_with_the_limit() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ATTACHMENTS, &format!("{PICK_A_BANNER},too-large"))
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    app.until("your profile read without a banner", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.banner.state == "none" && sheet.may_change_banner)
            .map(|_| ())
    })?;
    app.op(Op::ChooseProfileBanner)?;
    let refused = app.until("the picture refused", |view| {
        sheet_of(view, ALEX)
            .filter(|sheet| sheet.error.kind == "attachment-too-large")
            .cloned()
    })?;
    assert_eq!(refused.error.detail, "1.0 KB");
    assert_eq!(refused.banner.state, "none");
    assert!(!refused.banner.busy);
    Ok(())
}

#[test]
fn without_the_homeservers_permission_your_sheet_offers_no_banner_controls() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(PROFILE_BANNERS, "own,no-permission")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_own_sheet(&app)?;
    assert!(!until_permission_read(&app)?);
    let sheet = app.until("your banner", |view| {
        shows_banner(view, ALEX, "ready").then(|| view.user_info.clone())
    })?;
    assert!(!sheet.may_change_banner);
    until_pictured(&app, BAND)?;
    assert!(shown_buttons(&app, EDIT_BANNER)?.is_empty());
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());

    app.op(Op::ChooseProfileBanner)?;
    app.until_logged("the change refused before any pick", NOT_YOURS_TO_CHANGE)?;
    assert!(!app.view()?.user_info.banner.busy);
    Ok(())
}

#[test]
fn a_persons_banner_opens_whole_and_their_avatar_folds_it_while_it_has_the_keyboard() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ, VERA)?;
    app.until("Vera's banner", |view| {
        shows_banner(view, VERA, "ready").then_some(())
    })?;
    until_unfolded(&app, VERA_NAME)?;
    let name = plain(VERA_NAME);
    app.click(VIEW_BANNER)?;
    let banner = views_picture(&app, "banner", &name)?;
    assert_eq!((banner.source_width, banner.source_height), BANNER_SIZE);
    assert_eq!(viewed(&app)?.mxc, VERA_BANNER);
    app.key(ESCAPE)?;
    closed(&app)?;
    until_unfolded(&app, VERA_NAME)?;

    app.key(TAB)?;
    ringed(&app, VIEW_BANNER)?;
    app.key(ENTER)?;
    views_picture(&app, "banner", &name)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    ringed(&app, VIEW_BANNER)?;
    until_unfolded(&app, VERA_NAME)?;

    app.key(TAB)?;
    ringed(&app, VIEW_AVATAR)?;
    until_folded(&app, VERA_NAME)?;
    app.key(ENTER)?;
    views_picture(&app, "avatar", &name)?;
    assert!(folded(&app, VERA_NAME)?.is_some());
    app.key(ESCAPE)?;
    closed(&app)?;
    ringed(&app, VIEW_AVATAR)?;
    app.key(TAB)?;
    until_unfolded(&app, VERA_NAME)?;
    Ok(())
}
