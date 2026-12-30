use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, MOTION};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{RUST, SPACE_RUST};
use u2dm_e2e::sidebar::until_row;
use u2dm_probe::command::ProbeCommand as Op;

const TILE: &str = "SpaceTile";
const MARKER_WIDTH: f64 = 3.0;
const MARKER_HEIGHT: f64 = 36.0;
const LEEWAY: f64 = 0.5;
const RUST_ROW: &str = "Rust Programming";
const MENU_CARD: &str = "RoomMenuCard";
const OPAQUE: f64 = 0.99;

fn follow_the_desktop(app: &App) -> Result<Value, Failure> {
    app.until_logged(
        "the desktop's preference followed",
        "the UI follows the desktop's motion preference",
    )
}

fn marker_of(app: &App, space_name: &str) -> Result<Element, Failure> {
    let tile = app.until_inspected(&format!("the rail tile of {space_name}"), |app| {
        Ok(app.elements(TILE)?.into_iter().find(|tile| {
            tile.label
                .as_deref()
                .is_some_and(|label| label.starts_with(space_name))
        }))
    })?;
    app.descendants(&tile, "Rectangle")?
        .into_iter()
        .find(|part| (part.width - MARKER_WIDTH).abs() < LEEWAY && (part.x - tile.x).abs() < LEEWAY)
        .ok_or_else(|| Failure::new(format!("the tile of {space_name} has no marker")))
}

fn heights_while_selecting(
    app: &App,
    space_id: &str,
    marker: &Element,
) -> Result<Vec<f64>, Failure> {
    app.op(Op::SelectSpace {
        space_id: Some(space_id.to_owned()),
    })?;
    let readings = app.readings_until("the marker at its full height", marker, |reading| {
        reading.height > MARKER_HEIGHT - LEEWAY
    })?;
    Ok(readings
        .iter()
        .map(|reading| reading.height)
        .filter(|&height| height > 0.0)
        .collect())
}

#[test]
fn with_reduced_motion_from_the_desktop_the_rail_marker_jumps_into_place() -> Outcome {
    let app = App::launch(Demo::new().with(MOTION, "reduced").window(900, 760))?;
    let followed = follow_the_desktop(&app)?;
    assert_eq!(followed.get("reduced"), Some(&Value::Bool(true)));
    app.select_room(RUST)?;
    let marker = marker_of(&app, "Rust")?;
    let heights = heights_while_selecting(&app, SPACE_RUST, &marker)?;
    assert!(
        heights
            .iter()
            .all(|&height| (height - MARKER_HEIGHT).abs() < LEEWAY),
        "{heights:?}"
    );
    Ok(())
}

#[test]
fn with_full_motion_the_rail_marker_grows_into_place() -> Outcome {
    let app = App::launch(Demo::new().window(900, 760))?;
    app.select_room(RUST)?;
    let marker = marker_of(&app, "Rust")?;
    let heights = heights_while_selecting(&app, SPACE_RUST, &marker)?;
    assert!(
        heights
            .iter()
            .any(|&height| height < MARKER_HEIGHT - LEEWAY),
        "{heights:?}"
    );
    Ok(())
}

#[test]
fn with_reduced_motion_a_menu_still_fades_in() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(MOTION, "reduced")
            .window(900, 760)
            .slow_motion(),
    )?;
    follow_the_desktop(&app)?;
    app.hover(&until_row(&app, RUST_ROW)?)?;
    app.op(Op::ContextPress)?;
    let menu = app.until_inspected("the room's menu", |app| {
        Ok(app.elements(MENU_CARD)?.into_iter().next())
    })?;
    let readings =
        app.readings_until("the menu opaque", &menu, |reading| reading.opacity > OPAQUE)?;
    let opacities: Vec<f64> = readings.iter().map(|reading| reading.opacity).collect();
    assert!(
        opacities
            .iter()
            .any(|&opacity| opacity > 0.0 && opacity < OPAQUE),
        "{opacities:?}"
    );
    Ok(())
}
