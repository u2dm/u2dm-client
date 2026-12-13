use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::catalog::{Flag, Scenarios, scenario_from_env};
use crate::adapters::tray;
use crate::ports::tray::{TrayAction, TrayActivation, TrayLook, TrayPort, TraySink};

const ENV_VAR: &str = "U2DM_DEMO_TRAY";
const SHAPING: &str = "demo mode: standing in for the system tray";

pub const CATALOG: Scenarios = Scenarios {
    env: ENV_VAR,
    summary: "stands in for the system tray: logs the icon U2DM keeps there while it runs instead of showing it",
    combinable: true,
    flags: &[Flag {
        value: "desktop",
        effect: "also shows the icon in the real system tray over D-Bus",
        note: "for a person watching; scripted runs leave it off",
    }],
    notes: &["the probe's click_tray uses the icon while it shows"],
};

#[derive(Clone, Copy, Default)]
struct Scenario {
    desktop: bool,
}

fn scenario() -> Scenario {
    static SCENARIO: OnceLock<Scenario> = OnceLock::new();
    *SCENARIO.get_or_init(|| scenario_from_env(ENV_VAR, apply, SHAPING))
}

fn apply(scenario: &mut Scenario, flag: &str) {
    match flag {
        "desktop" => scenario.desktop = true,
        other => tracing::warn!("unknown {ENV_VAR} flag: {other}"),
    }
}

struct DemoTray {
    sink: Mutex<Option<TraySink>>,
    shown: AtomicBool,
    desktop: Option<Arc<dyn TrayPort>>,
}

static TRAY: OnceLock<Arc<DemoTray>> = OnceLock::new();

pub fn port() -> Arc<dyn TrayPort> {
    let tray = TRAY.get_or_init(|| {
        Arc::new(DemoTray {
            sink: Mutex::new(None),
            shown: AtomicBool::new(false),
            desktop: scenario().desktop.then(tray::desktop),
        })
    });
    Arc::clone(tray) as Arc<dyn TrayPort>
}

pub fn click(action: TrayAction, token: Option<String>) -> bool {
    let Some(tray) = TRAY.get() else {
        return false;
    };
    let sink = tray.sink.lock().ok().and_then(|sink| sink.clone());
    let Some(sink) = sink.filter(|_| tray.shown.load(Ordering::Acquire)) else {
        return false;
    };
    tracing::debug!(?action, "demo: the tray icon is used");
    sink(TrayActivation { action, token });
    true
}

impl TrayPort for DemoTray {
    fn on_activation(&self, sink: TraySink) {
        if let Some(desktop) = &self.desktop {
            desktop.on_activation(Arc::clone(&sink));
        }
        if let Ok(mut held) = self.sink.lock() {
            *held = Some(sink);
        }
    }

    fn show(&self, look: TrayLook) {
        tracing::info!(
            status = ?look.status,
            tooltip = look.tooltip,
            open = look.open_label,
            quit = look.quit_label,
            "demo: the tray icon shows"
        );
        self.shown.store(true, Ordering::Release);
        if let Some(desktop) = &self.desktop {
            desktop.show(look);
        }
    }

    fn hide(&self) {
        tracing::info!("demo: the tray icon goes");
        self.shown.store(false, Ordering::Release);
        if let Some(desktop) = &self.desktop {
            desktop.hide();
        }
    }
}
