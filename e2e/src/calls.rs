use u2dm_probe::command::{JoinCall, ProbeCommand};
use u2dm_probe::timeline::call::CallDump;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::calls::{ActiveCallDto, DeviceOptionDto};

use crate::app::App;
use crate::failure::{Failure, Outcome};

pub const LIVE: &str = "live";
const TILE: &str = "CallTileView";
const COMPOSER: &str = "ComposerField";

pub fn active(view: &ViewDto) -> Option<&ActiveCallDto> {
    view.call.active.as_ref()
}

pub fn call_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&ActiveCallDto) -> bool,
) -> Result<ActiveCallDto, Failure> {
    app.until(what, |view| {
        active(view).filter(|call| holds(call)).cloned()
    })
}

pub fn call_dump(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&CallDump) -> bool,
) -> Result<CallDump, Failure> {
    app.until_timeline(what, |timeline| {
        holds(&timeline.call).then(|| timeline.call.clone())
    })
}

pub fn staged(call: &ActiveCallDto) -> Option<&str> {
    call.stage.as_ref().map(|tile| tile.key.as_str())
}

pub fn call_in(app: &App, room_id: &str, phase: &str) -> Result<ActiveCallDto, Failure> {
    call_where(app, &format!("the call in {room_id} {phase}"), |call| {
        call.room_id == room_id && call.phase == phase
    })
}

pub fn join(app: &App, room_id: &str) -> Result<ActiveCallDto, Failure> {
    app.select_room(room_id)?;
    app.op(ProbeCommand::JoinCall(JoinCall::default()))?;
    call_in(app, room_id, LIVE)
}

pub fn tiles(call: &ActiveCallDto) -> Vec<(&str, &str)> {
    call.tiles
        .iter()
        .map(|tile| (tile.member.as_str(), tile.state.as_str()))
        .collect()
}

pub fn tile_state<'a>(call: &'a ActiveCallDto, member: &str) -> Option<&'a str> {
    call.tiles
        .iter()
        .find(|tile| tile.member == member)
        .map(|tile| tile.state.as_str())
}

pub fn people(call: &ActiveCallDto) -> Vec<(&str, &str)> {
    call.people
        .iter()
        .map(|person| (person.user_id.as_str(), person.state.as_str()))
        .collect()
}

pub fn notice_kind(call: &ActiveCallDto) -> Option<&str> {
    call.notice.as_ref().map(|notice| notice.kind.as_str())
}

pub fn chosen(options: &[DeviceOptionDto]) -> Option<&str> {
    options
        .iter()
        .find(|option| option.chosen)
        .and_then(|option| option.key.as_deref())
}

pub fn option<'a>(options: &'a [DeviceOptionDto], key: &str) -> Option<&'a DeviceOptionDto> {
    options
        .iter()
        .find(|option| option.key.as_deref() == Some(key))
}

pub fn tile_says(app: &App, label: &str, description: &str) -> Outcome {
    app.until_inspected(
        &format!("the tile {label:?} saying {description:?}"),
        |app| {
            let said = app.labelled(label)?.iter().any(|element| {
                element.is(TILE)
                    && element.shown()
                    && element.description.as_deref() == Some(description)
            });
            Ok(said.then_some(()))
        },
    )
}

pub fn composer_hidden(app: &App) -> Outcome {
    app.until_inspected("the composer hidden", |app| {
        let hidden = app.elements(COMPOSER)?.iter().all(|field| !field.shown());
        Ok(hidden.then_some(()))
    })
}
