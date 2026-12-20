use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, PROFILE_BANNERS, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{KAI, MATRIX_HQ, SQUARE, VERA};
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
const VERA_BANNER: &str = "vera";
const SHEET_WINDOW: (u32, u32) = (900, 760);
const SHORT_WINDOW: (u32, u32) = (900, 480);
const FIVE_BY_TWO: f64 = 5.0 / 2.0;
const LEEWAY: f64 = 1.0;
const NAME_INSET: f64 = 16.0;
const OPAQUE: f64 = 0.99;
const SCROLL_DOWN_A_LITTLE: f64 = -60.0;
const PROFILE_READ: &str = "demo: read the person's profile";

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
