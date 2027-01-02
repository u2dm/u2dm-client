use std::env;

use serde_json::Value;
use u2dm_probe::catalog::{Catalog, CatalogEntry};

use crate::failure::Failure;

pub(crate) const PACE_VAR: &str = "U2DM_E2E_PACE";
const SUITE_PACE: f64 = 0.5;
const SUITE_CLOCK: &str = "2026-12-19T12:00";
const FRAME_PERIOD_MS: u32 = 40;
const SLOW_ANIMATIONS: (&str, &str) = ("SLINT_SLOW_ANIMATIONS", "10");
const SILENT: &str = "silent";
const IN_BACKGROUND: &str = "--background";
const DEMO_PREFIX: &str = "U2DM_DEMO_";
const OWNED_BY_THE_HARNESS: [&str; 10] = [
    "U2DM_ASSERT_DEMO",
    "U2DM_PROBE_PORT",
    "U2DM_LOG_FORMAT",
    "SLINT_MCP_PORT",
    "SLINT_BACKEND",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flag(&'static str);

impl Flag {
    pub const fn name(self) -> &'static str {
        self.0
    }
}

pub const TIMELINE: Flag = Flag("U2DM_DEMO_TIMELINE");
pub const THREADS: Flag = Flag("U2DM_DEMO_THREADS");
pub const PINNED: Flag = Flag("U2DM_DEMO_PINNED");
pub const REACTIONS: Flag = Flag("U2DM_DEMO_REACTIONS");
pub const POLLS: Flag = Flag("U2DM_DEMO_POLLS");
pub const RECEIPTS: Flag = Flag("U2DM_DEMO_RECEIPTS");
pub const NAMES: Flag = Flag("U2DM_DEMO_NAMES");
pub const SHIELDS: Flag = Flag("U2DM_DEMO_SHIELDS");
pub const RICHTEXT: Flag = Flag("U2DM_DEMO_RICHTEXT");
pub const MSGTYPES: Flag = Flag("U2DM_DEMO_MSGTYPES");
pub const PROFILES: Flag = Flag("U2DM_DEMO_PROFILES");
pub const STICKERS: Flag = Flag("U2DM_DEMO_STICKERS");
pub const ATTACHMENTS: Flag = Flag("U2DM_DEMO_ATTACHMENTS");
pub const AUDIO: Flag = Flag("U2DM_DEMO_AUDIO");
pub const VIDEO: Flag = Flag("U2DM_DEMO_VIDEO");
pub const VIEWER: Flag = Flag("U2DM_DEMO_VIEWER");
pub const SPACE_INDEX: Flag = Flag("U2DM_DEMO_SPACE_INDEX");
pub const INVITES: Flag = Flag("U2DM_DEMO_INVITES");
pub const DEPARTURES: Flag = Flag("U2DM_DEMO_DEPARTURES");
pub const UPGRADES: Flag = Flag("U2DM_DEMO_UPGRADES");
pub const LINKS: Flag = Flag("U2DM_DEMO_LINKS");
pub const CREATE_ROOM: Flag = Flag("U2DM_DEMO_CREATE_ROOM");
pub const INVITE_PEOPLE: Flag = Flag("U2DM_DEMO_INVITE_PEOPLE");
pub const TYPING: Flag = Flag("U2DM_DEMO_TYPING");
pub const PRESENCE: Flag = Flag("U2DM_DEMO_PRESENCE");
pub const CALLS: Flag = Flag("U2DM_DEMO_CALLS");
pub const NOTIFY: Flag = Flag("U2DM_DEMO_NOTIFY");
pub const ROOM_INFO: Flag = Flag("U2DM_DEMO_ROOM_INFO");
pub const ROOM_BANNERS: Flag = Flag("U2DM_DEMO_ROOM_BANNERS");
pub const OUTSIDERS: Flag = Flag("U2DM_DEMO_OUTSIDERS");
pub const ROOM_EDIT: Flag = Flag("U2DM_DEMO_ROOM_EDIT");
pub const USER_INFO: Flag = Flag("U2DM_DEMO_USER_INFO");
pub const PROFILE_BANNERS: Flag = Flag("U2DM_DEMO_PROFILE_BANNERS");
pub const IDENTITY: Flag = Flag("U2DM_DEMO_IDENTITY");
pub const ENCRYPTION: Flag = Flag("U2DM_DEMO_ENCRYPTION");
pub const ACCOUNT: Flag = Flag("U2DM_DEMO_ACCOUNT");
pub const MESSAGE_MENU: Flag = Flag("U2DM_DEMO_MESSAGE_MENU");
pub const POWERS: Flag = Flag("U2DM_DEMO_POWERS");
pub const LOGIN: Flag = Flag("U2DM_DEMO_LOGIN");
pub const LOGOUT: Flag = Flag("U2DM_DEMO_LOGOUT");
pub const KEYRING: Flag = Flag("U2DM_DEMO_KEYRING");
pub const SYNC: Flag = Flag("U2DM_DEMO_SYNC");
pub const MOTION: Flag = Flag("U2DM_DEMO_MOTION");
pub const SETTINGS: Flag = Flag("U2DM_DEMO_SETTINGS");
pub const BACKGROUND: Flag = Flag("U2DM_DEMO_BACKGROUND");
pub const TRAY: Flag = Flag("U2DM_DEMO_TRAY");
pub const VERIFY: Flag = Flag("U2DM_DEMO_VERIFY");
pub const DATA: Flag = Flag("U2DM_DEMO_DATA");
pub const HANDOFF: Flag = Flag("U2DM_DEMO_HANDOFF");
const WINDOW: Flag = Flag("U2DM_DEMO_WINDOW");
const CLOCK: Flag = Flag("U2DM_DEMO_CLOCK");
const PACE: Flag = Flag("U2DM_DEMO_PACE");
const FRAMES: Flag = Flag("U2DM_DEMO_FRAMES");

#[derive(Clone, Debug, Default)]
pub struct Demo {
    flags: Vec<(Flag, String)>,
    window: Option<(u32, u32)>,
    pace: Option<f64>,
    env: Vec<(String, String)>,
    settings: Option<Value>,
    fixture: Option<Value>,
    in_background: bool,
}

impl Demo {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, flag: Flag, values: &str) -> Self {
        match self.flags.iter_mut().find(|(set, _)| *set == flag) {
            Some((_, existing)) => {
                existing.push(',');
                existing.push_str(values);
            }
            None => self.flags.push((flag, values.to_owned())),
        }
        self
    }

    #[must_use]
    pub fn window(mut self, width: u32, height: u32) -> Self {
        self.window = Some((width, height));
        self
    }

    #[must_use]
    pub fn pace(mut self, factor: f64) -> Self {
        self.pace = Some(factor);
        self
    }

    #[must_use]
    pub fn env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_owned(), value.to_owned()));
        self
    }

    #[must_use]
    pub fn slow_motion(self) -> Self {
        let (key, factor) = SLOW_ANIMATIONS;
        self.env(key, factor)
    }

    #[must_use]
    pub fn settings(mut self, stored: Value) -> Self {
        self.settings = Some(stored);
        self
    }

    #[must_use]
    pub fn fixture(mut self, data: Value) -> Self {
        self.fixture = Some(data);
        self
    }

    #[must_use]
    pub fn in_background(mut self) -> Self {
        self.in_background = true;
        self
    }

    pub(crate) fn stored_settings(&self) -> Option<&Value> {
        self.settings.as_ref()
    }

    pub(crate) fn own_fixture(&self) -> Option<&Value> {
        self.fixture.as_ref()
    }

    pub(crate) fn arguments(&self) -> Vec<&'static str> {
        self.in_background
            .then_some(IN_BACKGROUND)
            .into_iter()
            .collect()
    }

    pub(crate) fn into_variables(self) -> Result<Vec<(String, String)>, Failure> {
        let pace = self.chosen_pace()?;
        let mut variables: Vec<(String, String)> = self
            .flags
            .into_iter()
            .map(|(flag, values)| (flag.name().to_owned(), values))
            .collect();
        match variables.iter_mut().find(|(name, _)| name == AUDIO.name()) {
            Some((_, values)) => {
                values.push(',');
                values.push_str(SILENT);
            }
            None => variables.push((AUDIO.name().to_owned(), SILENT.to_owned())),
        }
        if let Some((width, height)) = self.window {
            variables.push((WINDOW.name().to_owned(), format!("{width}x{height}")));
        }
        variables.push((CLOCK.name().to_owned(), SUITE_CLOCK.to_owned()));
        variables.push((PACE.name().to_owned(), pace.to_string()));
        variables.push((FRAMES.name().to_owned(), FRAME_PERIOD_MS.to_string()));
        for (key, value) in self.env {
            if key.starts_with(DEMO_PREFIX) {
                return Err(Failure::new(format!(
                    "set {key} with Demo::with, which checks its values"
                )));
            }
            if OWNED_BY_THE_HARNESS.contains(&key.as_str()) {
                return Err(Failure::new(format!("the harness sets {key} itself")));
            }
            variables.push((key, value));
        }
        Ok(variables)
    }

    pub(crate) fn check(&self, catalog: &Catalog) -> Result<(), Failure> {
        for (flag, values) in &self.flags {
            let Some(entry) = catalog
                .scenarios
                .iter()
                .find(|entry| entry.env == flag.name())
            else {
                return Err(Failure::new(format!(
                    "{} is not a demo variable of this build",
                    flag.name()
                )));
            };
            let given: Vec<&str> = if entry.combinable {
                values.split(',').collect()
            } else {
                vec![values.as_str()]
            };
            if let Some(unknown) = given.iter().find(|value| !takes(entry, value)) {
                let known: Vec<&str> = entry.values.iter().map(|v| v.value.as_str()).collect();
                return Err(Failure::new(format!(
                    "{} has no value {unknown:?}; it takes {}",
                    flag.name(),
                    known.join(", ")
                )));
            }
        }
        Ok(())
    }

    fn chosen_pace(&self) -> Result<f64, Failure> {
        let pace = match (self.pace, env::var(PACE_VAR)) {
            (Some(pace), _) => pace,
            (None, Ok(text)) => text
                .parse::<f64>()
                .map_err(|_| Failure::new(format!("{PACE_VAR} must be a number, not {text:?}")))?,
            (None, Err(_)) => SUITE_PACE,
        };
        if pace > 0.0 && pace <= 1.0 {
            Ok(pace)
        } else {
            Err(Failure::new(format!(
                "a demo pace must be above 0 and at most 1, not {pace}"
            )))
        }
    }
}

fn takes(entry: &CatalogEntry, given: &str) -> bool {
    entry.values.iter().any(|known| {
        known.value == given
            || known.value.split_once('<').is_some_and(|(prefix, _)| {
                given
                    .strip_prefix(prefix)
                    .is_some_and(|rest| !rest.is_empty())
            })
    })
}
