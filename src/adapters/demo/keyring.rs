use std::mem;
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::watch;

use super::catalog::{Flag, Scenarios, scenario_from_env};
use super::pace::sleep;
use crate::domain::keyring::{
    ClosedKeyring, Keeper, KeyringService, KeyringStatus, KeyringTrouble, WhyClosed,
};
use crate::ports::keyring::KeyringPort;

const ENV_VAR: &str = "U2DM_DEMO_KEYRING";
const SHAPING: &str = "demo mode: shaping the keyring";
const NO_ANSWER: &str = "the demo keyring does not answer";
const TWO_ENTRIES: &str = "session-credentials: 2 entries match";
const PROMPT_ANSWERED_AFTER: Duration = Duration::from_millis(900);

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "shapes the keyring that keeps the session and the store key: closed in every way, and run by any service",
    combinable: true,
    flags: &[
        Flag {
            value: "locked",
            effect: "the keyring starts locked; its prompt unlocks it after 900 ms",
            note: "with U2DM_DEMO_LOGIN set to a login form there is no account here, so nothing asks before Log in",
        },
        Flag {
            value: "access",
            effect: "the keyring is open but has not allowed U2DM to use its entries",
            note: "what KeePassXC does, so combine it with keepassxc",
        },
        Flag {
            value: "missing",
            effect: "no keyring runs until the probe's set_keyring starts one",
            note: "the text names the service that had the entries last, or every one that works with unnamed or without an account",
        },
        Flag {
            value: "no-default",
            effect: "there is no default keyring; asking creates one",
            note: "with keepassxc it is an app without an open database, which cannot be asked",
        },
        Flag {
            value: "unreadable",
            effect: "the keyring runs but every call to it fails",
            note: "",
        },
        Flag {
            value: "broken-entry",
            effect: "the keyring is open, but reading the saved session from it fails every time",
            note: "the only way to the paused start with Try again; every closed keyring waits by itself instead",
        },
        Flag {
            value: "empty",
            effect: "the keyring is open and has neither the session nor the key of the account stored here",
            note: "",
        },
        Flag {
            value: "elsewhere",
            effect: "as empty, because GNOME Keyring had them last and another keyring runs now",
            note: "",
        },
        Flag {
            value: "dismissed",
            effect: "every prompt is dismissed after 900 ms",
            note: "",
        },
        Flag {
            value: "held",
            effect: "a prompt stays open until the probe's answer_keyring_prompt answers it",
            note: "it stays open when nobody waits for it any more; whoever asks next waits for the same one",
        },
        Flag {
            value: "gnome",
            effect: "GNOME Keyring runs it instead of KDE Wallet",
            note: "",
        },
        Flag {
            value: "keepassxc",
            effect: "KeePassXC runs it instead of KDE Wallet",
            note: "",
        },
        Flag {
            value: "unnamed",
            effect: "a service U2DM does not know runs it, so every text says the keyring",
            note: "",
        },
        Flag {
            value: "no-manager",
            effect: "no application that manages the keyring is installed, so Settings offers none",
            note: "",
        },
    ],
    notes: &[
        "unset, KDE Wallet is unlocked and saves everything",
        "the probe's set_keyring closes or opens it at any time, and refresh_session makes a save wait",
    ],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Locked,
    AccessNeeded,
    Missing,
    NoDefault,
    Unreadable,
}

impl State {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "open" => Self::Open,
            "locked" => Self::Locked,
            "access" => Self::AccessNeeded,
            "missing" => Self::Missing,
            "no-default" => Self::NoDefault,
            "unreadable" => Self::Unreadable,
            _ => return None,
        })
    }

    fn status(self) -> KeyringStatus {
        let scenario = scenario();
        let service = scenario.service;
        let nobody = Keeper {
            manager: scenario.manager(),
            ..Keeper::default()
        };
        let nowhere = Keeper {
            service,
            ..nobody.clone()
        };
        let somewhere = Keeper {
            keyring: Some(keyring_of(service).to_owned()),
            ..nowhere.clone()
        };
        let (why, keeper) = match self {
            Self::Open => return KeyringStatus::Open(somewhere),
            Self::Locked => (WhyClosed::Locked, somewhere),
            Self::AccessNeeded => (WhyClosed::AccessNeeded, somewhere),
            Self::Missing => (WhyClosed::Missing, nobody),
            Self::NoDefault => (WhyClosed::NoDefault, nowhere),
            Self::Unreadable => (WhyClosed::Unreadable(NO_ANSWER.to_owned()), nowhere),
        };
        KeyringStatus::Closed(ClosedKeyring { why, keeper })
    }
}

#[derive(Debug)]
pub enum Cue {
    SwitchTo(State),
    AnswerPrompt { accept: bool },
}

#[derive(Clone, Copy)]
enum Answers {
    Accepts,
    Dismisses,
    OnCue,
}

#[derive(Clone, Copy)]
struct Scenario {
    starts: State,
    answers: Answers,
    service: Option<KeyringService>,
    kept_elsewhere: Option<KeyringService>,
    has_entries: bool,
    breaks_on_reading: bool,
    has_manager: bool,
}

impl Scenario {
    fn manager(self) -> Option<String> {
        self.has_manager
            .then(|| manager_of(self.service).to_owned())
    }
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            starts: State::Open,
            answers: Answers::Accepts,
            service: Some(KeyringService::KdeWallet),
            kept_elsewhere: None,
            has_entries: true,
            breaks_on_reading: false,
            has_manager: true,
        }
    }
}

fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "locked" => scenario.starts = State::Locked,
        "access" => scenario.starts = State::AccessNeeded,
        "missing" => scenario.starts = State::Missing,
        "no-default" => scenario.starts = State::NoDefault,
        "unreadable" => scenario.starts = State::Unreadable,
        "broken-entry" => scenario.breaks_on_reading = true,
        "empty" => scenario.has_entries = false,
        "elsewhere" => {
            scenario.has_entries = false;
            scenario.kept_elsewhere = Some(KeyringService::GnomeKeyring);
        }
        "dismissed" => scenario.answers = Answers::Dismisses,
        "held" => scenario.answers = Answers::OnCue,
        "gnome" => scenario.service = Some(KeyringService::GnomeKeyring),
        "keepassxc" => scenario.service = Some(KeyringService::KeePassXc),
        "unnamed" => scenario.service = None,
        "no-manager" => scenario.has_manager = false,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

const fn keyring_of(service: Option<KeyringService>) -> &'static str {
    match service {
        Some(KeyringService::KdeWallet) => "kdewallet",
        Some(KeyringService::GnomeKeyring) => "Login",
        Some(KeyringService::KeePassXc) => "Passwords",
        None => "Default keyring",
    }
}

const fn manager_of(service: Option<KeyringService>) -> &'static str {
    match service {
        Some(KeyringService::KdeWallet) => "KWalletManager",
        Some(KeyringService::KeePassXc) => "KeePassXC",
        Some(KeyringService::GnomeKeyring) | None => "Passwords and Keys",
    }
}

pub struct DemoKeyring {
    status: watch::Sender<KeyringStatus>,
    prompting: watch::Sender<bool>,
}

static KEYRING: LazyLock<Arc<DemoKeyring>> = LazyLock::new(|| {
    Arc::new(DemoKeyring {
        status: watch::Sender::new(scenario().starts.status()),
        prompting: watch::Sender::new(false),
    })
});

pub fn has_entries() -> bool {
    scenario().has_entries
}

pub fn read_trouble() -> Option<KeyringTrouble> {
    scenario()
        .breaks_on_reading
        .then(|| KeyringTrouble::Failed(TWO_ENTRIES.to_owned()))
}

pub fn shared() -> Arc<DemoKeyring> {
    Arc::clone(&KEYRING)
}

pub fn cue(given: &Cue) -> bool {
    match given {
        Cue::SwitchTo(state) => {
            KEYRING.switch_to(*state);
            true
        }
        Cue::AnswerPrompt { accept } => KEYRING.answer_prompt(*accept),
    }
}

impl DemoKeyring {
    pub fn closed(&self) -> Option<ClosedKeyring> {
        match &*self.status.borrow() {
            KeyringStatus::Closed(closed) => Some(closed.clone()),
            KeyringStatus::Open(_) | KeyringStatus::Unchecked => None,
        }
    }

    fn refusal(&self) -> Result<(), ClosedKeyring> {
        self.closed().map_or(Ok(()), Err)
    }

    fn switch_to(&self, state: State) {
        let status = state.status();
        tracing::info!("demo: {status}");
        self.status.send_replace(status);
    }

    fn answer_prompt(&self, accept: bool) -> bool {
        if !*self.prompting.borrow() {
            return false;
        }
        if accept {
            self.switch_to(State::Open);
        } else {
            tracing::info!("demo: the keyring's prompt was dismissed");
        }
        self.prompting.send_if_modified(mem::take)
    }

    fn open_prompt(&self, closed: &ClosedKeyring) {
        let opens = self
            .prompting
            .send_if_modified(|open| !mem::replace(open, true));
        if !opens {
            tracing::info!("demo: {closed}, and its prompt is already open");
            return;
        }
        tracing::info!("demo: {closed}, so its prompt opens");
        let accept = match scenario().answers {
            Answers::Accepts => true,
            Answers::Dismisses => false,
            Answers::OnCue => return,
        };
        tokio::spawn(async move {
            sleep(PROMPT_ANSWERED_AFTER).await;
            KEYRING.answer_prompt(accept);
        });
    }

    async fn prompt_ends(&self) {
        let mut prompting = self.prompting.subscribe();
        let mut status = self.status.subscribe();
        tokio::select! {
            _ = prompting.wait_for(|open| !open) => {}
            _ = status.wait_for(KeyringStatus::is_open) => {}
        }
    }
}

#[async_trait]
impl KeyringPort for DemoKeyring {
    fn status(&self) -> watch::Receiver<KeyringStatus> {
        self.status.subscribe()
    }

    fn tells_status(&self) -> bool {
        true
    }

    fn last_keeper(&self) -> Option<KeyringService> {
        let scenario = scenario();
        scenario.kept_elsewhere.or(scenario.service)
    }

    async fn check(&self) -> Result<(), ClosedKeyring> {
        self.refusal()
    }

    async fn open(&self) -> Result<(), ClosedKeyring> {
        let Some(closed) = self.closed() else {
            return Ok(());
        };
        if !closed.can_be_asked() {
            return Err(closed);
        }
        self.open_prompt(&closed);
        self.prompt_ends().await;
        self.refusal()
    }

    async fn open_manager(&self) {
        let name = manager_of(scenario().service);
        tracing::info!("demo: {name} would open");
    }
}
