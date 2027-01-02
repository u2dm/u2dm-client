use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;

const ENV_VAR: &str = "U2DM_DEMO_UPGRADES";
const SHAPING: &str = "demo mode: shaping joins across room upgrades";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes upgrading a room, the invites that follow, and joins across room upgrades",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "each join and each upgrade waits ~1.5s, so the banner and the creation row show Joining and the page Upgrading",
            note: "",
        },
        Flag {
            value: "join-fails",
            effect: "every join fails with its toast",
            note: "",
        },
        Flag {
            value: "no-echo",
            effect: "a joined room never lists: its link stays on Joining until another room opens, and an upgrade stays on Upgrading",
            note: "",
        },
        Flag {
            value: "answer-late",
            effect: "the answer to an upgrade comes ~2s after the room list shows the new room, as from a homeserver",
            note: "",
        },
        Flag {
            value: "version-unknown",
            effect: "the homeserver's default room version cannot be read, so no upgrade is offered",
            note: "",
        },
        Flag {
            value: "upgrade-fails",
            effect: "upgrading a room fails",
            note: "",
        },
        Flag {
            value: "upgrade-refused",
            effect: "the homeserver does not let you upgrade a room",
            note: "",
        },
        Flag {
            value: "spaces-fail",
            effect: "the new room is not added to any space, so a toast says so",
            note: "",
        },
        Flag {
            value: "invites-slow",
            effect: "each invite to an upgraded room waits ~1.5s",
            note: "",
        },
        Flag {
            value: "invites-limited",
            effect: "the homeserver makes the third invite wait 1s and the sixth 12s",
            note: "",
        },
        Flag {
            value: "invites-blocked",
            effect: "every fourth member does not accept the first invite, and accepts the next",
            note: "",
        },
    ],
    notes: &[
        "Retro Gaming (!retro:demo.local) was upgraded to an unjoined room: its banner joins it",
        "Frontend Guild continues the unjoined !frontend-old:demo.local: its creation row joins it",
        "a join and an upgrade reach the room list ~0.8s after they return, as a real sync echo does",
        "the homeserver's default room version is 12, and a room of the demo is version 11 unless its access in data.json says otherwise",
        "U2DM_DEMO_ROOM_INFO=roster-fails keeps the members from loading the first time, so the room is not upgraded",
    ],
};
const SLOW_DELAY: Duration = Duration::from_millis(1500);
const LATE_ANSWER: Duration = Duration::from_secs(3);
const INVITE_DELAY: Duration = Duration::from_millis(40);
const LIMITS: [(u64, Duration); 2] = [(3, Duration::from_secs(1)), (6, Duration::from_secs(12))];
const BLOCKING_MEMBER: usize = 4;

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub is_slow: bool,
    pub join_fails: bool,
    pub echo_lost: bool,
    pub answers_late: bool,
    pub version_is_unknown: bool,
    pub upgrade_fails: bool,
    pub upgrade_is_refused: bool,
    pub spaces_fail: bool,
    pub invites_are_slow: bool,
    pub invites_are_limited: bool,
    pub invites_are_blocked: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "join-fails" => scenario.join_fails = true,
        "no-echo" => scenario.echo_lost = true,
        "answer-late" => scenario.answers_late = true,
        "version-unknown" => scenario.version_is_unknown = true,
        "upgrade-fails" => scenario.upgrade_fails = true,
        "upgrade-refused" => scenario.upgrade_is_refused = true,
        "spaces-fail" => scenario.spaces_fail = true,
        "invites-slow" => scenario.invites_are_slow = true,
        "invites-limited" => scenario.invites_are_limited = true,
        "invites-blocked" => scenario.invites_are_blocked = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

pub async fn pause_before_the_answer() {
    if scenario().answers_late {
        sleep(LATE_ANSWER).await;
    }
}

pub async fn pause_invite() {
    sleep(if scenario().invites_are_slow {
        SLOW_DELAY
    } else {
        INVITE_DELAY
    })
    .await;
}

pub fn limit_on_this_invite() -> Option<Duration> {
    static INVITES: AtomicU64 = AtomicU64::new(0);
    if !scenario().invites_are_limited {
        return None;
    }
    let invite = INVITES.fetch_add(1, Ordering::Relaxed) + 1;
    LIMITS
        .into_iter()
        .find(|(limited, _)| *limited == invite)
        .map(|(_, wait)| wait)
}

static ASKED: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);

pub fn blocks_this_invite(user_id: &str) -> bool {
    if !scenario().invites_are_blocked {
        return false;
    }
    let Ok(mut asked) = ASKED.lock() else {
        return false;
    };
    let place = asked.len() + 1;
    asked.insert(user_id.to_owned(), place).is_none() && place.is_multiple_of(BLOCKING_MEMBER)
}
