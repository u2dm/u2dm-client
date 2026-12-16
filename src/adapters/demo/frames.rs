use std::env;
use std::time::Duration;

use super::catalog::{Flag, Scenarios};
use crate::adapters::ui::SlintUiAdapter;

const ENV_VAR: &str = "U2DM_DEMO_FRAMES";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "paints each shown window on a timer, as a compositor would",
    combinable: false,
    flags: &[Flag {
        value: "<ms>",
        effect: "draws a frame of each shown window this often, so a headless run creates and drops `if` components, runs their init and lays out list rows as a window on screen does",
        note: "only with the probe on (U2DM_PROBE_PORT)",
    }],
    notes: &["without it a headless run draws only when the inspector takes a screenshot"],
};

pub fn paint_frames(ui: &SlintUiAdapter) {
    let Some(every_ms) = period_ms() else {
        return;
    };
    tracing::info!(every_ms, "demo mode: painting each shown window on a timer");
    ui.paint_every(Duration::from_millis(every_ms));
}

fn period_ms() -> Option<u64> {
    let raw = env::var(ENV_VAR).ok()?;
    match raw.trim().parse::<u64>() {
        Ok(every_ms) if every_ms > 0 => Some(every_ms),
        _ => {
            tracing::warn!(
                raw,
                "demo mode: {ENV_VAR} is not a number of milliseconds above 0, so no frames are painted"
            );
            None
        }
    }
}
