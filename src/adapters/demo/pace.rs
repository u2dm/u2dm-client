use std::env;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::time::{self, Instant};

use super::catalog::{Flag, Scenarios};

const ENV_VAR: &str = "U2DM_DEMO_PACE";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "scales the demo's scripted delays",
    combinable: false,
    flags: &[Flag {
        value: "<factor>",
        effect: "multiplies every scripted delay (slow answers, late arrivals, rings, expiries, the story of a call) by this factor, for example 0.25",
        note: "a number above 0 and at most 1; anything else keeps the delays",
    }],
    notes: &[
        "painted video frames, level samples and every timer of the app itself keep real time",
    ],
};

static FACTOR: OnceLock<f64> = OnceLock::new();

pub fn lag(scripted: Duration) -> Duration {
    scripted.mul_f64(factor())
}

pub async fn sleep(scripted: Duration) {
    time::sleep(lag(scripted)).await;
}

pub async fn sleep_until(start: Instant, scripted: Duration) {
    time::sleep_until(start + lag(scripted)).await;
}

fn factor() -> f64 {
    *FACTOR.get_or_init(read_factor)
}

fn read_factor() -> f64 {
    let Ok(raw) = env::var(ENV_VAR) else {
        return 1.0;
    };
    match raw.trim().parse::<f64>() {
        Ok(factor) if factor > 0.0 && factor <= 1.0 => {
            tracing::info!(factor, "demo mode: scripted delays run at this pace");
            factor
        }
        _ => {
            tracing::warn!(
                raw,
                "demo mode: {ENV_VAR} is not a number above 0 and at most 1, so scripted delays keep their length"
            );
            1.0
        }
    }
}
