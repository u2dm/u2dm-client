use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ATTACHMENTS, Demo, MOTION, ROOM_BANNERS};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    BOOK, MATRIX_HQ, RUST, SARAH_DM, SPACE_RUST, SPACE_RUST_INFRA, SPACE_RUST_WEB, SPACE_SOCIAL,
};
use u2dm_e2e::key::{DOWN, ENTER, ESCAPE, SHIFT, TAB};
use u2dm_e2e::sidebar::{list_space, open_space, until_row_ringed};
use u2dm_e2e::viewer::{VIEW_BANNER, closed, viewed, views_picture};
use u2dm_e2e::zoom::Area;
use u2dm_probe::command::{CreateRoom, ProbeCommand as Op};
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::RoomInfoDto;

const BAND: &str = "BannerImage";
const COVER: &str = "SheetCover";
const BANNER_COVER: &str = "BannerCover";
const TILE: &str = "ActionTile";
const TEXT: &str = "Text";
const AVATAR: &str = "Avatar";
const PICTURE: &str = "Image";
const MATRIX_HQ_BANNER: &str = "banner-matrix-hq";
const BOOK_BANNER: &str = "banner-book-club";
const FOLLOW_ANSWERED: &str = "demo: the room's banner";
const SHEET_WINDOW: (u32, u32) = (900, 760);
const WIDE_ENOUGH_FOR_THE_PANE: (u32, u32) = (1200, 800);
const SHOW_THE_PANE: &str = "Show the room info panel";
const SIXTEEN_BY_NINE: f64 = 16.0 / 9.0;
const FIVE_BY_TWO: f64 = 5.0 / 2.0;
const LEEWAY: f64 = 1.0;
const NAME_INSET: f64 = 16.0;
const OPAQUE: f64 = 0.99;
const ADD_A_BANNER: &str = "Add a banner...";
const EDIT_BANNER: &str = "Edit banner";
const CHOOSE_BANNER: &str = "Choose banner...";
const REMOVE_BANNER: &str = "Remove banner";
const BUTTON: &str = "Button";
const FOCUS_RING: &str = "FocusRing";
const PICK_A_BANNER: &str = "pick=assets/demo/banner-book-club.png";
const FIRST_UPLOAD: &str = "mxc://demo.local/banner-upload-1";
const CHANGED: &str = "demo: the room's banner is changed";
const RUST_NAME: &str = "Rust Programming";
const MATRIX_HQ_NAME: &str = "Matrix HQ";
const SPACE_BAND: &str = "SpaceBand";
const SPACE_HEADER_BAND: &str = "SpaceHeaderBand";
const SIDEBAR_SEARCH: &str = "SidebarSearch";
const HEADER_ROW: f64 = 52.0;
const ROOM_ROW: &str = "RoomRow";
const COLUMN_HEADER: &str = "RoomColumnHeader";
const PARENT_STRIP: &str = "ParentStrip";
const PARENT_STRIP_ROW: f64 = 32.0;
const SIDEBAR: &str = "Sidebar";
const SOCIAL_BANNER: &str = "banner-social";
const INFRA_BANNER: &str = "banner-rust-infra";
const SOCIAL_NAME: &str = "Social";
const RUST_SPACE_NAME: &str = "Rust";
const SHORT_WINDOW: (u32, u32) = (900, 480);
const SHORTEST_WINDOW: (u32, u32) = (900, 420);
const SCROLL_DOWN_A_STEP: f64 = -20.0;
const SCROLL_DOWN_A_LITTLE: f64 = -60.0;
const SCROLL_DOWN_TO_THE_END: f64 = -900.0;
const COPY_LINK: &str = "Copy link";
const SPACE_TILE: &str = "SpaceTile";
const CREATED_SPACE: &str = "!created-1:demo.local";
const BANNER_SIZE: (i32, i32) = (1280, 720);
const SOCIAL_FIRST_ROOM: &str = "sticker spam, unread";
const STOPS_BACK_FROM_THE_FIRST_ROOM_TO_THE_BANNER: usize = 5;
const ROW_RING_INSET: f64 = 4.0;
const CREATED_SPACE_NAME: &str = "Hiking club";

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

fn ringed(app: &App, element: &Element) -> Result<bool, Failure> {
    Ok(app
        .elements(FOCUS_RING)?
        .iter()
        .any(|ring| ring.shown() && ring.covers(element)))
}

fn until_first_focus_in_the_room_search(app: &App) -> Outcome {
    app.until_inspected("the first focus in the room search", |app| {
        for search in shown_of(app, SIDEBAR_SEARCH)? {
            if ringed(app, &search)? {
                return Ok(Some(()));
            }
        }
        Ok(None)
    })
}

fn until_ringed(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the focus ring on {label:?}"), |app| {
        for button in shown_buttons(app, label)? {
            if ringed(app, &button)? {
                return Ok(Some(button));
            }
        }
        Ok(None)
    })
}

fn until_row_ringed_in_place(app: &App, row: &Element) -> Outcome {
    let inside = Area::of(row).grown(-ROW_RING_INSET);
    app.until_inspected("the focus ring on the row, where it was", |app| {
        Ok(app
            .elements(FOCUS_RING)?
            .iter()
            .any(|ring| ring.shown() && Area::of(ring).near(&inside))
            .then_some(()))
    })
}

fn banner_known(info: &RoomInfoDto, room_id: &str) -> bool {
    info.open && info.room_id.as_deref() == Some(room_id) && info.banner.state != "unknown"
}

fn lists_banner(view: &ViewDto, space_id: &str, state: &str) -> bool {
    let listed = &view.directory.listed_space;
    listed.id == space_id && listed.banner.state == state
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

fn first_of(app: &App, type_name: &str) -> Result<Element, Failure> {
    shown_of(app, type_name)?
        .into_iter()
        .next()
        .ok_or_else(|| Failure::new(format!("no {type_name} is shown")))
}

fn open_space_menu(app: &App, name: &str) -> Outcome {
    app.click(&format!("Actions for the space {name}"))?;
    until_button(app, COPY_LINK).map(drop)
}

fn list_bands(app: &App) -> Result<Vec<Element>, Failure> {
    Ok(shown_of(app, SPACE_BAND)?
        .into_iter()
        .filter(|band| band.is_plain(SPACE_BAND))
        .collect())
}

fn bar_height(app: &App) -> Result<f64, Failure> {
    let strip = if shown_of(app, PARENT_STRIP)?.is_empty() {
        0.0
    } else {
        PARENT_STRIP_ROW
    };
    Ok(strip + HEADER_ROW)
}

fn space_unfolded(app: &App, name: &str) -> Result<Option<Element>, Failure> {
    let title = app
        .labelled(&format!("Actions for the space {name}"))?
        .into_iter()
        .find(Element::shown);
    let (Some(band), Some(header), Some(title)) = (
        shown_of(app, SPACE_HEADER_BAND)?.into_iter().next(),
        shown_of(app, COLUMN_HEADER)?.into_iter().next(),
        title,
    ) else {
        return Ok(None);
    };
    let bottom = band.y + band.height;
    let whole = bar_height(app)? + header.width / SIXTEEN_BY_NINE;
    let unfolded = (header.height - whole).abs() < LEEWAY
        && (band.y - header.y).abs() < LEEWAY
        && (bottom - (header.y + header.height)).abs() < LEEWAY
        && title.y > bottom - HEADER_ROW
        && list_bands(app)?.is_empty()
        && pictured(app, &band)?;
    Ok(unfolded.then_some(band))
}

fn until_space_unfolded(app: &App, name: &str) -> Result<Element, Failure> {
    app.until_inspected(
        &format!("{name}'s banner unfolded behind its header"),
        |app| space_unfolded(app, name),
    )
}

fn space_folded(app: &App) -> Result<Option<Element>, Failure> {
    let Some(header) = shown_of(app, COLUMN_HEADER)?.into_iter().next() else {
        return Ok(None);
    };
    if (header.height - bar_height(app)?).abs() >= LEEWAY
        || !shown_of(app, SPACE_HEADER_BAND)?.is_empty()
    {
        return Ok(None);
    }
    let Some(band) = list_bands(app)?.into_iter().next() else {
        return Ok(None);
    };
    Ok(pictured(app, &band)?.then_some(band))
}

fn until_space_folded(app: &App) -> Result<Element, Failure> {
    app.until_inspected(
        "the listed space's banner folded into its room list",
        space_folded,
    )
}

fn assert_sixteen_by_nine(band: &Element) {
    assert!(
        (band.height - band.width / SIXTEEN_BY_NINE).abs() < LEEWAY,
        "the banner is {}x{}",
        band.width,
        band.height
    );
}

fn assert_spans_the_column(band: &Element, header: &Element) {
    assert!(
        (band.x - header.x).abs() < LEEWAY && (band.width - header.width).abs() < LEEWAY,
        "the banner spans {} from {}, the room column {} from {}",
        band.width,
        band.x,
        header.width,
        header.x
    );
}

fn open_sheet(app: &App, room_id: &str) -> Outcome {
    app.select_room(room_id)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    app.until("the sheet open", |view| {
        (view.room_info.open && view.room_info.room_id.as_deref() == Some(room_id)).then_some(())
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
        shown_bands(app)?.into_iter().next(),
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
        shown_bands(app)?.into_iter().next(),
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
    app.until_inspected(&format!("{name}'s banner unfolded over its cover"), |app| {
        unfolded(app, name)
    })
}

fn until_folded(app: &App, name: &str) -> Result<Element, Failure> {
    app.until_inspected(
        &format!("{name}'s banner folded to 5:2 with the avatar on its edge"),
        |app| folded(app, name),
    )
}

#[test]
fn a_banner_unfolds_over_the_rooms_cover_at_the_top_and_folds_to_five_by_two_as_it_scrolls()
-> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    let info = app.until("Matrix HQ's banner and members", |view| {
        settled(&view.room_info, MATRIX_HQ).then(|| view.room_info.clone())
    })?;
    assert_eq!(info.banner.mxc.as_deref(), Some(MATRIX_HQ_BANNER));
    until_pictured(&app, BAND)?;
    let band = until_unfolded(&app, MATRIX_HQ_NAME)?;
    app.golden_of("unfolded", "DialogCard")?;

    app.scroll_over(&band, 0.0, SCROLL_DOWN_A_LITTLE)?;
    let folded = until_folded(&app, MATRIX_HQ_NAME)?;
    assert!(
        (folded.y - (band.y + SCROLL_DOWN_A_LITTLE)).abs() < LEEWAY,
        "the folded banner starts at {}, scrolled from {}",
        folded.y,
        band.y
    );
    app.golden_of("folded", "DialogCard")?;

    app.scroll_over(&folded, 0.0, -SCROLL_DOWN_A_LITTLE)?;
    until_unfolded(&app, MATRIX_HQ_NAME)?;
    Ok(())
}

fn fold_heights(app: &App, band: &Element) -> Result<Vec<f64>, Failure> {
    app.scroll_over(band, 0.0, SCROLL_DOWN_A_LITTLE)?;
    let readings = app.readings_until("the banner folded to 5:2", band, |reading| {
        (reading.height - reading.width / FIVE_BY_TWO).abs() < LEEWAY
    })?;
    Ok(readings.iter().map(|reading| reading.height).collect())
}

#[test]
fn with_reduced_motion_the_sheets_banner_folds_at_once() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(MOTION, "reduced").window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    let band = until_unfolded(&app, MATRIX_HQ_NAME)?;
    let folded_height = band.width / FIVE_BY_TWO;
    let heights = fold_heights(&app, &band)?;
    assert!(
        heights
            .iter()
            .all(|&height| (height - band.height).abs() < LEEWAY
                || (height - folded_height).abs() < LEEWAY),
        "{heights:?}"
    );
    Ok(())
}

#[test]
fn with_full_motion_the_sheets_banner_folds_through_its_heights() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    let band = until_unfolded(&app, MATRIX_HQ_NAME)?;
    let folded_height = band.width / FIVE_BY_TWO;
    let heights = fold_heights(&app, &band)?;
    assert!(
        heights
            .iter()
            .any(|&height| height < band.height - LEEWAY && height > folded_height + LEEWAY),
        "{heights:?}"
    );
    Ok(())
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
    until_pictured(&app, BAND)?;
    until_unfolded(&app, MATRIX_HQ_NAME)?;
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

#[test]
fn add_a_banner_chooses_a_picture_that_tops_the_sheet_once_the_room_has_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_sheet(&app, RUST)?;
    let info = app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then(|| view.room_info.clone())
    })?;
    assert!(info.may_change_banner);
    assert!(shown_buttons(&app, EDIT_BANNER)?.is_empty());
    let add = until_button(&app, ADD_A_BANNER)?;
    app.click_element(&add)?;
    app.until("the change under way", |view| {
        (shows_banner(&view.room_info, RUST, "none") && view.room_info.banner.busy).then_some(())
    })?;
    let chosen = app.until("the chosen banner shown", |view| {
        (shows_banner(&view.room_info, RUST, "ready") && !view.room_info.banner.busy)
            .then(|| view.room_info.clone())
    })?;
    assert_eq!(chosen.banner.mxc.as_deref(), Some(FIRST_UPLOAD));
    assert_eq!(chosen.error.kind, "none");
    assert_eq!(app.logged_times(CHANGED), 1);
    until_pictured(&app, BAND)?;
    until_unfolded(&app, RUST_NAME)?;
    until_button(&app, EDIT_BANNER)?;
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn edit_banner_removes_the_banner_by_keyboard_and_its_chip_keeps_the_focus() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    until_button(&app, EDIT_BANNER)?;
    app.key(TAB)?;
    until_ringed(&app, VIEW_BANNER)?;
    app.key(TAB)?;
    until_ringed(&app, EDIT_BANNER)?;

    app.key(ENTER)?;
    until_ringed(&app, CHOOSE_BANNER)?;
    app.key(DOWN)?;
    until_ringed(&app, REMOVE_BANNER)?;
    app.key(ENTER)?;
    let removed = app.until("the banner removed", |view| {
        (shows_banner(&view.room_info, MATRIX_HQ, "none") && !view.room_info.banner.busy)
            .then(|| view.room_info.clone())
    })?;
    assert!(removed.open);
    assert_eq!(removed.error.kind, "none");
    app.until_inspected("the band gone", |app| {
        Ok(shown_bands(app)?.is_empty().then_some(()))
    })?;
    until_ringed(&app, ADD_A_BANNER)?;
    assert!(shown_buttons(&app, REMOVE_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn a_change_that_outlives_its_sheet_shows_at_once_when_the_sheet_opens_again() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_sheet(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then_some(())
    })?;
    app.op(Op::ChooseRoomBanner { room_id: None })?;
    app.until("the change under way", |view| {
        view.room_info.banner.busy.then_some(())
    })?;
    app.op(Op::CloseRoomInfo)?;
    app.until("the sheet closed", |view| {
        (!view.room_info.open).then_some(())
    })?;
    app.until_logged("the banner sent with the sheet closed", CHANGED)?;
    app.op(Op::OpenRoomInfo { room_id: None })?;
    let reopened = app.until("the sheet open again", |view| {
        banner_known(&view.room_info, RUST).then(|| view.room_info.clone())
    })?;
    assert_eq!(reopened.banner.mxc.as_deref(), Some(FIRST_UPLOAD));
    assert!(!reopened.banner.busy);
    app.until("its picture", |view| {
        shows_banner(&view.room_info, RUST, "ready").then_some(())
    })?;
    until_pictured(&app, BAND)?;
    Ok(())
}

#[test]
fn a_change_or_removal_the_homeserver_refuses_says_so_in_the_sheet() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "change-fails,remove-fails")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_sheet(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then_some(())
    })?;
    app.click_element(&until_button(&app, ADD_A_BANNER)?)?;
    let refused = app.until("the change refused", |view| {
        (view.room_info.error.kind == "banner-change-failed").then(|| view.room_info.clone())
    })?;
    assert_eq!(refused.error.detail, RUST_NAME);
    assert_eq!(refused.banner.state, "none");
    assert!(!refused.banner.busy);
    app.until_labelled(&format!("Could not change the banner of {RUST_NAME}"))?;
    until_button(&app, ADD_A_BANNER)?;

    app.op(Op::CloseRoomInfo)?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    app.click_element(&until_button(&app, EDIT_BANNER)?)?;
    app.click_element(&until_button(&app, REMOVE_BANNER)?)?;
    let kept = app.until("the removal refused", |view| {
        (view.room_info.error.kind == "banner-remove-failed").then(|| view.room_info.clone())
    })?;
    assert_eq!(kept.error.detail, MATRIX_HQ_NAME);
    assert_eq!(kept.banner.state, "ready");
    assert!(!kept.banner.busy);
    app.until_labelled(&format!("Could not remove the banner of {MATRIX_HQ_NAME}"))?;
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
    open_sheet(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then_some(())
    })?;
    app.op(Op::ChooseRoomBanner { room_id: None })?;
    let refused = app.until("the picture refused", |view| {
        (view.room_info.error.kind == "attachment-too-large").then(|| view.room_info.clone())
    })?;
    assert_eq!(refused.error.detail, "1.0 KB");
    assert_eq!(refused.banner.state, "none");
    assert!(!refused.banner.busy);
    Ok(())
}

#[test]
fn without_the_power_to_change_it_the_sheet_offers_no_banner_controls() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "no-permission")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    open_sheet(&app, MATRIX_HQ)?;
    let info = app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then(|| view.room_info.clone())
    })?;
    assert!(!info.may_change_banner);
    until_pictured(&app, BAND)?;
    assert!(shown_buttons(&app, EDIT_BANNER)?.is_empty());

    app.op(Op::ChooseRoomBanner { room_id: None })?;
    app.until_logged(
        "the change refused before any pick",
        "the room is not listed or its banner is not yours to change",
    )?;
    assert!(!app.view()?.room_info.banner.busy);

    app.op(Op::CloseRoomInfo)?;
    open_sheet(&app, RUST)?;
    app.until("Rust without a banner", |view| {
        shows_banner(&view.room_info, RUST, "none").then_some(())
    })?;
    until_pictured(&app, COVER)?;
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn a_direct_chat_without_a_banner_offers_none_to_add() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, SARAH_DM)?;
    let info = app.until("the chat without a banner", |view| {
        shows_banner(&view.room_info, SARAH_DM, "none").then(|| view.room_info.clone())
    })?;
    assert!(info.is_direct);
    assert!(info.may_change_banner);
    until_pictured(&app, COVER)?;
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());
    Ok(())
}

#[test]
fn a_listed_spaces_banner_unfolds_behind_its_header_and_folds_into_its_room_list_as_it_scrolls()
-> Outcome {
    let (width, height) = SHORT_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    until_first_focus_in_the_room_search(&app)?;
    list_space(&app, SPACE_SOCIAL)?;
    let listed = app.until("Social's banner", |view| {
        lists_banner(view, SPACE_SOCIAL, "ready").then(|| view.directory.listed_space.clone())
    })?;
    assert_eq!(listed.banner.mxc.as_deref(), Some(SOCIAL_BANNER));
    assert!(listed.may_change_banner);
    until_row_ringed(&app, SOCIAL_FIRST_ROOM)?;
    let unfolded = until_space_unfolded(&app, SOCIAL_NAME)?;
    let header = app.element(COLUMN_HEADER)?;
    assert_spans_the_column(&unfolded, &header);
    let first = first_of(&app, ROOM_ROW)?;
    assert!(
        (first.y - (header.y + header.height)).abs() < LEEWAY,
        "the first room starts at {}, the unfolded header ends at {}",
        first.y,
        header.y + header.height
    );
    app.golden_of("unfolded", SIDEBAR)?;

    app.scroll_over(&first, 0.0, SCROLL_DOWN_A_LITTLE)?;
    let band = until_space_folded(&app)?;
    let header = app.element(COLUMN_HEADER)?;
    assert_sixteen_by_nine(&band);
    assert_spans_the_column(&band, &header);
    assert!(
        (band.y - (header.y + header.height + SCROLL_DOWN_A_LITTLE)).abs() < LEEWAY,
        "the folded banner starts at {}, the header ends at {}",
        band.y,
        header.y + header.height
    );
    let moved = app.reread(&first)?;
    assert!(
        (moved.y - (first.y + SCROLL_DOWN_A_LITTLE)).abs() < LEEWAY,
        "the first room moved from {} to {}, not by the wheel alone",
        first.y,
        moved.y
    );
    app.golden_of("folded", SIDEBAR)?;

    app.scroll_over(&moved, 0.0, SCROLL_DOWN_TO_THE_END)?;
    app.until_inspected("the banner scrolled out of the list", |app| {
        Ok(list_bands(app)?
            .iter()
            .all(|gone| gone.y + gone.height <= header.y + header.height + LEEWAY)
            .then_some(()))
    })?;
    for _ in 0..2 {
        app.scroll_over(&first_of(&app, ROOM_ROW)?, 0.0, -SCROLL_DOWN_TO_THE_END)?;
    }
    until_space_unfolded(&app, SOCIAL_NAME)?;
    Ok(())
}

#[test]
fn a_subspace_shows_its_own_banner_with_the_way_back_on_it_and_a_space_without_one_none() -> Outcome
{
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    list_space(&app, SPACE_RUST)?;
    app.until("Rust without a banner", |view| {
        lists_banner(view, SPACE_RUST, "none").then_some(())
    })?;
    app.until_shown(ROOM_ROW)?;
    assert!(shown_of(&app, SPACE_BAND)?.is_empty());

    open_space(&app, SPACE_RUST_INFRA)?;
    let infra = app.until("Infra's own banner", |view| {
        lists_banner(view, SPACE_RUST_INFRA, "ready").then(|| view.directory.listed_space.clone())
    })?;
    assert_eq!(infra.banner.mxc.as_deref(), Some(INFRA_BANNER));
    let band = until_space_unfolded(&app, "Infra")?;
    assert_spans_the_column(&band, &app.element(COLUMN_HEADER)?);
    let strip = app.element(PARENT_STRIP)?;
    assert!(
        strip.y > band.y && strip.y + strip.height <= band.y + band.height - HEADER_ROW + LEEWAY,
        "the way back lies from {} to {}, not on the banner that ends at {} with the title",
        strip.y,
        strip.y + strip.height,
        band.y + band.height
    );
    app.golden_of("nested", SIDEBAR)?;

    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    app.until("Web without a banner", |view| {
        lists_banner(view, SPACE_RUST_WEB, "none").then_some(())
    })?;
    app.until_inspected("the banner gone", |app| {
        Ok(shown_of(app, SPACE_BAND)?.is_empty().then_some(()))
    })?;
    Ok(())
}

#[test]
fn the_space_menu_adds_a_banner_to_the_listed_space_and_removes_it() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "slow")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    list_space(&app, SPACE_RUST)?;
    app.until("Rust without a banner", |view| {
        lists_banner(view, SPACE_RUST, "none").then_some(())
    })?;
    open_space_menu(&app, RUST_SPACE_NAME)?;
    let add = until_button(&app, ADD_A_BANNER)?;
    assert!(shown_buttons(&app, CHOOSE_BANNER)?.is_empty());
    assert!(shown_buttons(&app, REMOVE_BANNER)?.is_empty());
    app.click_element(&add)?;
    app.until("the change under way", |view| {
        (lists_banner(view, SPACE_RUST, "none") && view.directory.listed_space.banner.busy)
            .then_some(())
    })?;
    let chosen = app.until("Rust's chosen banner", |view| {
        (lists_banner(view, SPACE_RUST, "ready") && !view.directory.listed_space.banner.busy)
            .then(|| view.clone())
    })?;
    assert_eq!(
        chosen.directory.listed_space.banner.mxc.as_deref(),
        Some(FIRST_UPLOAD)
    );
    assert_eq!(chosen.toast.kind, "none");
    assert_eq!(app.logged_times(CHANGED), 1);
    until_space_unfolded(&app, RUST_SPACE_NAME)?;

    open_space_menu(&app, RUST_SPACE_NAME)?;
    until_button(&app, CHOOSE_BANNER)?;
    let remove = until_button(&app, REMOVE_BANNER)?;
    assert!(shown_buttons(&app, ADD_A_BANNER)?.is_empty());
    app.click_element(&remove)?;
    let removed = app.until("the banner removed", |view| {
        (lists_banner(view, SPACE_RUST, "none") && !view.directory.listed_space.banner.busy)
            .then(|| view.clone())
    })?;
    assert_eq!(removed.toast.kind, "none");
    app.until_inspected("the band gone", |app| {
        Ok(shown_of(app, SPACE_BAND)?.is_empty().then_some(()))
    })?;
    Ok(())
}

#[test]
fn a_subspaces_banner_folds_under_the_way_back_and_moves_its_rows_by_the_scroll_alone() -> Outcome {
    let (width, height) = SHORTEST_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_WEB)?;
    app.until("Web without a banner", |view| {
        lists_banner(view, SPACE_RUST_WEB, "none").then_some(())
    })?;
    app.op(Op::ChooseRoomBanner {
        room_id: Some(SPACE_RUST_WEB.to_owned()),
    })?;
    app.until("Web's chosen banner", |view| {
        (lists_banner(view, SPACE_RUST_WEB, "ready") && !view.directory.listed_space.banner.busy)
            .then_some(())
    })?;
    until_space_unfolded(&app, "Web")?;

    let first = first_of(&app, ROOM_ROW)?;
    app.scroll_over(&first, 0.0, SCROLL_DOWN_A_STEP)?;
    let folded = until_space_folded(&app)?;
    assert_sixteen_by_nine(&folded);
    let header = app.element(COLUMN_HEADER)?;
    assert!(
        (folded.y - (header.y + header.height + SCROLL_DOWN_A_STEP)).abs() < LEEWAY,
        "the folded banner starts at {}, the header ends at {}",
        folded.y,
        header.y + header.height
    );
    let moved = app.reread(&first)?;
    assert!(
        (moved.y - (first.y + SCROLL_DOWN_A_STEP)).abs() < LEEWAY,
        "the first row moved from {} to {}, not by the wheel alone",
        first.y,
        moved.y
    );
    Ok(())
}

#[test]
fn a_level_opened_from_a_folded_banner_shows_its_own_unfolded_at_once() -> Outcome {
    let (width, height) = SHORT_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_INFRA)?;
    app.until("Infra's banner", |view| {
        lists_banner(view, SPACE_RUST_INFRA, "ready").then_some(())
    })?;
    list_space(&app, SPACE_SOCIAL)?;
    app.until("Social's banner", |view| {
        lists_banner(view, SPACE_SOCIAL, "ready").then_some(())
    })?;
    until_space_unfolded(&app, SOCIAL_NAME)?;
    app.scroll_over(&first_of(&app, ROOM_ROW)?, 0.0, SCROLL_DOWN_A_LITTLE)?;
    until_space_folded(&app)?;

    let header = app.element(COLUMN_HEADER)?;
    let bar = HEADER_ROW + PARENT_STRIP_ROW;
    let unfolded = bar + header.width / SIXTEEN_BY_NINE;
    open_space(&app, SPACE_RUST_INFRA)?;
    let readings = app.readings_until("Infra's banner unfolded", &header, |reading| {
        (reading.height - unfolded).abs() < LEEWAY
    })?;
    let heights: Vec<f64> = readings.iter().map(|reading| reading.height).collect();
    assert!(
        heights.iter().all(|height| {
            [HEADER_ROW, bar, unfolded]
                .iter()
                .any(|still| (height - still).abs() < LEEWAY)
        }),
        "{heights:?}"
    );
    Ok(())
}

#[test]
fn a_change_or_removal_of_a_spaces_banner_the_homeserver_refuses_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "change-fails,remove-fails")
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    list_space(&app, SPACE_RUST)?;
    app.until("Rust without a banner", |view| {
        lists_banner(view, SPACE_RUST, "none").then_some(())
    })?;
    app.op(Op::ChooseRoomBanner {
        room_id: Some(SPACE_RUST.to_owned()),
    })?;
    let refused = app.until("the change refused", |view| {
        (view.toast.kind == "banner-change-failed").then(|| view.clone())
    })?;
    assert_eq!(refused.toast.detail.as_deref(), Some(RUST_SPACE_NAME));
    assert_eq!(refused.directory.listed_space.banner.state, "none");
    assert!(!refused.directory.listed_space.banner.busy);

    list_space(&app, SPACE_SOCIAL)?;
    app.until("Social's banner", |view| {
        lists_banner(view, SPACE_SOCIAL, "ready").then_some(())
    })?;
    open_space_menu(&app, SOCIAL_NAME)?;
    app.click_element(&until_button(&app, REMOVE_BANNER)?)?;
    let kept = app.until("the removal refused", |view| {
        (view.toast.kind == "banner-remove-failed").then(|| view.clone())
    })?;
    assert_eq!(kept.toast.detail.as_deref(), Some(SOCIAL_NAME));
    assert_eq!(kept.directory.listed_space.banner.state, "ready");
    assert!(!kept.directory.listed_space.banner.busy);
    until_pictured(&app, SPACE_BAND)?;
    Ok(())
}

#[test]
fn only_the_listed_spaces_menu_offers_its_banner_and_another_spaces_tile_none() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    list_space(&app, SPACE_RUST)?;
    open_space(&app, SPACE_RUST_INFRA)?;
    app.until("Infra's own banner", |view| {
        lists_banner(view, SPACE_RUST_INFRA, "ready").then_some(())
    })?;
    open_space_menu(&app, "Infra")?;
    until_button(&app, CHOOSE_BANNER)?;
    until_button(&app, REMOVE_BANNER)?;
    app.key(ESCAPE)?;
    app.until_inspected("the menu closed", |app| {
        Ok(shown_buttons(app, COPY_LINK)?.is_empty().then_some(()))
    })?;

    let social = shown_of(&app, SPACE_TILE)?
        .into_iter()
        .find(|tile| {
            tile.label
                .as_deref()
                .is_some_and(|label| label.starts_with(SOCIAL_NAME))
        })
        .ok_or_else(|| Failure::new("Social has no tile in the rail"))?;
    app.hover(&social)?;
    app.op(Op::ContextPress)?;
    until_button(&app, COPY_LINK)?;
    for label in [ADD_A_BANNER, CHOOSE_BANNER, REMOVE_BANNER] {
        assert!(
            shown_buttons(&app, label)?.is_empty(),
            "Social's menu offers {label}"
        );
    }
    Ok(())
}

#[test]
fn without_the_power_to_change_it_the_space_menu_offers_no_banner_rows() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_BANNERS, "no-permission")
            .window(width, height),
    )?;
    list_space(&app, SPACE_SOCIAL)?;
    let listed = app.until("Social's banner", |view| {
        lists_banner(view, SPACE_SOCIAL, "ready").then(|| view.directory.listed_space.clone())
    })?;
    assert!(!listed.may_change_banner);
    until_pictured(&app, SPACE_BAND)?;
    open_space_menu(&app, SOCIAL_NAME)?;
    for label in [ADD_A_BANNER, CHOOSE_BANNER, REMOVE_BANNER] {
        assert!(
            shown_buttons(&app, label)?.is_empty(),
            "the menu offers {label}"
        );
    }
    Ok(())
}

#[test]
fn a_new_space_without_rooms_shows_the_banner_it_is_given_behind_its_header() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ATTACHMENTS, PICK_A_BANNER)
            .window(width, height),
    )?;
    app.until("the room list", |view| {
        (!view.directory.rooms.is_empty()).then_some(())
    })?;
    app.op(Op::OpenCreateSpace)?;
    app.until("the New space form", |view| {
        (view.create_room.status == "editing" && view.create_room.kind == "space").then_some(())
    })?;
    app.op(Op::CreateRoom(CreateRoom {
        name: CREATED_SPACE_NAME.to_owned(),
        kind: "space".to_owned(),
        ..CreateRoom::default()
    }))?;
    app.until("the new space listed", |view| {
        (view.directory.listed_space.id == CREATED_SPACE && view.invite_people.open).then_some(())
    })?;
    app.op(Op::CloseInvitePeople)?;
    let empty = app.until("the new space without rooms or a banner", |view| {
        (lists_banner(view, CREATED_SPACE, "none") && !view.invite_people.open)
            .then(|| view.clone())
    })?;
    assert!(empty.directory.rooms.is_empty());
    assert!(empty.directory.listed_space.may_change_banner);

    open_space_menu(&app, CREATED_SPACE_NAME)?;
    app.click_element(&until_button(&app, ADD_A_BANNER)?)?;
    let given = app.until("its banner", |view| {
        (lists_banner(view, CREATED_SPACE, "ready") && !view.directory.listed_space.banner.busy)
            .then(|| view.directory.listed_space.clone())
    })?;
    assert_eq!(given.banner.mxc.as_deref(), Some(FIRST_UPLOAD));
    let band = until_space_unfolded(&app, CREATED_SPACE_NAME)?;
    assert_spans_the_column(&band, &app.element(COLUMN_HEADER)?);
    assert!(shown_of(&app, ROOM_ROW)?.is_empty());
    Ok(())
}

fn views_banner(app: &App, name: &str, mxc: &str) -> Outcome {
    let banner = views_picture(app, "banner", name)?;
    assert_eq!((banner.source_width, banner.source_height), BANNER_SIZE);
    assert_eq!(viewed(app)?.mxc, mxc);
    Ok(())
}

#[test]
fn a_rooms_banner_opens_whole_over_its_sheet_and_beside_its_chat() -> Outcome {
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(Demo::new().window(width, height))?;
    open_sheet(&app, MATRIX_HQ)?;
    app.until("Matrix HQ's banner", |view| {
        shows_banner(&view.room_info, MATRIX_HQ, "ready").then_some(())
    })?;
    until_unfolded(&app, MATRIX_HQ_NAME)?;
    app.key(TAB)?;
    until_ringed(&app, VIEW_BANNER)?;
    app.key(ENTER)?;
    views_banner(&app, MATRIX_HQ_NAME, MATRIX_HQ_BANNER)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    until_ringed(&app, VIEW_BANNER)?;
    assert_eq!(app.view()?.room_info.placement, "dialog");
    app.op(Op::CloseRoomInfo)?;
    app.until("the sheet closed", |view| {
        (!view.room_info.open).then_some(())
    })?;

    app.click(SHOW_THE_PANE)?;
    app.until("Matrix HQ's banner in the pane", |view| {
        (view.room_info.placement == "pane" && shows_banner(&view.room_info, MATRIX_HQ, "ready"))
            .then_some(())
    })?;
    until_unfolded(&app, MATRIX_HQ_NAME)?;
    app.click(VIEW_BANNER)?;
    views_banner(&app, MATRIX_HQ_NAME, MATRIX_HQ_BANNER)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    until_unfolded(&app, MATRIX_HQ_NAME)?;
    Ok(())
}

#[test]
fn a_listed_spaces_banner_opens_whole_from_its_header_and_from_its_room_list() -> Outcome {
    let (width, height) = SHORT_WINDOW;
    let app = App::launch(Demo::new().window(width, height))?;
    until_first_focus_in_the_room_search(&app)?;
    list_space(&app, SPACE_SOCIAL)?;
    app.until("Social's banner", |view| {
        lists_banner(view, SPACE_SOCIAL, "ready").then_some(())
    })?;
    until_row_ringed(&app, SOCIAL_FIRST_ROOM)?;
    until_space_unfolded(&app, SOCIAL_NAME)?;
    app.click(VIEW_BANNER)?;
    views_banner(&app, SOCIAL_NAME, SOCIAL_BANNER)?;
    app.key(ESCAPE)?;
    closed(&app)?;

    for _ in 0..STOPS_BACK_FROM_THE_FIRST_ROOM_TO_THE_BANNER {
        app.chord(&[SHIFT], TAB)?;
    }
    until_ringed(&app, VIEW_BANNER)?;
    app.key(ENTER)?;
    views_banner(&app, SOCIAL_NAME, SOCIAL_BANNER)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    until_ringed(&app, VIEW_BANNER)?;

    let first = first_of(&app, ROOM_ROW)?;
    app.scroll_over(&first, 0.0, SCROLL_DOWN_A_LITTLE)?;
    let folded = until_space_folded(&app)?;
    let first = app.reread(&first)?;
    app.click_element(&folded)?;
    views_banner(&app, SOCIAL_NAME, SOCIAL_BANNER)?;
    app.key(ESCAPE)?;
    closed(&app)?;
    until_row_ringed_in_place(&app, &first)?;
    assert!(
        space_folded(&app)?.is_some(),
        "the list went back to its top and unfolded the banner"
    );
    Ok(())
}
