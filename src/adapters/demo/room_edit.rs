use std::sync::OnceLock;
use std::time::Duration;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use super::room_banners;
use crate::adapters::markdown::topic_content;
use crate::domain::message::RichText;
use crate::domain::room_edit::{EditPowers, RoomSetting};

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

pub fn powers() -> EditPowers {
    let scenario = scenario();
    EditPowers::of(|setting| match setting {
        _ if scenario.no_permission => false,
        RoomSetting::Topic => true,
        _ if scenario.only_topic => false,
        RoomSetting::Name | RoomSetting::Avatar => true,
        RoomSetting::Banner => room_banners::may_change_banner(),
    })
}

pub fn may_edit() -> bool {
    powers().any()
}

pub fn shown_topic(topic: &str) -> Option<RichText> {
    if topic.is_empty() {
        return None;
    }
    let content = topic_content(topic);
    let html = content.topic_block.text.find_html().map(str::to_owned);
    Some(RichText::with_html(content.topic, html))
}
