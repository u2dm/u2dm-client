use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_trait::async_trait;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use crate::ports::background::{
    BackgroundGrant, BackgroundPort, BackgroundRefusal, BackgroundRule,
};

const ENV_VAR: &str = "U2DM_DEMO_BACKGROUND";
const SHAPING: &str = "demo mode: standing in for the desktop's Background portal";
const SLOW_ANSWER: Duration = Duration::from_millis(1500);

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "stands in for the desktop's Background portal: running without a window and starting at login",
    combinable: true,
    flags: &[
        Flag {
            value: "sandboxed",
            effect: "U2DM needs the desktop's permission, as in a Flatpak, and asks for it once as it starts",
            note: "unset, it runs like any program on the host, which needs none",
        },
        Flag {
            value: "denied",
            effect: "the desktop refuses: the Notifications page says so and closing the window quits",
            note: "only a sandboxed run asks, so combine it with sandboxed",
        },
        Flag {
            value: "unsupported",
            effect: "this system cannot run U2DM without a window: both switches are inert and closing quits",
            note: "what every build off Linux reports",
        },
        Flag {
            value: "starts-at-login",
            effect: "the desktop already starts U2DM at login, so the switch starts on",
            note: "",
        },
        Flag {
            value: "no-portal",
            effect: "no portal answers, so starting at login goes back to off and the page says why (a toast away from it)",
            note: "",
        },
        Flag {
            value: "not-installed",
            effect: "the portal does not know U2DM's desktop entry, so starting at login goes back to off and the page says why",
            note: "",
        },
        Flag {
            value: "start-fails",
            effect: "the portal fails, so a change to starting at login is taken back and the page says so",
            note: "",
        },
        Flag {
            value: "slow",
            effect: "the portal answers after 1.5 s",
            note: "",
        },
    ],
    notes: &[
        "closing the window keeps a demo running only while something can bring it back: the probe, or U2DM_DEMO_HANDOFF",
        "a demo run never reaches the real portal or an autostart file",
    ],
};

#[derive(Clone, Copy)]
struct Scenario {
    rule: BackgroundRule,
    refusal: Option<BackgroundRefusal>,
    starts_at_login: bool,
    is_slow: bool,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            rule: BackgroundRule::Free,
            refusal: None,
            starts_at_login: false,
            is_slow: false,
        }
    }
}

fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "sandboxed" => scenario.rule = BackgroundRule::NeedsPermission,
        "denied" => scenario.refusal = Some(BackgroundRefusal::Denied),
        "unsupported" => scenario.rule = BackgroundRule::Unsupported,
        "starts-at-login" => scenario.starts_at_login = true,
        "no-portal" => scenario.refusal = Some(BackgroundRefusal::NoPortal),
        "not-installed" => scenario.refusal = Some(BackgroundRefusal::NotInstalled),
        "start-fails" => scenario.refusal = Some(BackgroundRefusal::Failed),
        "slow" => scenario.is_slow = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub fn port() -> Arc<dyn BackgroundPort> {
    Arc::new(DemoBackground)
}

struct DemoBackground;

#[async_trait]
impl BackgroundPort for DemoBackground {
    fn rule(&self) -> BackgroundRule {
        scenario().rule
    }

    fn starts_at_login(&self) -> Option<bool> {
        scenario().starts_at_login.then_some(true)
    }

    async fn request(&self, start_at_login: bool) -> Result<BackgroundGrant, BackgroundRefusal> {
        let Scenario {
            refusal, is_slow, ..
        } = scenario();
        if is_slow {
            sleep(SLOW_ANSWER).await;
        }
        tracing::info!(
            start_at_login,
            ?refusal,
            "demo: the background portal answers"
        );
        refusal.map_or(
            Ok(BackgroundGrant {
                runs: true,
                starts_at_login: start_at_login,
            }),
            Err,
        )
    }
}
