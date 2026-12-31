use u2dm_probe::timeline::ViewerDump;
use u2dm_probe::view::timeline::ViewerDto;

use crate::app::App;
use crate::failure::{Failure, Outcome};
use crate::lookup::plain;
use crate::zoom::Area;

pub const VIEW_AVATAR: &str = "View avatar";
pub const VIEW_BANNER: &str = "View banner";
const FOCUS_RING: &str = "FocusRing";
const ANNOUNCER: &str = "Announcer";
const RING_OUTSET: f64 = 4.0;
const RING_INSET: f64 = 2.0;

pub fn viewer_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&ViewerDump) -> bool,
) -> Result<ViewerDump, Failure> {
    app.until_timeline(what, |timeline| {
        holds(&timeline.viewer).then(|| timeline.viewer.clone())
    })
}

pub fn views_picture(app: &App, kind: &str, name: &str) -> Result<ViewerDump, Failure> {
    viewer_where(
        app,
        &format!("the {kind} of {name} shown whole"),
        |viewer| {
            viewer.visible
                && viewer.kind == kind
                && plain(&viewer.title) == name
                && viewer.shows == "picture"
        },
    )
}

pub fn viewed(app: &App) -> Result<ViewerDto, Failure> {
    app.view()?
        .viewer
        .ok_or_else(|| Failure::new("the viewer is closed"))
}

pub fn closed(app: &App) -> Outcome {
    viewer_where(app, "the viewer closed", |viewer| !viewer.visible).map(drop)
}

pub fn past_the_opening_double_click(app: &App) -> Outcome {
    app.until_inspected("the viewer open longer than a double click", |app| {
        Ok((!app.viewer_opening()?).then_some(()))
    })
}

pub fn announced(app: &App, words: &str) -> Outcome {
    app.until_inspected(&format!("the app saying {words:?}"), |app| {
        let said = app.elements(ANNOUNCER)?.iter().any(|announcer| {
            announcer
                .label
                .as_deref()
                .is_some_and(|label| plain(label.trim()) == words)
        });
        Ok(said.then_some(()))
    })
}

pub fn ringed(app: &App, label: &str) -> Outcome {
    app.until_inspected(&format!("the focus ring on {label:?}"), |app| {
        let rings = app.elements(FOCUS_RING)?;
        let on_it = app
            .labelled(label)?
            .iter()
            .filter(|element| element.shown())
            .any(|element| {
                let around = Area::of(element).grown(RING_OUTSET);
                let within = Area::of(element).grown(-RING_INSET);
                rings.iter().any(|ring| {
                    let area = Area::of(ring);
                    ring.shown()
                        && (ring.covers(element) || area.near(&around) || area.near(&within))
                })
            });
        Ok(on_it.then_some(()))
    })
}
