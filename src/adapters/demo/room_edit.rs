use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use super::room_banners;
use crate::adapters::markdown::topic_content;
use crate::domain::message::RichText;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{EditPowers, RoomSetting};
use crate::domain::room_info::ADMIN_LEVEL;
use crate::domain::room_roles::OWNERS_ONLY_LEVEL;

const ENV_VAR: &str = "U2DM_DEMO_ROOM_EDIT";
const SHAPING: &str = "demo mode: shaping the form that edits a room";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the form that edits a room or a space: what you may change, and how each change ends",
    combinable: true,
    flags: &[
        Flag {
            value: "slow",
            effect: "each change waits ~1.5s before it is sent",
            note: "the form stays on Saving long enough to see it, and to cancel it, only with `slow` or `no-echo`",
        },
        Flag {
            value: "no-echo",
            effect: "every change is accepted but never reaches the room, so the form stays on Saving",
            note: "",
        },
        Flag {
            value: "name-fails",
            effect: "changing the name fails",
            note: "",
        },
        Flag {
            value: "topic-fails",
            effect: "changing the topic fails",
            note: "",
        },
        Flag {
            value: "topic-too-long",
            effect: "the homeserver refuses the topic as too large",
            note: "",
        },
        Flag {
            value: "avatar-fails",
            effect: "choosing or removing the room's picture fails",
            note: "",
        },
        Flag {
            value: "access-fails",
            effect: "changing who can join fails",
            note: "",
        },
        Flag {
            value: "addresses-fail",
            effect: "the addresses on your homeserver fail to load the first time",
            note: "Retry loads them",
        },
        Flag {
            value: "addresses-late",
            effect: "the addresses on your homeserver arrive ~1.5s after they were read there",
            note: "a change made meanwhile is not among them, so they are asked for again",
        },
        Flag {
            value: "address-refused",
            effect: "the homeserver does not allow you to add an address",
            note: "",
        },
        Flag {
            value: "publish-fails",
            effect: "every change to the addresses the room publishes fails",
            note: "an address you add is created, and stays unpublished",
        },
        Flag {
            value: "removal-fails",
            effect: "deleting an address fails",
            note: "one the room published is no longer published, and stays",
        },
        Flag {
            value: "listing-refused",
            effect: "the homeserver does not allow listing the room in its directory",
            note: "",
        },
        Flag {
            value: "history-fails",
            effect: "changing who can read the message history fails",
            note: "",
        },
        Flag {
            value: "encryption-fails",
            effect: "turning on encryption fails",
            note: "",
        },
        Flag {
            value: "role-fails",
            effect: "changing someone's role fails",
            note: "",
        },
        Flag {
            value: "permission-fails",
            effect: "changing what each role may do fails",
            note: "",
        },
        Flag {
            value: "no-permission",
            effect: "no room or space lets you change anything, so neither room info nor the menu of a room or a space offers Edit",
            note: "",
        },
        Flag {
            value: "only-topic",
            effect: "every room and space lets you change its topic and nothing else",
            note: "",
        },
    ],
    notes: &[
        "a picture is picked through U2DM_DEMO_ATTACHMENTS=pick=<path>; with too-large the homeserver refuses the file on Save",
        "a banner is written and answered by U2DM_DEMO_ROOM_BANNERS",
        "a change reaches the room and the room list ~0.4s after it is sent, and the timeline gets no row for it",
        "a direct chat starts without a name or a picture of its own",
        "an address whose name a room of the demo has is taken",
        "a room's join rule, version and addresses come from its access in data.json; one without it needs an invite",
        "who can read the messages of a room and whether it is encrypted come from its history_visibility and encrypted in data.json",
        "everyone's role comes from the roles of a room or a space in data.json: you are an admin in cat tax and in the Social space, a moderator in music and an owner of Book Club, a version 12 room; the departed are not in the room",
        "the level a permission takes comes from the permissions of a room or a space in data.json, a number or the lowest and the highest of several, else the level a new room gives it",
    ],
};
const SLOW_DELAY: Duration = Duration::from_millis(1500);
pub const ECHO_LAG: Duration = Duration::from_millis(400);

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub is_slow: bool,
    pub echo_is_lost: bool,
    pub name_fails: bool,
    pub topic_fails: bool,
    pub topic_is_too_long: bool,
    pub avatar_fails: bool,
    pub access_fails: bool,
    pub first_load_fails: bool,
    pub addresses_are_late: bool,
    pub address_refused: bool,
    pub publish_fails: bool,
    pub removal_fails: bool,
    pub listing_refused: bool,
    pub history_fails: bool,
    pub encryption_fails: bool,
    pub role_fails: bool,
    pub permission_fails: bool,
    pub no_permission: bool,
    pub only_topic: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "slow" => scenario.is_slow = true,
        "no-echo" => scenario.echo_is_lost = true,
        "name-fails" => scenario.name_fails = true,
        "topic-fails" => scenario.topic_fails = true,
        "topic-too-long" => scenario.topic_is_too_long = true,
        "avatar-fails" => scenario.avatar_fails = true,
        "access-fails" => scenario.access_fails = true,
        "addresses-fail" => scenario.first_load_fails = true,
        "addresses-late" => scenario.addresses_are_late = true,
        "address-refused" => scenario.address_refused = true,
        "publish-fails" => scenario.publish_fails = true,
        "removal-fails" => scenario.removal_fails = true,
        "listing-refused" => scenario.listing_refused = true,
        "history-fails" => scenario.history_fails = true,
        "encryption-fails" => scenario.encryption_fails = true,
        "role-fails" => scenario.role_fails = true,
        "permission-fails" => scenario.permission_fails = true,
        "no-permission" => scenario.no_permission = true,
        "only-topic" => scenario.only_topic = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub async fn pause() {
    if scenario().is_slow {
        sleep(SLOW_DELAY).await;
    }
}

pub async fn pause_loading_addresses() {
    if scenario().is_slow || scenario().addresses_are_late {
        sleep(SLOW_DELAY).await;
    }
}

pub fn addresses_fail_to_load_now() -> bool {
    static FAILED: AtomicBool = AtomicBool::new(false);
    scenario().first_load_fails && !FAILED.swap(true, Ordering::Relaxed)
}

pub fn level_to_change_roles() -> i64 {
    let scenario = scenario();
    if scenario.no_permission || scenario.only_topic {
        OWNERS_ONLY_LEVEL
    } else {
        ADMIN_LEVEL
    }
}

pub fn powers(kind: RoomKind, may_change_roles: bool) -> EditPowers {
    let scenario = scenario();
    EditPowers::of(kind, |setting| match setting {
        _ if scenario.no_permission => false,
        RoomSetting::Topic => true,
        _ if scenario.only_topic => false,
        RoomSetting::Name
        | RoomSetting::Avatar
        | RoomSetting::Access
        | RoomSetting::Addresses
        | RoomSetting::History
        | RoomSetting::Encryption => true,
        RoomSetting::Banner => room_banners::may_change_banner(),
        RoomSetting::Roles => may_change_roles,
    })
}

pub fn may_edit(kind: RoomKind) -> bool {
    powers(kind, false).any()
}

pub fn shown_topic(topic: &str) -> Option<RichText> {
    if topic.is_empty() {
        return None;
    }
    let content = topic_content(topic);
    let html = content.topic_block.text.find_html().map(str::to_owned);
    Some(RichText::with_html(content.topic, html))
}
