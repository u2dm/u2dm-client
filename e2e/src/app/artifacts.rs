use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use serde_json::Value;

use crate::app::App;
use crate::failure;
use crate::inspector::Inspector;
use crate::probe::Probe;
use crate::run_dir::{self, Held};

pub(crate) const HOLD_VAR: &str = "U2DM_E2E_HOLD";
const BRIEF: Duration = Duration::from_secs(5);
const QUIT_WAIT: Duration = Duration::from_secs(5);
const QUIT_POLL: Duration = Duration::from_millis(50);
const JOURNAL_PAGE: usize = 100_000;

impl Drop for App {
    fn drop(&mut self) {
        let probe = Probe::new(self.probe_port, BRIEF);
        let inspector = Inspector::new(self.mcp_port, BRIEF);
        self.keep_artifacts(&probe, &inspector);
        if env::var_os(HOLD_VAR).is_some() {
            self.hold();
            return;
        }
        self.ask_to_quit();
        let deadline = Instant::now() + QUIT_WAIT;
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            thread::sleep(QUIT_POLL);
        }
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

impl App {
    fn keep_artifacts(&self, probe: &Probe, inspector: &Inspector) {
        let pretty = |text: String| {
            serde_json::from_str::<Value>(&text)
                .and_then(|value| serde_json::to_string_pretty(&value))
                .unwrap_or(text)
        };
        let keep = |file: &str, path: &str| {
            if let Ok(text) = probe.text(path) {
                drop(fs::write(self.dir.join(file), pretty(text)));
            }
        };
        keep("state.json", "/state");
        keep("timeline.json", "/timeline");
        keep(
            "journal.json",
            &format!("/journal?since=0&limit={JOURNAL_PAGE}"),
        );
        let window = inspector
            .windows()
            .ok()
            .and_then(|windows| windows.into_iter().next());
        if let Some(png) = window.and_then(|window| inspector.screenshot(&window).ok()) {
            let name = if failure::raised_in_this_test() {
                "failure.png"
            } else {
                "last.png"
            };
            drop(fs::write(self.dir.join(name), png));
        }
    }

    fn ask_to_quit(&self) {
        drop(
            Command::new("kill")
                .args(["-TERM", &self.child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        );
    }

    fn hold(&self) {
        let held = Held {
            pid: self.child.id(),
            probe_port: self.probe_port,
            mcp_port: self.mcp_port,
        };
        let note = match run_dir::hold(&self.dir, &held) {
            Ok(()) => format!(
                "held {}: pid {}; drive it with U2DM_PROBE_PORT={} SLINT_MCP_PORT={} \
                 scripts/u2dm-drive; stop it with `kill {}`\n",
                self.dir.display(),
                held.pid,
                held.probe_port,
                held.mcp_port,
                held.pid
            ),
            Err(e) => format!(
                "could not record the held app in {}: {e}\n",
                self.dir.display()
            ),
        };
        drop(io::stderr().write_all(note.as_bytes()));
    }
}
