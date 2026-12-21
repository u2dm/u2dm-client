use std::sync::OnceLock;
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_VIEWER";
const SHAPING: &str = "demo mode: shaping the media viewer";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes what the media viewer's downloads answer",
    combinable: true,
    flags: &[Flag {
        value: "slow",
        effect: "each full-size picture download waits ~3s, so the viewer shows the thumbnail first",
        note: "",
    }],
    notes: &["the viewer's loading state is only reachable with `slow`"],
};
const DOWNLOAD_DELAY: Duration = Duration::from_secs(3);

#[derive(Default, Clone)]
pub struct Scenario {
    pub download_is_slow: bool,
}

pub fn scenario() -> &'static Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.download_is_slow = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn fetch_picture(event_id: &str) {
    tracing::info!(event_id, "demo: the viewer fetches a picture");
    if scenario().download_is_slow {
        sleep(DOWNLOAD_DELAY).await;
    }
}
