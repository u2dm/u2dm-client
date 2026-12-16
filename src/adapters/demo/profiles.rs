use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::json;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::dto::rich_text;
use super::{data, media};
use crate::adapters::profile_fallback;
use crate::domain::media::{AvatarImage, ContentKey};
use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::message::{MessageBody, SendState, TimelineMessage};
use crate::domain::message_profile::{MessageProfile, ProfileAvatar};
use crate::domain::profile_book::{
    DefaultProfile, ProfileBook, ProfileObject, SavedProfile, Trigger,
};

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
            value: "encrypted",
            effect: "the bridge bot speaking as Noor, whose encrypted avatar (avatar_file) shows, \
                     and as Pavel, whose encrypted avatar cannot be downloaded and shows \
                     initials",
            note: "",
        },
        Flag {
            value: "quotes",
            effect: "bridge, then a member's reply quoting Mira and your reply quoting the bridge's \
                     Sarah Chen, each quote named \"via Discord Bridge\"",
            note: "",
        },
        Flag {
            value: "own",
            effect: "two of your messages sent as Night shift from another client, then one as \
                     yourself",
            note: "",
        },
        Flag {
            value: "saved",
            effect: "saved profiles in the account (MSC4461): Night shift (initials, \"ns: \") and \
                     Day shift (an avatar, \"ds: \" and \" -day\"), none used by default; Rust \
                     Programming's own Release crew (initials, \"rc: \"); Design Team sending as \
                     Night shift by default; their writes echo after a moment",
            note: "",
        },
        Flag {
            value: "saved-fails",
            effect: "saved, and every save or removal of a profile fails",
            note: "",
        },
        Flag {
            value: "all",
            effect: "bridge, encrypted, quotes, own and saved",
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
    (DAY_SHIFT_AVATAR, "room-climbing-crew.png"),
];
const DAY_SHIFT_AVATAR: &str = "mxc://demo.local/profile-day-shift";
const ENCRYPTED_AVATAR_ASSETS: &[(&str, &str)] =
    &[("demo-encrypted-avatar-noor", "room-book-club.png")];

struct Said {
    profile: Persona,
    body: Spoken,
}

#[derive(Clone, Copy)]
struct Persona {
    id: &'static str,
    name: Option<&'static str>,
    avatar: Face,
    fallback: bool,
}

#[derive(Clone, Copy)]
enum Face {
    Member,
    Cleared,
    Mxc(&'static str),
    Encrypted(&'static str),
}

#[derive(Clone, Copy)]
enum Spoken {
    Text(&'static str, Option<&'static str>),
    Emote(&'static str),
}

const MIRA: Persona = Persona {
    id: "260917004821",
    name: Some("Mira"),
    avatar: Face::Mxc("mxc://demo.local/profile-mira"),
    fallback: true,
};
const SARAH: Persona = Persona {
    id: "260917004822",
    name: Some("Sarah Chen"),
    avatar: Face::Cleared,
    fallback: true,
};
const TOMAS: Persona = Persona {
    id: "260917004823",
    name: Some("Tomás"),
    avatar: Face::Member,
    fallback: true,
};
const BOT_AVATAR: Persona = Persona {
    id: "relay",
    name: None,
    avatar: Face::Mxc("mxc://demo.local/profile-bridge"),
    fallback: false,
};
const NOOR: Persona = Persona {
    id: "260917004824",
    name: Some("Noor"),
    avatar: Face::Encrypted("demo-encrypted-avatar-noor"),
    fallback: true,
};
const PAVEL: Persona = Persona {
    id: "260917004825",
    name: Some("Pavel"),
    avatar: Face::Encrypted("demo-encrypted-avatar-pavel-missing"),
    fallback: true,
};
const NIGHT_SHIFT: Persona = Persona {
    id: "night-shift",
    name: Some("Night shift"),
    avatar: Face::Cleared,
    fallback: true,
};
const DAY_SHIFT: Persona = Persona {
    id: "day-shift",
    name: Some("Day shift"),
    avatar: Face::Mxc(DAY_SHIFT_AVATAR),
    fallback: true,
};
const RELEASE_CREW: Persona = Persona {
    id: "release-crew",
    name: Some("Release crew"),
    avatar: Face::Cleared,
    fallback: true,
};
const ROOM_WITH_ITS_OWN_PROFILE: &str = "!rust:demo.local";
const ROOM_SENDING_AS_NIGHT_SHIFT: &str = "!design:demo.local";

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

const ENCRYPTED: &[Said] = &[
    Said {
        profile: NOOR,
        body: Spoken::Text("Noor: Pushed the fix for the login loop", None),
    },
    Said {
        profile: PAVEL,
        body: Spoken::Text("Pavel: Reviewing it now", None),
    },
];

struct Quoting {
    quoted: &'static str,
    reply: &'static str,
    yours: bool,
}

const QUOTING: &[Quoting] = &[
    Quoting {
        quoted: "bridge-0",
        reply: "Yes, it fixed the crash for me too",
        yours: false,
    },
    Quoting {
        quoted: "bridge-2",
        reply: "Glad it works for you",
        yours: true,
    },
];

const NOTIFIED: Spoken = Spoken::Text(
    "Mira: The release notes are up",
    Some("<strong data-mx-profile-fallback>Mira: </strong>The release notes are <em>up</em>"),
);

const OWN: &[&str] = &[
    "Night shift: Back online, picking up the queue",
    "Night shift: Two tickets left from yesterday",
];
const OWN_PLAIN: &str = "Handing over to the day team";

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub bridge: bool,
    pub encrypted: bool,
    pub quotes: bool,
    pub own: bool,
    pub saved: bool,
    pub saves_fail: bool,
}

impl Scenario {
    fn any(self) -> bool {
        self.bridge || self.encrypted || self.quotes || self.own
    }
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "bridge" => scenario.bridge = true,
        "encrypted" => scenario.encrypted = true,
        "quotes" => {
            scenario.bridge = true;
            scenario.quotes = true;
        }
        "own" => scenario.own = true,
        "saved" => scenario.saved = true,
        "saved-fails" => {
            scenario.saved = true;
            scenario.saves_fail = true;
        }
        "all" => {
            scenario.bridge = true;
            scenario.encrypted = true;
            scenario.quotes = true;
            scenario.own = true;
            scenario.saved = true;
        }
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub fn saved_book() -> ProfileBook {
    if !scenario().saved {
        return ProfileBook::default();
    }
    ProfileBook {
        default: DefaultProfile::Inherit,
        profiles: vec![
            saved(NIGHT_SHIFT, &[("ns: ", "")]),
            saved(DAY_SHIFT, &[("ds: ", ""), ("", " -day")]),
        ],
    }
}

pub fn room_books() -> HashMap<String, ProfileBook> {
    if !scenario().saved {
        return HashMap::new();
    }
    HashMap::from([
        (
            ROOM_WITH_ITS_OWN_PROFILE.to_owned(),
            ProfileBook {
                default: DefaultProfile::Inherit,
                profiles: vec![saved(RELEASE_CREW, &[("rc: ", "")])],
            },
        ),
        (
            ROOM_SENDING_AS_NIGHT_SHIFT.to_owned(),
            ProfileBook {
                default: DefaultProfile::Profile(NIGHT_SHIFT.id.to_owned()),
                profiles: Vec::new(),
            },
        ),
    ])
}

fn saved(persona: Persona, triggers: &[(&str, &str)]) -> SavedProfile {
    let MessageProfile {
        id, name, avatar, ..
    } = persona.profile();
    SavedProfile {
        outgoing: outgoing(&id, name.as_deref(), &avatar),
        id,
        name,
        avatar,
        triggers: triggers
            .iter()
            .filter_map(|(prefix, suffix)| Trigger::new(prefix, suffix, false))
            .collect(),
    }
}

fn outgoing(id: &str, name: Option<&str>, avatar: &ProfileAvatar) -> ProfileObject {
    let mut object = json!({ "id": id, "displayname": name });
    let avatar_url = match avatar {
        ProfileAvatar::Image(AvatarImage::Mxc(mxc)) => Some(mxc.as_str()),
        ProfileAvatar::Cleared => Some(""),
        ProfileAvatar::Image(AvatarImage::Encrypted(_)) | ProfileAvatar::Member => None,
    };
    if let (Some(avatar_url), Some(fields)) = (avatar_url, object.as_object_mut()) {
        fields.insert("avatar_url".to_owned(), json!(avatar_url));
    }
    ProfileObject::new(object.to_string())
}

pub fn sent_as(profile: &SavedProfile) -> MessageProfile {
    MessageProfile {
        id: profile.id.clone(),
        name: profile.name.clone(),
        avatar: profile.avatar.clone(),
        fallback: profile.name.is_some(),
    }
}

pub fn bridge() -> NamedUser {
    NamedUser::new(BRIDGE_USER, MemberName::Unique(BRIDGE_NAME.to_owned()))
}

pub fn notified() -> (MessageProfile, MessageBody) {
    let profile = MIRA.profile();
    let body = NOTIFIED.body();
    let body = match profile.fallback_name() {
        Some(name) => profile_fallback::without_fallback(body, name),
        None => body,
    };
    (profile, body)
}

pub fn avatar_asset(mxc: &str) -> Option<&'static str> {
    asset_of(AVATAR_ASSETS, mxc)
}

pub fn encrypted_avatar_asset(content: &str) -> Option<&'static str> {
    asset_of(ENCRYPTED_AVATAR_ASSETS, content)
}

fn asset_of(assets: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    assets
        .iter()
        .find(|(known, _)| *known == key)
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
        append_bridged(messages, &template, "bridge", BRIDGED);
    }
    if scenario.encrypted {
        append_bridged(messages, &template, "encrypted", ENCRYPTED);
    }
    if scenario.quotes {
        append_quotes(messages, &template);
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

fn append_bridged(
    messages: &mut Vec<TimelineMessage>,
    template: &TimelineMessage,
    set: &str,
    bridged: &[Said],
) {
    for (index, said) in bridged.iter().enumerate() {
        let message = appended(template, &format!("{set}-{index}"), Some(said));
        messages.push(TimelineMessage {
            sender: BRIDGE_USER.to_owned(),
            sender_name: MemberName::Unique(BRIDGE_NAME.to_owned()),
            sender_avatar_url: Some(BRIDGE_AVATAR.to_owned()),
            sender_pronouns: Vec::new(),
            ..message
        });
    }
}

fn append_quotes(messages: &mut Vec<TimelineMessage>, template: &TimelineMessage) {
    for (index, quoting) in QUOTING.iter().enumerate() {
        let quoted_id = row_id(quoting.quoted);
        let Some(quote) = messages
            .iter()
            .find(|message| message.unique_id == quoted_id)
            .map(|quoted| data::quote_of(quoted_id.clone(), quoted))
        else {
            continue;
        };
        let body = Spoken::Text(quoting.reply, None).body();
        let reply = TimelineMessage {
            body_emoji: media::emoji_states(&body),
            body,
            reply: Some(quote),
            ..appended(template, &format!("quotes-{index}"), None)
        };
        messages.push(if quoting.yours { yours(reply) } else { reply });
    }
}

fn row_id(suffix: &str) -> String {
    format!("demo-profiles-{suffix}")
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
                Face::Member => ProfileAvatar::Member,
                Face::Cleared => ProfileAvatar::Cleared,
                Face::Mxc(mxc) => ProfileAvatar::Image(AvatarImage::Mxc(mxc.to_owned())),
                Face::Encrypted(content) => ProfileAvatar::Image(AvatarImage::Encrypted(
                    ContentKey::new(content.to_owned()),
                )),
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
    let id = row_id(suffix);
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
