use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tokio::sync::mpsc;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_INVITES";
const SHAPING: &str = "demo mode: shaping invites";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes invites: when they arrive or go, and how accepting and declining answer",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "accepting and declining wait ~1.5s, so the sheet's busy buttons are reachable",
            note: "",
        },
        Flag {
            value: "accept-fails",
            effect: "every accept fails, so the inline error and the toast are reachable",
            note: "the toast shows when the sheet was closed before the answer",
        },
        Flag {
            value: "decline-fails",
            effect: "every decline fails",
            note: "",
        },
        Flag {
            value: "no-echo",
            effect: "an accepted room never lists, so the sheet stays on Joining until closed",
            note: "",
        },
        Flag {
            value: "late",
            effect: "Leo's chat invite arrives ~3s after sync starts, lighting the DMs and All tiles live",
            note: "the stock fixture's !invite-leo:demo.local",
        },
        Flag {
            value: "held",
            effect: "Leo's chat invite is held back until the probe's invite_arrived sends it",
            note: "the stock fixture's !invite-leo:demo.local",
        },
        Flag {
            value: "revoked",
            effect: "the Climbing Crew invite is withdrawn ~4s after sync starts, closing its open sheet",
            note: "the stock fixture's !invite-climbing:demo.local",
        },
    ],
    notes: &[
        "an answer reaches the room list ~0.8s after it returns, as a real sync echo does",
        "Async Rust is a child of the Rust space, so the Rust tile lights too",
        "the probe's invite_withdrawn withdraws any invite at once, with or without a value",
    ],
};
pub const LATE_INVITE: &str = "!invite-leo:demo.local";
pub const LATE_ARRIVAL: Duration = Duration::from_secs(3);
pub const REVOKED_INVITE: &str = "!invite-climbing:demo.local";
pub const REVOKED_AFTER: Duration = Duration::from_secs(4);
const SLOW_DELAY: Duration = Duration::from_millis(1500);

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub is_slow: bool,
    pub accept_fails: bool,
    pub decline_fails: bool,
    pub echo_lost: bool,
    pub arrives_late: bool,
    pub arrives_on_cue: bool,
    pub gets_revoked: bool,
}

#[derive(Debug)]
pub enum Cue {
    Arrival(String),
    Withdrawal(String),
}

static CUES: Mutex<Option<mpsc::UnboundedSender<Cue>>> = Mutex::new(None);

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "accept-fails" => scenario.accept_fails = true,
        "decline-fails" => scenario.decline_fails = true,
        "no-echo" => scenario.echo_lost = true,
        "late" => scenario.arrives_late = true,
        "held" => scenario.arrives_on_cue = true,
        "revoked" => scenario.gets_revoked = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

pub fn follow_cues() -> mpsc::UnboundedReceiver<Cue> {
    let (cues_tx, cues_rx) = mpsc::unbounded_channel();
    if let Ok(mut follower) = CUES.lock() {
        *follower = Some(cues_tx);
    }
    cues_rx
}

pub fn cue(given: Cue) -> bool {
    let follower = CUES.lock().ok().and_then(|follower| follower.clone());
    follower.is_some_and(|cues_tx| cues_tx.send(given).is_ok())
}
