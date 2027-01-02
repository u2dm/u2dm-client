use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use u2dm_probe::catalog::{Catalog, CatalogEntry, CatalogValue};

use super::{
    account, attachments, audio, background, calls, clock, create_room, departures, encryption,
    frames, identity, invite_people, invites, keyring, links, login, logout, message_menu, motion,
    msgtypes, names, notifications, outsiders, pace, pinned, polls, powers, presence,
    profile_banners, profiles, reactions, receipts, richtext, room_banners, room_edit, room_info,
    settings, shields, space_index, stickers, sync, threads, timeline, tray, typing, upgrades,
    user_info, verification, videos, viewer,
};

pub struct Flag {
    pub value: &'static str,
    pub effect: &'static str,
    pub note: &'static str,
}

pub struct Scenarios {
    pub env: &'static str,
    pub summary: &'static str,
    pub combinable: bool,
    pub flags: &'static [Flag],
    pub notes: &'static [&'static str],
}

pub fn all() -> &'static [&'static Scenarios] {
    &[
        &timeline::CATALOG,
        &threads::CATALOG,
        &pinned::CATALOG,
        &reactions::CATALOG,
        &polls::CATALOG,
        &receipts::CATALOG,
        &names::CATALOG,
        &shields::CATALOG,
        &richtext::CATALOG,
        &msgtypes::CATALOG,
        &profiles::CATALOG,
        &stickers::CATALOG,
        &attachments::CATALOG,
        &audio::CATALOG,
        &videos::CATALOG,
        &viewer::CATALOG,
        &space_index::CATALOG,
        &invites::CATALOG,
        &departures::CATALOG,
        &upgrades::CATALOG,
        &links::CATALOG,
        &create_room::CATALOG,
        &invite_people::CATALOG,
        &typing::CATALOG,
        &presence::CATALOG,
        &calls::CATALOG,
        &notifications::CATALOG,
        &room_info::CATALOG,
        &room_banners::CATALOG,
        &room_edit::CATALOG,
        &outsiders::CATALOG,
        &user_info::CATALOG,
        &profile_banners::CATALOG,
        &identity::CATALOG,
        &encryption::CATALOG,
        &account::CATALOG,
        &message_menu::CATALOG,
        &powers::CATALOG,
        &login::CATALOG,
        &logout::CATALOG,
        &keyring::CATALOG,
        &sync::CATALOG,
        &motion::CATALOG,
        &settings::CATALOG,
        &background::CATALOG,
        &tray::CATALOG,
        &verification::CATALOG,
        &WINDOW,
        &DATA,
        &HANDOFF,
        &clock::CATALOG,
        &pace::CATALOG,
        &frames::CATALOG,
    ]
}

const WINDOW: Scenarios = Scenarios {
    env: "U2DM_DEMO_WINDOW",
    summary: "overrides the fixed 860x1000 screenshot window size",
    combinable: false,
    flags: &[Flag {
        value: "<width>x<height>",
        effect: "sizes the window, for example 700x900",
        note: "a tiling compositor ignores this entirely",
    }],
    notes: &["the only way to reach the compact layout without a narrow window"],
};

const DATA: Scenarios = Scenarios {
    env: "U2DM_DEMO_DATA",
    summary: "reads the fixture from another path instead of assets/demo/data.json",
    combinable: false,
    flags: &[Flag {
        value: "<path>",
        effect: "loads that JSON file as the demo fixture",
        note: "images still resolve against assets/demo",
    }],
    notes: &["a malformed fixture names the offending field and starts the app empty"],
};

const HANDOFF: Scenarios = Scenarios {
    env: "U2DM_DEMO_HANDOFF",
    summary: "listens on a socket at this path for links another demo launch hands over",
    combinable: false,
    flags: &[Flag {
        value: "<path>",
        effect: "a second demo launch with the same value hands its link, or nothing, to this one and exits",
        note: "the socket's directory must be private to you (0700)",
    }],
    notes: &[
        "without it a demo run neither listens nor hands over, so it never reaches a real U2DM's socket",
    ],
};

pub fn scenario_from_env<S: Default>(variable: &str, apply: fn(&mut S, &str), shaping: &str) -> S {
    let Ok(raw) = env::var(variable) else {
        return S::default();
    };
    let mut scenario = S::default();
    for flag in raw.split(',').map(str::trim) {
        apply(&mut scenario, flag);
    }
    tracing::info!(flags = raw, "{shaping}");
    scenario
}

pub fn print() -> ExitCode {
    match write_catalog() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("the scenario catalog could not be written: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write_catalog() -> io::Result<()> {
    let body = serde_json::to_vec_pretty(&wire())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut out = io::stdout().lock();
    out.write_all(&body)?;
    out.write_all(b"\n")?;
    out.flush()
}

pub fn wire() -> Catalog {
    Catalog {
        scenarios: all().iter().map(|scenario| entry(scenario)).collect(),
    }
}

fn entry(scenario: &Scenarios) -> CatalogEntry {
    CatalogEntry {
        env: scenario.env.to_owned(),
        summary: scenario.summary.to_owned(),
        combinable: scenario.combinable,
        current: env::var(scenario.env).ok(),
        notes: scenario
            .notes
            .iter()
            .map(|note| (*note).to_owned())
            .collect(),
        values: scenario
            .flags
            .iter()
            .map(|flag| CatalogValue {
                value: flag.value.to_owned(),
                effect: flag.effect.to_owned(),
                note: flag.note.to_owned(),
            })
            .collect(),
    }
}
