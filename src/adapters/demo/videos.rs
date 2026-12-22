use std::sync::OnceLock;
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_VIDEO";
const SHAPING: &str = "demo mode: shaping video downloads";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes what the viewer's video downloads bring",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "each video download waits ~3s, so the viewer can be closed or stepped on mid-download",
            note: "",
        },
        Flag {
            value: "unreadable",
            effect: "the file a video download brings is no video, so the viewer says why it cannot play",
            note: "",
        },
    ],
    notes: &["a video's loading state is only reachable with `slow`"],
};
const DOWNLOAD_DELAY: Duration = Duration::from_secs(3);

#[derive(Default, Clone)]
pub struct Scenario {
    pub download_is_slow: bool,
    pub file_is_no_video: bool,
}

pub fn scenario() -> &'static Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.download_is_slow = true,
        "unreadable" => scenario.file_is_no_video = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn fetch_video(event_id: &str) {
    tracing::info!(event_id, "demo: the viewer fetches a video");
    if scenario().download_is_slow {
        sleep(DOWNLOAD_DELAY).await;
    }
}
