use std::sync::OnceLock;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::dto::rich_text;
use super::{data, media};
use crate::adapters::profile_fallback;
use crate::domain::member_name::MemberName;
use crate::domain::message::{MessageBody, SendState, TimelineMessage};
use crate::domain::message_profile::{MessageProfile, ProfileAvatar};

const ENV_VAR: &str = "U2DM_DEMO_PROFILES";
const SHAPING: &str = "demo mode: appending messages with per-message profiles";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "appends messages that carry per-message profiles (MSC4144) to the open room",
    combinable: true,
    flags: &[
        Flag {
            value: "bridge",
            effect: "a bridge bot speaking as Mira (a separate avatar, two messages in a run), \
                     as Sarah Chen (a member's name, a cleared avatar shown as initials), as \
                     Tomás (an emote, the bot's avatar) and with only an avatar of its own; \
                     every body but the last carries the plain fallback, the first three the \
                     HTML one too",
            note: "",
        },
        Flag {
            value: "own",
            effect: "two of your messages sent as Night shift from another client, then one as \
                     yourself",
            note: "",
        },
        Flag {
            value: "all",
            effect: "bridge and own",
            note: "",
        },
    ],
    notes: &[],
};

const BRIDGE_USER: &str = "@discord:demo.local";
const BRIDGE_NAME: &str = "Discord Bridge";
const BRIDGE_AVATAR: &str = "mxc://demo.local/discord-bridge";
const AVATAR_ASSETS: &[(&str, &str)] = &[
    (BRIDGE_AVATAR, "room-devops.png"),
    ("mxc://demo.local/profile-mira", "room-cat-tax.png"),
    ("mxc://demo.local/profile-bridge", "space-hiking-club.png"),
];

struct Said {
    profile: Persona,
    body: Spoken,
}

#[derive(Clone, Copy)]
struct Persona {
    id: &'static str,
    name: Option<&'static str>,
    avatar: Option<&'static str>,
    fallback: bool,
}

#[derive(Clone, Copy)]
enum Spoken {
    Text(&'static str, Option<&'static str>),
    Emote(&'static str),
}

const MIRA: Persona = Persona {
    id: "260917004821",
    name: Some("Mira"),
    avatar: Some("mxc://demo.local/profile-mira"),
    fallback: true,
};
const SARAH: Persona = Persona {
    id: "260917004822",
    name: Some("Sarah Chen"),
    avatar: Some(""),
    fallback: true,
};
const TOMAS: Persona = Persona {
    id: "260917004823",
    name: Some("Tomás"),
    avatar: None,
    fallback: true,
};
const BOT_AVATAR: Persona = Persona {
    id: "relay",
    name: None,
    avatar: Some("mxc://demo.local/profile-bridge"),
    fallback: false,
};
const NIGHT_SHIFT: Persona = Persona {
    id: "night-shift",
    name: Some("Night shift"),
    avatar: Some(""),
    fallback: true,
};

const BRIDGED: &[Said] = &[
    Said {
        profile: MIRA,
        body: Spoken::Text(
            "Mira: Anyone tried the new release yet?",
            Some("<strong>Mira: </strong>Anyone tried the <b>new release</b> yet?"),
        ),
    },
    Said {
        profile: MIRA,
        body: Spoken::Text(
            "Mira: It fixed the crash I had on startup",
            Some("<p><strong>Mira: </strong>It fixed the crash I had on startup</p>"),
        ),
    },
    Said {
        profile: SARAH,
        body: Spoken::Text(
            "Sarah Chen: Same here, it works on my machine",
            Some("<strong>Sarah Chen: </strong>Same here, it works on my machine"),
        ),
    },
    Said {
        profile: TOMAS,
        body: Spoken::Emote("Tomás: waves from the other side of the bridge"),
    },
    Said {
        profile: MIRA,
        body: Spoken::Text("Mira: Back to work, then", None),
    },
    Said {
        profile: BOT_AVATAR,
        body: Spoken::Text("Bridge restarted, 3 channels linked", None),
    },
];

const OWN: &[&str] = &[
    "Night shift: Back online, picking up the queue",
    "Night shift: Two tickets left from yesterday",
];
const OWN_PLAIN: &str = "Handing over to the day team";

#[derive(Default, Clone, Copy)]
pub struct Scenario {
    pub bridge: bool,
    pub own: bool,
}

impl Scenario {
    fn any(self) -> bool {
        self.bridge || self.own
    }
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "bridge" => scenario.bridge = true,
        "own" => scenario.own = true,
        "all" => {
            scenario.bridge = true;
            scenario.own = true;
        }
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub fn avatar_asset(mxc: &str) -> Option<&'static str> {
    AVATAR_ASSETS
        .iter()
        .find(|(known, _)| *known == mxc)
        .map(|(_, asset)| *asset)
}

pub fn apply_scenario(messages: &mut Vec<TimelineMessage>) {
    let scenario = scenario();
    if !scenario.any() {
        return;
    }
    let Some(template) = messages.iter().rev().find(|m| !m.is_own).cloned() else {
        return;
    };
    if scenario.bridge {
        for (index, said) in BRIDGED.iter().enumerate() {
            let message = appended(&template, &format!("bridge-{index}"), Some(said));
            messages.push(TimelineMessage {
                sender: BRIDGE_USER.to_owned(),
                sender_name: MemberName::Unique(BRIDGE_NAME.to_owned()),
                sender_avatar_url: Some(BRIDGE_AVATAR.to_owned()),
                sender_pronouns: Vec::new(),
                ..message
            });
        }
    }
    if scenario.own {
        for (index, body) in OWN.iter().enumerate() {
            let said = Said {
                profile: NIGHT_SHIFT,
                body: Spoken::Text(body, None),
            };
            messages.push(yours(appended(
                &template,
                &format!("own-{index}"),
                Some(&said),
            )));
        }
        let plain = TimelineMessage {
            body: Spoken::Text(OWN_PLAIN, None).body(),
            ..appended(&template, "own-plain", None)
        };
        messages.push(yours(plain));
    }
}

fn yours(message: TimelineMessage) -> TimelineMessage {
    TimelineMessage {
        sender: data::own_user().to_owned(),
        sender_name: data::own_sender_name(),
        sender_avatar_url: Some(data::own_user().to_owned()),
        sender_pronouns: Vec::new(),
        is_own: true,
        editable: true,
        ..message
    }
}

impl Persona {
    fn profile(self) -> MessageProfile {
        MessageProfile {
            id: self.id.to_owned(),
            name: self.name.map(str::to_owned),
            avatar: match self.avatar {
                None => ProfileAvatar::Member,
                Some("") => ProfileAvatar::Cleared,
                Some(mxc) => ProfileAvatar::Plain(mxc.to_owned()),
            },
            fallback: self.fallback,
        }
    }
}

impl Spoken {
    fn body(self) -> MessageBody {
        match self {
            Self::Text(plain, html) => MessageBody::Text(rich_text(plain, html)),
            Self::Emote(plain) => MessageBody::Emote(rich_text(plain, None)),
        }
    }
}

fn appended(template: &TimelineMessage, suffix: &str, said: Option<&Said>) -> TimelineMessage {
    let id = format!("demo-profiles-{suffix}");
    let profile = said.map(|said| said.profile.profile());
    let body = match (
        said,
        profile.as_ref().and_then(MessageProfile::fallback_name),
    ) {
        (Some(said), Some(name)) => profile_fallback::without_fallback(said.body.body(), name),
        (Some(said), None) => said.body.body(),
        (None, _) => template.body.clone(),
    };
    TimelineMessage {
        unique_id: id.clone(),
        event_id: Some(id),
        local_id: None,
        profile,
        body_emoji: media::emoji_states(&body),
        body,
        mentions_room: false,
        reply: None,
        edited: false,
        editable: false,
        is_first_unread: false,
        send_state: SendState::default(),
        reactions: Vec::new(),
        ..template.clone()
    }
}
