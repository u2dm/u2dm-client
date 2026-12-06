use std::env;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::time::sleep;

use super::catalog::{Flag, Scenarios};
use crate::domain::verification::{
    VerificationEmoji, VerificationEvent, VerificationPeer, VerificationRefusal,
};

const ENV_VAR: &str = "U2DM_DEMO_VERIFY";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "drives a scripted SAS verification flow",
    combinable: false,
    flags: &[
        Flag {
            value: "self",
            effect: "request for this session; Accept, emojis, They match, done",
            note: "also the fallback for any unrecognised value",
        },
        Flag {
            value: "other",
            effect: "the same flow but from @sarah:matrix.org, so the sender line renders",
            note: "",
        },
        Flag {
            value: "accept-fails",
            effect: "Accept fails, exercising the in-dialog error",
            note: "",
        },
        Flag {
            value: "confirm-fails",
            effect: "reaches the emojis, then \"They match\" fails",
            note: "",
        },
        Flag {
            value: "reject-fails",
            effect: "Decline fails, leaving a live flow the user must retry",
            note: "",
        },
        Flag {
            value: "timeout",
            effect: "nobody answers and the request cancels itself",
            note: "",
        },
        Flag {
            value: "refused-cannot-sign",
            effect: "the request from @sarah:matrix.org is declined because this session cannot sign identities",
            note: "a toast says so and no dialog opens; other refuses the same way while U2DM_DEMO_ENCRYPTION leaves this session unverified",
        },
        Flag {
            value: "refused-no-identity",
            effect: "the request from @sarah:matrix.org is declined because she has no cross-signing identity",
            note: "a toast says so and no dialog opens",
        },
        Flag {
            value: "session-only",
            effect: "the flow from @sarah:matrix.org ends having checked only her session, not her identity",
            note: "the dialog's last step says to ask her to verify that session first",
        },
    ],
    notes: &["the request arrives 3s after the chat opens; each action pauses 900ms"],
};
const REQUEST_DELAY: Duration = Duration::from_secs(3);
const STEP_DELAY: Duration = Duration::from_millis(900);
const SENDER: &str = "@sarah:matrix.org";

const EMOJIS: [(&str, &str); 7] = [
    ("🐶", "Dog"),
    ("🦄", "Unicorn"),
    ("🌰", "Chestnut"),
    ("🎸", "Guitar"),
    ("🚀", "Rocket"),
    ("🔑", "Key"),
    ("🍀", "Clover"),
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum FailingStep {
    #[default]
    None,
    Accept,
    Confirm,
    Reject,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Ending {
    #[default]
    Verified,
    SessionOnly,
}

pub struct VerificationDemo {
    pub is_self: bool,
    pub times_out: bool,
    pub fails: FailingStep,
    refusal: Option<VerificationRefusal>,
    ending: Ending,
}

impl Default for VerificationDemo {
    fn default() -> Self {
        Self {
            is_self: true,
            times_out: false,
            fails: FailingStep::None,
            refusal: None,
            ending: Ending::Verified,
        }
    }
}

pub fn requested() -> Option<&'static VerificationDemo> {
    static DEMO: OnceLock<Option<VerificationDemo>> = OnceLock::new();
    DEMO.get_or_init(from_env).as_ref()
}

fn from_env() -> Option<VerificationDemo> {
    let demo = match env::var(ENV_VAR).ok()?.as_str() {
        "other" => VerificationDemo {
            is_self: false,
            ..VerificationDemo::default()
        },
        "accept-fails" => VerificationDemo {
            fails: FailingStep::Accept,
            ..VerificationDemo::default()
        },
        "confirm-fails" => VerificationDemo {
            fails: FailingStep::Confirm,
            ..VerificationDemo::default()
        },
        "reject-fails" => VerificationDemo {
            fails: FailingStep::Reject,
            ..VerificationDemo::default()
        },
        "timeout" => VerificationDemo {
            times_out: true,
            ..VerificationDemo::default()
        },
        "refused-cannot-sign" => VerificationDemo {
            is_self: false,
            refusal: Some(VerificationRefusal::CannotSign),
            ..VerificationDemo::default()
        },
        "refused-no-identity" => VerificationDemo {
            is_self: false,
            refusal: Some(VerificationRefusal::NoIdentity),
            ..VerificationDemo::default()
        },
        "session-only" => VerificationDemo {
            is_self: false,
            ending: Ending::SessionOnly,
            ..VerificationDemo::default()
        },
        _ => VerificationDemo::default(),
    };
    announce(&demo);
    Some(demo)
}

fn announce(demo: &VerificationDemo) {
    tracing::info!(
        "demo mode: a verification request arrives {}s after the chat opens",
        REQUEST_DELAY.as_secs()
    );
    if demo.times_out {
        tracing::info!("demo mode: the request times out on its own, reaching the cancelled step");
    }
    if demo.fails != FailingStep::None {
        tracing::info!("demo mode: an action fails so the in-dialog error is reachable");
    }
}

pub fn arrival(demo: &VerificationDemo, session_verified: bool) -> VerificationEvent {
    let refusal = match demo.refusal {
        None if !demo.is_self && !session_verified => Some(VerificationRefusal::CannotSign),
        refusal => refusal,
    };
    if let Some(refusal) = refusal {
        tracing::info!(
            ?refusal,
            "demo mode: declining the request as the adapter would"
        );
        return VerificationEvent::Refused {
            sender: SENDER.to_owned(),
            refusal,
        };
    }
    let from = if demo.is_self {
        VerificationPeer::OwnSessions
    } else {
        VerificationPeer::Person(SENDER.to_owned())
    };
    VerificationEvent::Requested { from }
}

pub fn ending(demo: &VerificationDemo) -> VerificationEvent {
    match demo.ending {
        Ending::Verified => VerificationEvent::Done,
        Ending::SessionOnly => VerificationEvent::DoneSessionOnly,
    }
}

pub fn emojis() -> VerificationEvent {
    VerificationEvent::Emojis(
        EMOJIS
            .iter()
            .map(|(symbol, description)| VerificationEmoji {
                symbol: (*symbol).to_owned(),
                description: (*description).to_owned(),
            })
            .collect(),
    )
}

pub async fn pause() {
    sleep(STEP_DELAY).await;
}

pub async fn wait_for_request() {
    sleep(REQUEST_DELAY).await;
}
