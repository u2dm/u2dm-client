use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use tokio::sync::watch;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use super::revisions::Revisions;
use super::{data, room_info};
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind, put_in_order};
use crate::domain::room::RoomId;
use crate::domain::user_info::{RoomMembership, UserId};
use crate::util::unix_now_ms;

const ENV_VAR: &str = "U2DM_DEMO_OUTSIDERS";
const SHAPING: &str = "demo mode: shaping the join requests and the banned people";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the people outside a room or a space: who asks to join and who is banned",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "each list and each answer waits ~1.5s",
            note: "",
        },
        Flag {
            value: "crowd",
            effect: "40 more people ask to join music and Social, and 120 more are banned from cat tax",
            note: "",
        },
        Flag {
            value: "list-fails",
            effect: "the first list of banned people of each room fails, so Retry is reachable",
            note: "",
        },
        Flag {
            value: "accept-fails",
            effect: "accepting a request fails",
            note: "",
        },
        Flag {
            value: "accept-blocked",
            effect: "the person whose request you accept blocks invites",
            note: "",
        },
        Flag {
            value: "decline-fails",
            effect: "declining a request fails",
            note: "",
        },
        Flag {
            value: "unban-fails",
            effect: "unbanning someone from the list fails",
            note: "the profile's own is U2DM_DEMO_USER_INFO=unban-fails",
        },
        Flag {
            value: "no-echo",
            effect: "an answer is accepted but the person stays listed, so their row stays busy",
            note: "",
        },
    ],
    notes: &[
        "a person leaves their list ~0.6s after the answer",
        "the probe's person_asks and person_withdraws change who asks while you watch",
    ],
};

const SLOW_DELAY: Duration = Duration::from_millis(1500);
const CROWD_ASKING: u64 = 40;
const CROWD_BANNED: u64 = 120;
const CROWD_STEP_MS: u64 = 60_000;
const CROWD_BANNED_BEFORE: u64 = 365 * 24 * 60;

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    is_slow: bool,
    crowd: bool,
    list_fails_once: bool,
    accept_fails: bool,
    accept_blocked: bool,
    decline_fails: bool,
    unban_fails: bool,
    pub echo_lost: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "crowd" => scenario.crowd = true,
        "list-fails" => scenario.list_fails_once = true,
        "accept-fails" => scenario.accept_fails = true,
        "accept-blocked" => scenario.accept_blocked = true,
        "decline-fails" => scenario.decline_fails = true,
        "unban-fails" => scenario.unban_fails = true,
        "no-echo" => scenario.echo_lost = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

pub fn answer(decision: Decision) -> InviteResult {
    let scenario = scenario();
    match decision {
        Decision::Accept if scenario.accept_blocked => Err(InviteFailure::Blocked),
        Decision::Accept if scenario.accept_fails => Err(InviteFailure::Failed),
        Decision::Decline if scenario.decline_fails => Err(InviteFailure::Failed),
        Decision::Unban if scenario.unban_fails => Err(InviteFailure::Failed),
        Decision::Accept | Decision::Decline | Decision::Unban => Ok(()),
    }
}

#[derive(Debug)]
pub enum Cue {
    Asks {
        room_id: RoomId,
        user_id: UserId,
        reason: Option<String>,
    },
    Withdraws {
        room_id: RoomId,
        user_id: UserId,
    },
}

type Lists = HashMap<(RoomId, OutsiderKind), Vec<Outsider>>;

static LISTS: LazyLock<Mutex<Lists>> = LazyLock::new(Mutex::default);
static REVISIONS: LazyLock<Revisions> = LazyLock::new(Revisions::default);
static FAILED_LISTS: LazyLock<Mutex<HashSet<RoomId>>> = LazyLock::new(Mutex::default);

pub fn subscribe() -> watch::Receiver<u64> {
    REVISIONS.subscribe()
}

pub fn listing_fails_now(room_id: &RoomId, kind: OutsiderKind) -> bool {
    scenario().list_fails_once
        && kind == OutsiderKind::Banned
        && FAILED_LISTS
            .lock()
            .is_ok_and(|mut failed| failed.insert(room_id.clone()))
}

fn at_first(room_id: &RoomId, kind: OutsiderKind) -> Vec<Outsider> {
    let mut listed = data::outsiders_at_first(room_id, kind);
    if scenario().crowd && !listed.is_empty() {
        let (size, verb) = match kind {
            OutsiderKind::Asking => (CROWD_ASKING, "ask"),
            OutsiderKind::Banned => (CROWD_BANNED, "ban"),
        };
        let now = unix_now_ms();
        let moderator = listed.first().map(|person| person.by.clone());
        listed.extend((1..=size).map(|n| {
            let user_id = data::visitor(n);
            let since_ms = match kind {
                OutsiderKind::Asking => now.saturating_sub((size - n) * CROWD_STEP_MS),
                OutsiderKind::Banned => {
                    now.saturating_sub((CROWD_BANNED_BEFORE + n) * CROWD_STEP_MS)
                }
            };
            let by = moderator
                .clone()
                .filter(|_| kind == OutsiderKind::Banned)
                .unwrap_or_else(|| NamedUser::unnamed(&user_id));
            outsider(&user_id, format!("demo-{verb}-{n}"), since_ms, by, None)
        }));
    }
    put_in_order(kind, &mut listed);
    listed
}

pub fn outsider(
    user_id: &str,
    event_id: String,
    since_ms: u64,
    by: NamedUser,
    reason: Option<String>,
) -> Outsider {
    Outsider {
        user_id: UserId::new(user_id),
        name: MemberName::new(data::person_name(user_id).as_deref(), false),
        avatar_mxc: Some(room_info::member_avatar(user_id)),
        event_id,
        since_ms,
        by,
        reason,
    }
}

fn with_list<T>(
    room_id: &RoomId,
    kind: OutsiderKind,
    act: impl FnOnce(&mut Vec<Outsider>) -> T,
) -> Option<T> {
    let mut lists = LISTS.lock().ok()?;
    let list = lists
        .entry((room_id.clone(), kind))
        .or_insert_with(|| at_first(room_id, kind));
    Some(act(list))
}

pub fn listed(room_id: &RoomId, kind: OutsiderKind) -> Vec<Outsider> {
    with_list(room_id, kind, |list| list.clone()).unwrap_or_default()
}

pub fn membership(room_id: &RoomId, user_id: &str) -> Option<RoomMembership> {
    let lists = |kind| {
        with_list(room_id, kind, |list| {
            list.iter().any(|person| *person.user_id == *user_id)
        })
        .unwrap_or_default()
    };
    if lists(OutsiderKind::Asking) {
        Some(RoomMembership::Knocking)
    } else if lists(OutsiderKind::Banned) {
        Some(RoomMembership::Banned)
    } else {
        None
    }
}

pub fn strike_off(room_id: &RoomId, user_id: &str, kind: OutsiderKind) {
    with_list(room_id, kind, |list| {
        list.retain(|person| *person.user_id != *user_id);
    });
    REVISIONS.bump();
}

fn put_down(room_id: &RoomId, kind: OutsiderKind, person: Outsider) {
    with_list(room_id, kind, |list| {
        list.retain(|other| other.user_id != person.user_id);
        list.push(person);
        put_in_order(kind, list);
    });
    REVISIONS.bump();
}

pub fn ban(room_id: &RoomId, user_id: &str, reason: Option<String>) {
    let now = unix_now_ms();
    let by = NamedUser::unnamed(data::own_user());
    let person = outsider(user_id, format!("demo-ban-{now}"), now, by, reason);
    strike_off(room_id, user_id, OutsiderKind::Asking);
    put_down(room_id, OutsiderKind::Banned, person);
}

pub fn cue(given: Cue) {
    tracing::debug!(?given, "demo: who asks to join changes on cue");
    match given {
        Cue::Asks {
            room_id,
            user_id,
            reason,
        } => {
            let now = unix_now_ms();
            let by = NamedUser::unnamed(user_id.to_string());
            let person = outsider(&user_id, format!("demo-ask-{now}"), now, by, reason);
            put_down(&room_id, OutsiderKind::Asking, person);
        }
        Cue::Withdraws { room_id, user_id } => {
            strike_off(&room_id, &user_id, OutsiderKind::Asking);
        }
    }
}
