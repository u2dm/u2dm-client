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
    summary: "shapes the banners (MSC4427) on top of the user info sheet: when their pictures arrive, whether you start with one, and how choosing or removing yours ends",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "a person's banner picture arrives ~1.5s after the banner is known; choosing or removing yours waits ~1.5s before it is sent",
            note: "the placeholder band is only reachable with `slow`",
        },
        Flag {
            value: "fetch-fails",
            effect: "no profile banner picture ever downloads, so a person with a banner shows none",
            note: "",
        },
        Flag {
            value: "own",
            effect: "you start with a banner, so your sheet offers Edit banner",
            note: "",
        },
        Flag {
            value: "change-fails",
            effect: "choosing your banner fails after the file is picked",
            note: "",
        },
        Flag {
            value: "remove-fails",
            effect: "removing your banner fails",
            note: "",
        },
        Flag {
            value: "no-permission",
            effect: "the homeserver does not let you change your banner, so your sheet offers neither Add a banner... nor Edit banner",
            note: "",
        },
    ],
    notes: &[
        "the fixture's `profile_banners` maps a person to an asset, profile-banner-<name>.png: Nina and Vera have one, and so do you with `own`",
        "a banner is known once the sheet has read the person's profile; U2DM_DEMO_USER_INFO=slow delays that read ~1.5s",
        "a person whose profile was read once shows their banner at once when their sheet opens again",
        "a picture downloaded once is shown at once when the sheet opens again",
        "Add a banner... and Choose banner... pick through U2DM_DEMO_ATTACHMENTS=pick=<path>; with too-large the homeserver refuses the file",
        "a banner you choose or remove shows at once when your sheet opens again",
    ],
};
const SLOW_DELAY: Duration = Duration::from_millis(1500);

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub is_slow: bool,
    pub fetch_fails: bool,
    pub starts_with_own: bool,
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
        "own" => scenario.starts_with_own = true,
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

pub fn may_change_own_banner() -> bool {
    !scenario().no_permission
}

#[derive(Clone, Default)]
enum Yours {
    #[default]
    AsStarted,
    Written(Option<Banner>),
}

static READ: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
static YOURS: LazyLock<Mutex<Yours>> = LazyLock::new(Mutex::default);

fn banner_of(user_id: &str) -> Option<Banner> {
    if user_id != data::own_user() {
        return data::profile_banner(user_id);
    }
    let yours = YOURS.lock().map(|yours| yours.clone()).unwrap_or_default();
    match yours {
        Yours::Written(written) => written,
        Yours::AsStarted => scenario()
            .starts_with_own
            .then(|| data::profile_banner(user_id))
            .flatten(),
    }
}

pub fn read(user_id: &str) -> Option<Banner> {
    if let Ok(mut read) = READ.lock() {
        read.insert(user_id.to_owned());
    }
    banner_of(user_id)
}

pub fn seen(user_id: &str) -> ProfileBanner {
    if READ.lock().is_ok_and(|read| read.contains(user_id)) {
        ProfileBanner::Known(banner_of(user_id))
    } else {
        ProfileBanner::Unknown
    }
}

pub fn write_own(banner: Option<Banner>) {
    if let Ok(mut yours) = YOURS.lock() {
        *yours = Yours::Written(banner);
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
