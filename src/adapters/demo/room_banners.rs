use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_ROOM_BANNERS";
const SHAPING: &str = "demo mode: shaping the room banners";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the banners (MSC4221) on top of the room info sheet: when they are known, when their pictures arrive, and how choosing or removing one ends",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "a room's banner is known ~1.5s after its sheet opens, and its picture arrives ~1.5s after that; choosing or removing one waits ~1.5s before it is sent",
            note: "the placeholder band is only reachable with `slow`",
        },
        Flag {
            value: "fetch-fails",
            effect: "no banner picture ever downloads, so a room with a banner shows none",
            note: "",
        },
        Flag {
            value: "change-fails",
            effect: "choosing a banner fails after the file is picked",
            note: "",
        },
        Flag {
            value: "remove-fails",
            effect: "removing a banner fails",
            note: "",
        },
        Flag {
            value: "no-permission",
            effect: "no room lets you change its banner, so the sheet offers neither Add a banner... nor Edit banner",
            note: "",
        },
    ],
    notes: &[
        "the fixture's `banner` on a room or space names an asset, banner-<name>.png",
        "a picture downloaded once is shown at once when the sheet opens again",
        "Add a banner... and Choose banner... pick through U2DM_DEMO_ATTACHMENTS=pick=<path>; with too-large the homeserver refuses the file",
        "a banner you choose or remove comes back ~0.4s after it is sent, and the timeline gets no row for it",
    ],
};
const SLOW_DELAY: Duration = Duration::from_millis(1500);
pub const ECHO_LAG: Duration = Duration::from_millis(400);
const UPLOAD_PREFIX: &str = "mxc://demo.local/banner-upload-";

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub is_slow: bool,
    pub fetch_fails: bool,
    pub change_fails: bool,
    pub remove_fails: bool,
    pub no_permission: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "fetch-fails" => scenario.fetch_fails = true,
        "change-fails" => scenario.change_fails = true,
        "remove-fails" => scenario.remove_fails = true,
        "no-permission" => scenario.no_permission = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

pub fn may_change_banner() -> bool {
    !scenario().no_permission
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

static UPLOADS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

pub fn uploaded(path: PathBuf) -> String {
    let Ok(mut uploads) = UPLOADS.lock() else {
        return format!("{UPLOAD_PREFIX}lost");
    };
    let mxc = format!("{UPLOAD_PREFIX}{}", uploads.len() + 1);
    uploads.insert(mxc.clone(), path);
    mxc
}

pub fn uploaded_banner(mxc: &str) -> Option<PathBuf> {
    UPLOADS.lock().ok()?.get(mxc).cloned()
}
