use std::env;
use std::time::SystemTime;

use chrono::{Local, NaiveDateTime};

use super::catalog::{Flag, Scenarios};
use crate::util::set_clock;

const ENV_VAR: &str = "U2DM_DEMO_CLOCK";
const FORMAT: &str = "%Y-%m-%dT%H:%M";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "starts the app's clock at a chosen local date and time",
    combinable: false,
    flags: &[Flag {
        value: "<YYYY-MM-DDThh:mm>",
        effect: "the app starts at this date and time, for example 2026-12-19T12:00, and its clock runs on from there",
        note: "anything else keeps the computer's clock",
    }],
    notes: &["the log lines on standard output and the times of files on disk stay real"],
};

pub fn set_from_env() {
    let Ok(raw) = env::var(ENV_VAR) else {
        return;
    };
    let Some(start) = local_start(raw.trim()) else {
        tracing::warn!(
            raw,
            "demo mode: {ENV_VAR} is not a date and time like 2026-12-19T12:00, so the app keeps the computer's clock"
        );
        return;
    };
    tracing::info!(raw, "demo mode: the app's clock starts at this time");
    set_clock(start);
}

fn local_start(raw: &str) -> Option<SystemTime> {
    NaiveDateTime::parse_from_str(raw, FORMAT)
        .ok()?
        .and_local_timezone(Local)
        .earliest()
        .map(SystemTime::from)
}
