use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use crate::domain::media::{MediaFailure, MediaResult};

const ENV_VAR: &str = "U2DM_DEMO_VIEWER";
const SHAPING: &str = "demo mode: shaping the media viewer";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes what the media viewer's downloads and copies answer",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "each full-size picture download waits ~3s, so the viewer shows the thumbnail first",
            note: "",
        },
        Flag {
            value: "fetch-fails",
            effect: "no full-size picture ever downloads, a photo's, an avatar's or a banner's",
            note: "a failed avatar or banner is only reachable with `fetch-fails`; the fixture's own failing photos need no flag",
        },
        Flag {
            value: "first-copy-fails",
            effect: "the clipboard refuses the first image copied, so the first Copy image fails",
            note: "",
        },
    ],
    notes: &[
        "the viewer's loading state is only reachable with `slow`",
        "an avatar or a banner downloaded once is not downloaded again",
        "a copied image is decoded and logged with its size, and never reaches the real clipboard",
    ],
};
const DOWNLOAD_DELAY: Duration = Duration::from_secs(3);

#[derive(Default, Clone)]
pub struct Scenario {
    pub download_is_slow: bool,
    pub download_fails: bool,
    pub first_copy_fails: bool,
}

pub fn scenario() -> &'static Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.download_is_slow = true,
        "fetch-fails" => scenario.download_fails = true,
        "first-copy-fails" => scenario.first_copy_fails = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

async fn download() -> MediaResult<()> {
    if scenario().download_is_slow {
        sleep(DOWNLOAD_DELAY).await;
    }
    if scenario().download_fails {
        return Err(MediaFailure::Download);
    }
    Ok(())
}

pub async fn fetch_picture(event_id: &str) -> MediaResult<()> {
    tracing::info!(event_id, "demo: the viewer fetches a picture");
    download().await
}

pub fn refuses_copy() -> bool {
    static REFUSED: AtomicBool = AtomicBool::new(false);
    scenario().first_copy_fails && !REFUSED.swap(true, Ordering::Relaxed)
}

static FETCHED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub async fn fetch_mxc_picture(mxc: &str) -> MediaResult<()> {
    if FETCHED.lock().is_ok_and(|fetched| fetched.contains(mxc)) {
        return Ok(());
    }
    tracing::info!(mxc, "demo: the viewer fetches a picture");
    download().await?;
    if let Ok(mut fetched) = FETCHED.lock() {
        fetched.insert(mxc.to_owned());
    }
    Ok(())
}
