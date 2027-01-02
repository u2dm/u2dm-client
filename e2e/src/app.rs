mod artifacts;
mod caret;
mod golden;
mod ui;
mod waits;

use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::Duration;

use serde::de::DeserializeOwned;
use u2dm_probe::command::ProbeCommand;
use u2dm_probe::journal::{Page, Record};
use u2dm_probe::reply::{Accepted, Health, Refusal};
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::view::ViewDto;

use crate::demo::Demo;
use crate::failure::Failure;
use crate::inspector::Inspector;
use crate::launch::{self, Launched};
use crate::probe::{CONFLICT, Probe, ProbeError};
use crate::run_dir;
use crate::slots::{self, Slot};

const PATIENCE: Duration = Duration::from_secs(45);
const JOURNAL_PAGE: usize = 100_000;
const JOURNAL_TAIL: usize = 12;

pub struct App {
    child: Child,
    probe: Probe,
    inspector: Inspector,
    probe_port: u16,
    mcp_port: u16,
    dir: PathBuf,
    _slot: Slot,
}

impl App {
    pub fn launch(demo: Demo) -> Result<Self, Failure> {
        let slot = slots::take()?;
        let dir = run_dir::fresh()?;
        let Launched {
            mut child,
            probe_port,
            mcp_port,
        } = launch::start(demo, &dir)?;
        let probe = Probe::new(probe_port, PATIENCE);
        if let Err(failure) = launch::wait_up(&mut child, &probe, &dir) {
            drop(child.kill());
            drop(child.wait());
            return Err(failure);
        }
        Ok(Self {
            child,
            probe,
            inspector: Inspector::new(mcp_port, PATIENCE),
            probe_port,
            mcp_port,
            dir,
            _slot: slot,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn op(&self, op: ProbeCommand) -> Result<String, Failure> {
        let asked = format!("{op:?}");
        let answer = self
            .probe
            .command(op)
            .map_err(|e| self.failure(format!("{asked}: {e}")))?;
        match serde_json::from_str::<Accepted>(&answer.body) {
            Ok(accepted) if accepted.accepted => Ok(accepted.command),
            _ => Err(self.failure(format!(
                "the probe did not take {asked}: {} {}",
                answer.status, answer.body
            ))),
        }
    }

    pub fn refused(&self, op: ProbeCommand) -> Result<String, Failure> {
        let asked = format!("{op:?}");
        let answer = self
            .probe
            .command(op)
            .map_err(|e| self.failure(format!("{asked}: {e}")))?;
        match serde_json::from_str::<Refusal>(&answer.body) {
            Ok(refusal) if answer.status == CONFLICT => Ok(refusal.error),
            _ => Err(self.failure(format!(
                "the probe was to refuse {asked} with {CONFLICT}, and answered {} {}",
                answer.status, answer.body
            ))),
        }
    }

    pub fn view(&self) -> Result<ViewDto, Failure> {
        self.probe
            .state(None)
            .map(|reply| reply.view)
            .map_err(|e| self.failure(e.to_string()))
    }

    pub fn health(&self) -> Result<Health, Failure> {
        self.read("/health")
    }

    pub fn timeline(&self) -> Result<TimelineDump, Failure> {
        self.read("/timeline")
    }

    pub fn journal(&self) -> Result<Vec<Record>, Failure> {
        self.read::<Page>(&format!("/journal?since=0&limit={JOURNAL_PAGE}"))
            .map(|page| page.records)
    }

    pub fn select_room(&self, room: &str) -> Result<(), Failure> {
        self.until(&format!("{room} in the room list"), |view| {
            view.directory
                .rooms
                .iter()
                .any(|listed| listed.id == room)
                .then_some(())
        })?;
        self.op(ProbeCommand::SelectRoom {
            room_id: room.to_owned(),
        })?;
        self.until_timeline(&format!("{room} open"), |timeline| {
            (timeline.selected_room_id == room).then_some(())
        })
    }

    pub(crate) fn failure(&self, message: impl Into<String>) -> Failure {
        Failure::new(message)
            .with(self.journal_tail())
            .with(launch::log_tail(&self.dir))
            .with(format!("run directory: {}", self.dir.display()))
    }

    fn read<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        self.probe
            .json(path)
            .map_err(|e: ProbeError| self.failure(format!("GET {path}: {e}")))
    }

    fn journal_tail(&self) -> String {
        let path = format!("/journal?since=0&limit={JOURNAL_PAGE}");
        let Ok(page) = self.probe.json::<Page>(&path) else {
            return String::new();
        };
        let lines: Vec<String> = page
            .records
            .iter()
            .skip(page.records.len().saturating_sub(JOURNAL_TAIL))
            .map(|record| {
                format!(
                    "  {} {} {}",
                    record.kind,
                    record.room_id.as_deref().unwrap_or(""),
                    record.detail.as_deref().unwrap_or("")
                )
            })
            .collect();
        format!("the journal ends:\n{}", lines.join("\n"))
    }
}
