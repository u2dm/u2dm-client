use std::sync::OnceLock;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::{data, media};
use crate::domain::media::ImageMeta;
use crate::domain::member_name::MemberName;
use crate::domain::message::{
    DecryptionFailure, MessageBody, ReplyInfo, RichText, Shield, ShieldCode, TimelineMessage,
};
use crate::domain::room::RoomId;

const ENV_VAR: &str = "U2DM_DEMO_SHIELDS";
const SHAPING: &str = "demo mode: adding messages the encryption cannot vouch for";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "adds messages to !design:demo.local whose senders the encryption cannot vouch for",
    combinable: true,
    flags: &[
        Flag {
            value: "marks",
            effect: "one message per shield a decrypted row can carry: five warnings and the grey notice",
            note: "a photo and a sticker carry one too, on the overlay chip and under the sticker",
        },
        Flag {
            value: "hidden",
            effect: "messages the trust requirement refused, one per reason, beside an unexplained one",
            note: "Show message reveals a text, a photo and a reply until the room is opened again",
        },
        Flag {
            value: "undecryptable",
            effect: "messages whose room key this session lacks, one per cause the SDK names",
            note: "sent before you joined, withheld from unverified sessions, withheld by the sender, history with key storage off, history before this session was verified",
        },
        Flag {
            value: "own",
            effect: "your message from a device you never verified, warned, and one refused",
            note: "the refused one is what an unverified U2DM shows for its own sends",
        },
        Flag {
            value: "show-fails",
            effect: "Show message on a refused one fails",
            note: "combine with hidden or own; the row keeps its button and a toast says so",
        },
        Flag {
            value: "all",
            effect: "marks, hidden, undecryptable and own",
            note: "",
        },
    ],
    notes: &["only !design:demo.local changes, an encrypted room; open it with select_room"],
};

const ROOM: &str = "!design:demo.local";
const NADIA: &str = "@nadia:matrix.org";
const JORDAN: &str = "@jordan:matrix.org";
const PRIYA: &str = "@priya:matrix.org";
const PHOTO_CONTENT: &str = "demo-rust-chart";
const PHOTO_WIDTH: u32 = 1040;
const PHOTO_HEIGHT: u32 = 660;
const STICKER_CONTENT: &str = "demo-sticker-ship";
const STICKER_EXTENT: u32 = 512;
const HIDDEN_UNSIGNED: &str = "demo-shields-hidden-unsigned";
const HIDDEN_UNKNOWN: &str = "demo-shields-hidden-unknown";
const HIDDEN_CHANGED: &str = "demo-shields-hidden-changed";
const OWN_HIDDEN: &str = "demo-shields-own-hidden";
const QUOTED: &str = "demo-design-1";

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub marks: bool,
    pub hidden: bool,
    pub undecryptable: bool,
    pub own: bool,
    pub show_fails: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "marks" => scenario.marks = true,
        "hidden" => scenario.hidden = true,
        "undecryptable" => scenario.undecryptable = true,
        "own" => scenario.own = true,
        "show-fails" => scenario.show_fails = true,
        "all" => {
            scenario.marks = true;
            scenario.hidden = true;
            scenario.undecryptable = true;
            scenario.own = true;
        }
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

struct Post<'a> {
    id: &'a str,
    sender: &'a str,
    minutes_ago: u64,
    body: MessageBody,
    shield: Shield,
}

fn text(body: &str) -> MessageBody {
    MessageBody::Text(RichText::plain(body.to_owned()))
}

fn hidden(failure: DecryptionFailure) -> MessageBody {
    MessageBody::UnableToDecrypt(failure)
}

fn photo() -> MessageBody {
    MessageBody::Image {
        caption: None,
        meta: ImageMeta {
            width: Some(PHOTO_WIDTH),
            height: Some(PHOTO_HEIGHT),
            mimetype: Some("image/png".to_owned()),
            filename: Some("onboarding-v3.png".to_owned()),
            thumbnail: Some(media::content_of(PHOTO_CONTENT)),
        },
    }
}

fn sticker() -> MessageBody {
    MessageBody::Sticker {
        alt: "ship it".to_owned(),
        meta: ImageMeta {
            width: Some(STICKER_EXTENT),
            height: Some(STICKER_EXTENT),
            mimetype: Some("image/png".to_owned()),
            filename: None,
            thumbnail: Some(media::content_of(STICKER_CONTENT)),
        },
    }
}

fn marked_posts() -> Vec<Post<'static>> {
    vec![
        Post {
            id: "demo-shields-unsigned",
            sender: NADIA,
            minutes_ago: 20,
            body: text("posting from the old tablet, the one I never set up properly"),
            shield: Shield::Warning(ShieldCode::UnsignedDevice),
        },
        Post {
            id: "demo-shields-unknown",
            sender: JORDAN,
            minutes_ago: 19,
            body: text("is my work laptop still logged in? I wiped it last week"),
            shield: Shield::Warning(ShieldCode::UnknownDevice),
        },
        Post {
            id: "demo-shields-changed",
            sender: PRIYA,
            minutes_ago: 18,
            body: text("had to reset everything after my phone died, verify me again pls"),
            shield: Shield::Warning(ShieldCode::VerificationViolation),
        },
        Post {
            id: "demo-shields-mismatched",
            sender: JORDAN,
            minutes_ago: 17,
            body: text("standup moves to 10:30, relayed by the bridge"),
            shield: Shield::Warning(ShieldCode::MismatchedSender),
        },
        Post {
            id: "demo-shields-clear",
            sender: NADIA,
            minutes_ago: 16,
            body: text("this one went out unencrypted, sorry"),
            shield: Shield::Warning(ShieldCode::SentInClear),
        },
        Post {
            id: "demo-shields-backup",
            sender: PRIYA,
            minutes_ago: 15,
            body: text("found this in the history the key backup gave me back"),
            shield: Shield::Notice(ShieldCode::AuthenticityNotGuaranteed),
        },
        Post {
            id: "demo-shields-photo",
            sender: NADIA,
            minutes_ago: 14,
            body: photo(),
            shield: Shield::Warning(ShieldCode::UnsignedDevice),
        },
        Post {
            id: "demo-shields-sticker",
            sender: JORDAN,
            minutes_ago: 13,
            body: sticker(),
            shield: Shield::Notice(ShieldCode::AuthenticityNotGuaranteed),
        },
    ]
}

fn hidden_posts() -> Vec<Post<'static>> {
    vec![
        Post {
            id: HIDDEN_UNSIGNED,
            sender: JORDAN,
            minutes_ago: 12,
            body: hidden(DecryptionFailure::UnsignedDevice),
            shield: Shield::None,
        },
        Post {
            id: HIDDEN_UNKNOWN,
            sender: NADIA,
            minutes_ago: 11,
            body: hidden(DecryptionFailure::UnknownDevice),
            shield: Shield::None,
        },
        Post {
            id: HIDDEN_CHANGED,
            sender: PRIYA,
            minutes_ago: 10,
            body: hidden(DecryptionFailure::VerificationViolation),
            shield: Shield::None,
        },
        Post {
            id: "demo-shields-hidden-unexplained",
            sender: NADIA,
            minutes_ago: 9,
            body: hidden(DecryptionFailure::Unexplained),
            shield: Shield::None,
        },
    ]
}

fn undecryptable_posts() -> Vec<Post<'static>> {
    vec![
        Post {
            id: "demo-shields-missing-before-join",
            sender: JORDAN,
            minutes_ago: 8,
            body: hidden(DecryptionFailure::SentBeforeJoining),
            shield: Shield::None,
        },
        Post {
            id: "demo-shields-missing-withheld-unverified",
            sender: PRIYA,
            minutes_ago: 7,
            body: hidden(DecryptionFailure::WithheldFromUnverified),
            shield: Shield::None,
        },
        Post {
            id: "demo-shields-missing-withheld",
            sender: NADIA,
            minutes_ago: 6,
            body: hidden(DecryptionFailure::WithheldBySender),
            shield: Shield::None,
        },
        Post {
            id: "demo-shields-missing-history-no-backup",
            sender: JORDAN,
            minutes_ago: 5,
            body: hidden(DecryptionFailure::HistoryWithoutBackup),
            shield: Shield::None,
        },
        Post {
            id: "demo-shields-missing-history-unverified",
            sender: PRIYA,
            minutes_ago: 4,
            body: hidden(DecryptionFailure::HistoryNeedsVerification),
            shield: Shield::None,
        },
    ]
}

fn own_posts(own_user: &str) -> Vec<Post<'_>> {
    vec![
        Post {
            id: "demo-shields-own-warned",
            sender: own_user,
            minutes_ago: 3,
            body: text("sent from this laptop before I verified it"),
            shield: Shield::Warning(ShieldCode::UnsignedDevice),
        },
        Post {
            id: OWN_HIDDEN,
            sender: own_user,
            minutes_ago: 2,
            body: hidden(DecryptionFailure::UnsignedDevice),
            shield: Shield::None,
        },
    ]
}

pub fn revealed(refused: &TimelineMessage, loaded: &[TimelineMessage]) -> Option<TimelineMessage> {
    if scenario().show_fails {
        return None;
    }
    let event_id = refused.event_id.as_deref()?;
    let (body, code) = match event_id {
        HIDDEN_UNSIGNED => (
            text("the big meeting room is mine until lunch, sorry"),
            ShieldCode::UnsignedDevice,
        ),
        HIDDEN_UNKNOWN => (photo(), ShieldCode::UnknownDevice),
        HIDDEN_CHANGED => (
            text("love it, the second screen finally breathes"),
            ShieldCode::VerificationViolation,
        ),
        OWN_HIDDEN => (
            text("can someone approve my tablet? it still says unverified"),
            ShieldCode::UnsignedDevice,
        ),
        _ => return None,
    };
    Some(TimelineMessage {
        body,
        shield: Shield::Warning(code),
        reply: (event_id == HIDDEN_CHANGED)
            .then(|| quote(loaded))
            .flatten(),
        ..refused.clone()
    })
}

fn quote(loaded: &[TimelineMessage]) -> Option<ReplyInfo> {
    let quoted = loaded
        .iter()
        .find(|message| message.event_id.as_deref() == Some(QUOTED))?;
    Some(ReplyInfo {
        event_id: QUOTED.to_owned(),
        sender: data::sender_of(quoted),
        kind: quoted.body.preview_kind(),
        body: data::body_preview(&quoted.body),
    })
}

fn message(post: Post<'_>, own_user: &str, now_ms: u64) -> TimelineMessage {
    let is_own = post.sender == own_user;
    let at = data::minutes_before(now_ms, post.minutes_ago);
    TimelineMessage {
        sender_name: if is_own {
            data::own_sender_name()
        } else {
            MemberName::Unset
        },
        is_own,
        shield: post.shield,
        ..data::posted(post.id, post.sender, at, post.body)
    }
}

pub fn apply_scenario(room_id: &RoomId, messages: &mut Vec<TimelineMessage>, now_ms: u64) {
    if room_id.as_ref() != ROOM {
        return;
    }
    let scenario = scenario();
    let own_user = data::own_user();
    let mut posts = Vec::new();
    if scenario.marks {
        posts.extend(marked_posts());
    }
    if scenario.hidden {
        posts.extend(hidden_posts());
    }
    if scenario.undecryptable {
        posts.extend(undecryptable_posts());
    }
    if scenario.own {
        posts.extend(own_posts(own_user));
    }
    messages.extend(
        posts
            .into_iter()
            .map(|post| message(post, own_user, now_ms)),
    );
}
