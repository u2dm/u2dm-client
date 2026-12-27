use u2dm_probe::command::ProbeCommand;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::DirectoryDto;

use crate::app::App;
use crate::element::Element;
use crate::failure::{Failure, Outcome};
use crate::zoom::Area;

const ROW: &str = "RoomRow";
const FOCUS_RING: &str = "FocusRing";
const PRESS_CATCHER: &str = "PressCatcher";
const ROW_RING_INSET: f64 = 4.0;

pub fn listed_names(view: &ViewDto) -> Vec<&str> {
    view.directory
        .rooms
        .iter()
        .map(|room| room.name.as_str())
        .collect()
}

pub fn subspace_ids(directory: &DirectoryDto) -> Vec<&str> {
    directory
        .space_rows
        .iter()
        .map(|space| space.id.as_str())
        .collect()
}

pub fn rows(app: &App) -> Result<Vec<Element>, Failure> {
    let mut rows: Vec<Element> = app
        .elements(ROW)?
        .into_iter()
        .filter(Element::shown)
        .collect();
    rows.sort_by(|above, below| above.y.total_cmp(&below.y));
    Ok(rows)
}

pub fn until_rows(app: &App, labels: &[&str]) -> Result<Vec<Element>, Failure> {
    app.until_inspected(&format!("the rows {labels:?}"), |app| {
        let shown = rows(app)?;
        let as_wanted = shown.len() == labels.len()
            && shown
                .iter()
                .zip(labels)
                .all(|(row, label)| row.label.as_deref() == Some(*label));
        Ok(as_wanted.then_some(shown))
    })
}

pub fn until_row(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the row {label:?}"), |app| {
        Ok(rows(app)?
            .into_iter()
            .find(|row| row.label.as_deref() == Some(label)))
    })
}

pub fn until_row_ringed(app: &App, label: &str) -> Outcome {
    app.until_inspected(&format!("the focus ring on the row {label:?}"), |app| {
        let rings = app.elements(FOCUS_RING)?;
        let on_it = rows(app)?
            .iter()
            .filter(|row| row.label.as_deref() == Some(label))
            .map(|row| Area::of(row).grown(-ROW_RING_INSET))
            .any(|inside| {
                rings
                    .iter()
                    .any(|ring| ring.shown() && Area::of(ring).near(&inside))
            });
        Ok(on_it.then_some(()))
    })
}

pub fn guards_presses(app: &App) -> Result<bool, Failure> {
    Ok(!app.elements(PRESS_CATCHER)?.is_empty())
}

fn until_presses_are_taken(app: &App) -> Outcome {
    app.until_inspected("the room list taking presses", |app| {
        Ok((!guards_presses(app)?).then_some(()))
    })
}

pub fn open_row(app: &App, label: &str) -> Outcome {
    until_presses_are_taken(app)?;
    app.click_element(&until_row(app, label)?)
}

pub fn back_to(app: &App, space_name: &str) -> Outcome {
    until_presses_are_taken(app)?;
    app.click(&format!("Back to {space_name}"))
}

pub fn until_level(app: &App, space_id: &str) -> Result<DirectoryDto, Failure> {
    app.until(&format!("the level of {space_id}"), |view| {
        (view.directory.listed_space.id == space_id).then(|| view.directory.clone())
    })
}

pub fn list_space(app: &App, space_id: &str) -> Result<DirectoryDto, Failure> {
    app.until(&format!("{space_id} in the rail"), |view| {
        view.directory
            .spaces
            .iter()
            .any(|space| space.id == space_id)
            .then_some(())
    })?;
    app.op(ProbeCommand::SelectSpace {
        space_id: Some(space_id.to_owned()),
    })?;
    until_level(app, space_id)
}

pub fn open_space(app: &App, space_id: &str) -> Result<DirectoryDto, Failure> {
    app.op(ProbeCommand::OpenSpace {
        space_id: space_id.to_owned(),
    })?;
    until_level(app, space_id)
}
