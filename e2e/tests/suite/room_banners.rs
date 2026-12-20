use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_BANNERS};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{BOOK, MATRIX_HQ, RUST};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::RoomInfoDto;

const BAND: &str = "RoomBannerImage";
const COVER: &str = "SheetCover";
const AVATAR: &str = "Avatar";
const PICTURE: &str = "Image";
const MATRIX_HQ_BANNER: &str = "matrix-hq";
const BOOK_BANNER: &str = "book-club";
const FOLLOW_ANSWERED: &str = "demo: the room's banner";
const SHEET_WINDOW: (u32, u32) = (900, 760);
const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
const SHOW_THE_PANE: &str = "Show the room info panel";
const SIXTEEN_BY_NINE: f64 = 16.0 / 9.0;
const LEEWAY: f64 = 1.0;

fn shows_banner(info: &RoomInfoDto, room_id: &str, state: &str) -> bool {
    info.open && info.room_id.as_deref() == Some(room_id) && info.banner.state == state
}

fn settled(info: &RoomInfoDto, room_id: &str) -> bool {
    shows_banner(info, room_id, "ready") && info.roster == "ready" && info.avatars_ready > 0
}

fn shown_bands(app: &App) -> Result<Vec<Element>, Failure> {
    Ok(app
        .elements(BAND)?
        .into_iter()
        .filter(Element::shown)
        .collect())
}

fn pictured(app: &App, element: &Element) -> Result<bool, Failure> {
    Ok(app
        .descendants(element, PICTURE)?
        .iter()
        .any(Element::shown))
}

fn until_pictured(app: &App, type_name: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("a {type_name} with its picture"), |app| {
        for element in app.elements(type_name)?.into_iter().filter(Element::shown) {
            if pictured(app, &element)? {
                return Ok(Some(element));
            }
        }
        Ok(None)
    })
}

fn open_sheet(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the sheet open", |view| {
        (view.room_info.open && view.room_info.room_id.as_deref() == Some(room_id)).then_some(())
    })
}

fn assert_avatar_on_the_edge(app: &App, band: &Element) -> Outcome {
    let cover = app.element(COVER)?;
    let avatar = app
        .descendants(&cover, AVATAR)?
        .into_iter()
        .find(Element::shown)
        .ok_or_else(|| Failure::new("the cover has no avatar"))?;
    let (_, centre) = avatar.centre();
    let edge = band.y + band.height;
    assert!(
        (centre - edge).abs() < LEEWAY,
        "the avatar's centre at {centre}, the banner's edge at {edge}"
    );
    assert!(
        (band.height - band.width / SIXTEEN_BY_NINE).abs() < LEEWAY,
        "the banner is {}x{}",
        band.width,
        band.height
    );
    Ok(())
}

#[test]
fn a_banner_tops_the_rooms_sheet_at_sixteen_by_nine_with_the_avatar_on_its_edge() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    let info = app.until("Matrix HQ's banner and members", |view| {
        settled(&view.room_info, MATRIX_HQ).then(|| view.room_info.clone())
    })?;
    assert_eq!(info.banner.mxc.as_deref(), Some(MATRIX_HQ_BANNER));
    let band = until_pictured(&app, BAND)?;
    until_pictured(&app, COVER)?;
    assert_avatar_on_the_edge(&app, &band)?;
    app.golden_of("sheet", "DialogCard")
}

#[test]
fn the_docked_pane_shows_each_rooms_own_banner_and_none_where_a_room_has_none() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    app.select_room(MATRIX_HQ)?;
    app.click(SHOW_THE_PANE)?;
    app.until("Matrix HQ's banner and members in the pane", |view| {
        (view.room_info.placement == "pane" && settled(&view.room_info, MATRIX_HQ)).then_some(())
    })?;
    let band = until_pictured(&app, BAND)?;
    until_pictured(&app, COVER)?;
    assert_avatar_on_the_edge(&app, &band)?;
    app.golden_of("pane", "RoomInfoPane")?;

    app.select_room(BOOK)?;
    let book = app.until("the book club's banner", |view| {
        shows_banner(&view.room_info, BOOK, "ready").then(|| view.room_info.clone())
    })?;
    assert_eq!(book.banner.mxc.as_deref(), Some(BOOK_BANNER));
    until_pictured(&app, BAND)?;

    app.select_room(RUST)?;
    app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then_some(())
    })?;
    app.until_inspected("the banner gone", |app| {
        Ok(shown_bands(app)?.is_empty().then_some(()))
    })?;
    Ok(())
}

#[test]
fn a_slow_banner_holds_the_rooms_colour_until_its_picture_lands_and_comes_back_at_once() -> Outcome
{
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(ROOM_BANNERS, "slow").window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("the banner known, its picture on its way", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "loading").then_some(())
    })?;
    let bands = shown_bands(&app)?;
    let [band] = bands.as_slice() else {
        return Err(Failure::new(format!(
            "{} banners shown, not one",
            bands.len()
        )));
    };
    assert!(!pictured(&app, band)?);

    app.until("the picture landed", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    assert_eq!(app.logged_times(FOLLOW_ANSWERED), 1);

    app.op(Op::CloseRoomInfo)?;
    app.until("the sheet closed", |view| {
        (!view.room_info.open).then_some(())
    })?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the banner back", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    assert_eq!(app.logged_times(FOLLOW_ANSWERED), 1);
    until_pictured(&app, BAND)?;
    Ok(())
}

#[test]
fn a_banner_whose_picture_does_not_download_leaves_the_sheet_without_one() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "fetch-fails")
            .window(width, height),
    )?;
    open_sheet(&app, MATRIX_HQ)?;
    let info = app.until("the banner failed", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "failed").then(|| view.room_info.clone())
    })?;
    assert_eq!(info.banner.mxc.as_deref(), Some(MATRIX_HQ_BANNER));
    until_pictured(&app, COVER)?;
    assert!(shown_bands(&app)?.is_empty());
    Ok(())
}
