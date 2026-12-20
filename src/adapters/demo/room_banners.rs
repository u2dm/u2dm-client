use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_ROOM_BANNERS";
const SHAPING: &str = "demo mode: shaping the room banners";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the banners (MSC4221) on top of the room info sheet: when they are known and when their pictures arrive",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "a room's banner is known ~1.5s after its sheet opens, and its picture arrives ~1.5s after that",
            note: "the placeholder band is only reachable with `slow`",
        },
        Flag {
            value: "fetch-fails",
            effect: "no banner picture ever downloads, so a room with a banner shows none",
            note: "",
        },
    ],
    notes: &[
        "the fixture's `banner` on a room or space names an asset, banner-<name>.png",
        "a picture downloaded once is shown at once when the sheet opens again",
    ],
};
const SLOW_DELAY: Duration = Duration::from_millis(1500);

#[derive(Default, Clone, Copy)]
pub struct Scenario {
    pub is_slow: bool,
    pub fetch_fails: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "fetch-fails" => scenario.fetch_fails = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

static FETCHED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub fn was_fetched(mxc: &str) -> bool {
    FETCHED.lock().is_ok_and(|fetched| fetched.contains(mxc))
}

pub fn remember_fetched(mxc: &str) {
    if let Ok(mut fetched) = FETCHED.lock() {
        fetched.insert(mxc.to_owned());
    }
}
