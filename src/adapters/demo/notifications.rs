use std::collections::{HashMap, HashSet};
use std::mem::discriminant;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tracing::field;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::{data, profiles};
use crate::adapters::notifier;
use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::message::{
    DecryptionFailure, MessageBody, MessagePreviewKind, RichText, ServiceEvent,
};
use crate::domain::message_profile::MessageProfile;
use crate::domain::push::{NoticeButton, NoticeContent, PushTweaks};
use crate::domain::room::RoomId;
use crate::ports::notifier::{
    ActivationSink, DesktopNotice, NoticeAction, NoticeActivation, NoticeKey, NotifierPort,
    RingNotice,
};

const ENV_VAR: &str = "U2DM_DEMO_NOTIFY";
const SHAPING: &str = "demo mode: shaping which messages notify";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "makes messages arrive in rooms that are not open, as push rules would notify them, and logs the desktop notifications instead of showing them",
    combinable: true,
    flags: &[
        Flag {
            value: "group",
            effect: "a message arrives in !rust:demo.local three seconds after the session starts",
            note: "",
        },
        Flag {
            value: "dm",
            effect: "Priya writes in her direct chat, with the sound tweak a DM rule sets",
            note: "",
        },
        Flag {
            value: "mention",
            effect: "a message in !matrixhq:demo.local names you, with the highlight and sound tweaks",
            note: "the room was already unread, so its notification shows at once",
        },
        Flag {
            value: "spoiler",
            effect: "a message in !design:demo.local hides its ending under a spoiler",
            note: "the notification shows the cover label, never the hidden words",
        },
        Flag {
            value: "profile",
            effect: "the Discord bridge speaks in !rust:demo.local as Mira, a per-message profile (MSC4144) whose fallback the notification and the room's preview leave out",
            note: "the notification reads \"Mira via Discord Bridge: ...\"",
        },
        Flag {
            value: "undecryptable",
            effect: "Nina sends a message this session cannot decrypt",
            note: "the notification says it is encrypted",
        },
        Flag {
            value: "muted",
            effect: "a message arrives in the muted !linux:demo.local, lighting its plain dot",
            note: "push rules silence a muted room, so nothing notifies",
        },
        Flag {
            value: "burst",
            effect: "three messages arrive in !rust:demo.local a second apart",
            note: "each replaces the room's notification",
        },
        Flag {
            value: "read-elsewhere",
            effect: "the first arrival's room is read on another device three seconds later",
            note: "its notification is withdrawn",
        },
        Flag {
            value: "invite",
            effect: "Leo's chat invite is held back, then arrives with a notification",
            note: "",
        },
        Flag {
            value: "call",
            effect: "Kai's call in !matrixhq:demo.local notifies the room, five seconds after the session starts or after the arrivals before it",
            note: "its notification offers Join call; add U2DM_DEMO_CALLS=group-call for the call itself, or the call sheet says the call ended",
        },
        Flag {
            value: "desktop",
            effect: "also shows the notifications on the real desktop over D-Bus",
            note: "for a person watching; scripted runs leave it off",
        },
        Flag {
            value: "all",
            effect: "every arrival except burst, call and profile, then read-elsewhere and invite",
            note: "",
        },
    ],
    notes: &[
        "nothing pops up while the window has focus: send window_focus false first",
        "each notification logs `demo: a desktop notification shows` with the buttons it offers and whether it asks for a reply, each withdrawal `demo: a desktop notification is withdrawn`",
        "the click_notification probe op clicks a shown notification, presses one of the buttons it offers, or types a reply into it",
        "DemoNotifier stands for a server with inline replies, so every notice that may take a reply offers its field",
    ],
};

const FIRST_ARRIVAL: Duration = Duration::from_secs(3);
const CALL_NOTICE_AFTER: Duration = Duration::from_secs(5);
const ARRIVAL_GAP: Duration = Duration::from_millis(1500);
const BURST_GAP: Duration = Duration::from_secs(1);
pub const ROOM_ECHO_LAG: Duration = Duration::from_millis(250);
const READ_ELSEWHERE_AFTER: Duration = Duration::from_secs(3);
pub const LATE_INVITE: &str = "!invite-leo:demo.local";
pub const SOUND_ONLY: PushTweaks = PushTweaks {
    highlight: false,
    sound: true,
};
const HIGHLIGHT_AND_SOUND: PushTweaks = PushTweaks {
    highlight: true,
    sound: true,
};
const GROUP_ROOM: &str = "!rust:demo.local";
const DIRECT_ROOM: &str = "!priya:demo.local";
const MENTION_ROOM: &str = "!matrixhq:demo.local";
const SPOILER_ROOM: &str = "!design:demo.local";
const UNDECRYPTABLE_ROOM: &str = "!nina:demo.local";
const MUTED_ROOM: &str = "!linux:demo.local";
const CALL_ROOM: &str = "!matrixhq:demo.local";
const CALLER: &str = "@kai:matrix.org";
const BURST: [&str; 3] = [
    "The build is green again",
    "Merging the parser fix now",
    "Done, thanks everyone",
];

#[derive(Default, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct Scenario {
    pub group: bool,
    pub dm: bool,
    pub mention: bool,
    pub spoiler: bool,
    pub profile: bool,
    pub undecryptable: bool,
    pub muted: bool,
    pub burst: bool,
    pub read_elsewhere: bool,
    pub invite: bool,
    pub call: bool,
    pub desktop: bool,
}

pub fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "group" => scenario.group = true,
        "dm" => scenario.dm = true,
        "mention" => scenario.mention = true,
        "spoiler" => scenario.spoiler = true,
        "profile" => scenario.profile = true,
        "undecryptable" => scenario.undecryptable = true,
        "muted" => scenario.muted = true,
        "burst" => scenario.burst = true,
        "read-elsewhere" => scenario.read_elsewhere = true,
        "invite" => scenario.invite = true,
        "call" => scenario.call = true,
        "desktop" => scenario.desktop = true,
        "all" => {
            scenario.group = true;
            scenario.dm = true;
            scenario.mention = true;
            scenario.spoiler = true;
            scenario.undecryptable = true;
            scenario.muted = true;
            scenario.read_elsewhere = true;
            scenario.invite = true;
        }
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

pub struct Arrival {
    pub room_id: RoomId,
    pub sender: Option<NamedUser>,
    pub profile: Option<MessageProfile>,
    pub body: MessageBody,
    pub kind: MessagePreviewKind,
    pub tweaks: PushTweaks,
    pub notifies: bool,
}

impl Arrival {
    fn text(room_id: &str, text: &str, tweaks: PushTweaks) -> Self {
        Self::of(
            room_id,
            MessageBody::Text(RichText::plain(text.to_owned())),
            tweaks,
        )
    }

    fn of(room_id: &str, body: MessageBody, tweaks: PushTweaks) -> Self {
        Self {
            room_id: RoomId::new(room_id),
            sender: None,
            profile: None,
            kind: body.preview_kind(),
            body,
            tweaks,
            notifies: true,
        }
    }

    fn call_notice() -> Self {
        Self {
            sender: Some(NamedUser::new(
                CALLER,
                MemberName::new(data::person_name(CALLER).as_deref(), false),
            )),
            ..Self::of(
                CALL_ROOM,
                MessageBody::Service(ServiceEvent::CallNotification {
                    video: false,
                    declined_by: None,
                }),
                PushTweaks::default(),
            )
        }
    }

    fn bridged() -> Self {
        let (profile, body) = profiles::notified();
        Self {
            sender: Some(profiles::bridge()),
            profile: Some(profile),
            ..Self::of(GROUP_ROOM, body, PushTweaks::default())
        }
    }

    pub fn preview(&self) -> RichText {
        data::body_preview(&self.body)
    }

    pub fn profile_name(&self) -> Option<String> {
        self.profile.as_ref()?.name.clone()
    }

    pub fn service(&self) -> Option<&ServiceEvent> {
        match &self.body {
            MessageBody::Service(event) => Some(event),
            _ => None,
        }
    }

    pub fn notice_content(
        &self,
        sender: NamedUser,
        shown_sender: Option<NamedUser>,
    ) -> NoticeContent {
        match self.service() {
            Some(event) => NoticeContent::Service {
                actor: sender,
                event: event.clone(),
            },
            None => NoticeContent::Message {
                sender: shown_sender,
                profile: self.profile_name(),
                kind: self.kind,
                body: self.preview(),
            },
        }
    }
}

pub enum Step {
    Arrive(Box<Arrival>),
    ReadElsewhere(RoomId),
    Invite,
}

pub struct Timed {
    pub after: Duration,
    pub step: Step,
}

pub fn script() -> Vec<Timed> {
    let demo = scenario();
    let arrivals = arrivals(demo);
    let first_room = arrivals.first().map(|arrival| arrival.room_id.clone());
    let mut steps = scheduled(arrivals);
    if demo.burst {
        let opens_script = steps.is_empty();
        steps.extend(BURST.iter().enumerate().map(|(index, text)| Timed {
            after: if index == 0 && opens_script {
                FIRST_ARRIVAL
            } else {
                BURST_GAP
            },
            step: Step::Arrive(Box::new(Arrival::text(
                GROUP_ROOM,
                text,
                PushTweaks::default(),
            ))),
        }));
    }
    if demo.read_elsewhere
        && let Some(room_id) = first_room
    {
        steps.push(Timed {
            after: READ_ELSEWHERE_AFTER,
            step: Step::ReadElsewhere(room_id),
        });
    }
    if demo.invite {
        steps.push(Timed {
            after: if steps.is_empty() {
                FIRST_ARRIVAL
            } else {
                ARRIVAL_GAP
            },
            step: Step::Invite,
        });
    }
    if demo.call {
        steps.push(Timed {
            after: if steps.is_empty() {
                CALL_NOTICE_AFTER
            } else {
                ARRIVAL_GAP
            },
            step: Step::Arrive(Box::new(Arrival::call_notice())),
        });
    }
    steps
}

fn arrivals(demo: Scenario) -> Vec<Arrival> {
    let mut arrivals = Vec::new();
    if demo.group {
        arrivals.push(Arrival::text(
            GROUP_ROOM,
            "Has anyone tried the new trait solver yet?",
            PushTweaks::default(),
        ));
    }
    if demo.dm {
        arrivals.push(Arrival::text(
            DIRECT_ROOM,
            "Are we still on for lunch tomorrow?",
            SOUND_ONLY,
        ));
    }
    if demo.mention {
        arrivals.push(mention());
    }
    if demo.spoiler {
        arrivals.push(spoiler());
    }
    if demo.profile {
        arrivals.push(Arrival::bridged());
    }
    if demo.undecryptable {
        arrivals.push(Arrival::of(
            UNDECRYPTABLE_ROOM,
            MessageBody::UnableToDecrypt(DecryptionFailure::default()),
            SOUND_ONLY,
        ));
    }
    if demo.muted {
        arrivals.push(Arrival {
            notifies: false,
            ..Arrival::text(MUTED_ROOM, "Kernel 7.3 is out", PushTweaks::default())
        });
    }
    arrivals
}

fn scheduled(arrivals: Vec<Arrival>) -> Vec<Timed> {
    arrivals
        .into_iter()
        .enumerate()
        .map(|(index, arrival)| Timed {
            after: if index == 0 {
                FIRST_ARRIVAL
            } else {
                ARRIVAL_GAP
            },
            step: Step::Arrive(Box::new(arrival)),
        })
        .collect()
}

fn mention() -> Arrival {
    let own = data::own_member_name();
    let name = own.set().unwrap_or(data::own_user());
    Arrival::text(
        MENTION_ROOM,
        &format!("{name}, could you look at the release notes before Friday?"),
        HIGHLIGHT_AND_SOUND,
    )
}

fn spoiler() -> Arrival {
    let plain = "No spoilers, but the ending: [spoiler]".to_owned();
    let html =
        "No spoilers, but the ending: <span data-mx-spoiler>the robot was the narrator</span>"
            .to_owned();
    Arrival::of(
        SPOILER_ROOM,
        MessageBody::Text(RichText::formatted(plain, html)),
        PushTweaks::default(),
    )
}

struct Offered {
    buttons: Vec<NoticeButton>,
    reply: bool,
}

pub struct DemoNotifier {
    sink: Mutex<Option<ActivationSink>>,
    shown: Mutex<HashMap<NoticeKey, Offered>>,
    rings: Mutex<HashSet<RoomId>>,
    desktop: Option<Arc<dyn NotifierPort>>,
}

static NOTIFIER: OnceLock<Arc<DemoNotifier>> = OnceLock::new();

pub fn notifier() -> Arc<dyn NotifierPort> {
    let notifier = NOTIFIER.get_or_init(|| {
        Arc::new(DemoNotifier {
            sink: Mutex::new(None),
            shown: Mutex::new(HashMap::new()),
            rings: Mutex::new(HashSet::new()),
            desktop: scenario().desktop.then(notifier::desktop),
        })
    });
    Arc::clone(notifier) as Arc<dyn NotifierPort>
}

pub fn click(key: NoticeKey, token: Option<String>, action: NoticeAction) -> bool {
    let Some(notifier) = NOTIFIER.get() else {
        return false;
    };
    let rings = key.room().is_some_and(|room_id| {
        notifier
            .rings
            .lock()
            .is_ok_and(|rings| rings.contains(room_id))
    });
    let offered = notifier
        .shown
        .lock()
        .ok()
        .and_then(|shown| offered_action(rings, shown.get(&key), action));
    let sink = notifier.sink.lock().ok().and_then(|sink| sink.clone());
    let (Some(sink), Some(action)) = (sink, offered) else {
        return false;
    };
    tracing::debug!(?key, ?action, "demo: a desktop notification is clicked");
    sink(NoticeActivation { key, token, action });
    true
}

fn offered_action(
    rings: bool,
    shown: Option<&Offered>,
    action: NoticeAction,
) -> Option<NoticeAction> {
    let offered = match &action {
        NoticeAction::Answer | NoticeAction::Decline => rings,
        NoticeAction::Open => rings || shown.is_some(),
        NoticeAction::Pressed(asked) => {
            return shown?
                .buttons
                .iter()
                .find(|button| discriminant(*button) == discriminant(asked))
                .map(|button| NoticeAction::Pressed(*button));
        }
        NoticeAction::Reply(_) => shown.is_some_and(|offered| offered.reply),
    };
    offered.then_some(action)
}

impl NotifierPort for DemoNotifier {
    fn show(&self, notice: DesktopNotice) {
        let offered = Offered {
            buttons: notice
                .buttons
                .iter()
                .map(|offered| offered.button)
                .collect(),
            reply: notice.reply.is_some(),
        };
        let shown_buttons = format!("{:?}", offered.buttons);
        let reply = offered.reply;
        let replaces = self
            .shown
            .lock()
            .is_ok_and(|mut shown| shown.insert(notice.key.clone(), offered).is_some());
        tracing::info!(
            room_id = notice.key.room().map(field::display),
            summary = notice.summary,
            body = notice.body,
            sound = notice.sound,
            buttons = shown_buttons,
            reply,
            category = ?notice.category,
            replaces,
            "demo: a desktop notification shows"
        );
        if let Some(desktop) = &self.desktop {
            desktop.show(notice);
        }
    }

    fn withdraw(&self, key: &NoticeKey) {
        if self
            .shown
            .lock()
            .is_ok_and(|mut shown| shown.remove(key).is_some())
        {
            tracing::info!(
                room_id = key.room().map(field::display),
                "demo: a desktop notification is withdrawn"
            );
        }
        if let Some(desktop) = &self.desktop {
            desktop.withdraw(key);
        }
    }

    fn withdraw_all(&self) {
        let withdrawn = self
            .shown
            .lock()
            .map(|mut shown| shown.drain().count())
            .unwrap_or_default()
            + self
                .rings
                .lock()
                .map(|mut rings| rings.drain().count())
                .unwrap_or_default();
        if withdrawn > 0 {
            tracing::info!(withdrawn, "demo: every desktop notification is withdrawn");
        }
        if let Some(desktop) = &self.desktop {
            desktop.withdraw_all();
        }
    }

    fn ring(&self, notice: RingNotice) {
        let replaces = self
            .rings
            .lock()
            .is_ok_and(|mut rings| !rings.insert(notice.key.clone()));
        tracing::info!(
            room_id = %notice.key,
            summary = notice.summary,
            body = notice.body,
            sound = notice.sound,
            answers = notice.answer_label.is_some(),
            replaces,
            "demo: a call rings"
        );
        if let Some(desktop) = &self.desktop {
            desktop.ring(notice);
        }
    }

    fn stop_ringing(&self, key: &RoomId) {
        if self.rings.lock().is_ok_and(|mut rings| rings.remove(key)) {
            tracing::info!(room_id = %key, "demo: the ringing stops");
        }
        if let Some(desktop) = &self.desktop {
            desktop.stop_ringing(key);
        }
    }

    fn on_activation(&self, sink: ActivationSink) {
        if let Some(desktop) = &self.desktop {
            desktop.on_activation(Arc::clone(&sink));
        }
        if let Ok(mut slot) = self.sink.lock() {
            *slot = Some(sink);
        }
    }
}
