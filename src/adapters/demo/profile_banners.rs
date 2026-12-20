use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::data;
use super::pace::sleep;
use crate::domain::banner::Banner;
use crate::domain::user_info::ProfileBanner;

const ENV_VAR: &str = "U2DM_DEMO_PROFILE_BANNERS";
const SHAPING: &str = "demo mode: shaping the profile banners";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the banners (MSC4427) on top of the user info sheet: when their pictures arrive",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "a person's banner picture arrives ~1.5s after the banner is known",
            note: "the placeholder band is only reachable with `slow`",
        },
        Flag {
            value: "fetch-fails",
            effect: "no profile banner picture ever downloads, so a person with a banner shows none",
            note: "",
        },
    ],
    notes: &[
        "the fixture's `profile_banners` maps a person to an asset, profile-banner-<name>.png: Nina and Vera have one",
        "a banner is known once the sheet has read the person's profile; U2DM_DEMO_USER_INFO=slow delays that read ~1.5s",
        "a person whose profile was read once shows their banner at once when their sheet opens again",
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

static READ: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub fn read(user_id: &str) -> Option<Banner> {
    if let Ok(mut read) = READ.lock() {
        read.insert(user_id.to_owned());
    }
    data::profile_banner(user_id)
}

pub fn seen(user_id: &str) -> ProfileBanner {
    if READ.lock().is_ok_and(|read| read.contains(user_id)) {
        ProfileBanner::Known(data::profile_banner(user_id))
    } else {
        ProfileBanner::Unknown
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
