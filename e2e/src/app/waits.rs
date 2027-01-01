use std::time::{Duration, Instant};
use std::{fs, thread};

use serde_json::Value;
use u2dm_probe::journal::Record;
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::view::ViewDto;

use crate::app::App;
use crate::element::Element;
use crate::failure::Failure;
use crate::launch;
use crate::scroll::Scroll;
use crate::zoom::Area;

const WAIT: Duration = Duration::from_secs(20);
const LONGEST_POLL: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);
const LOG: &str = "app.log";
const HANDLED_COMMAND: &str = "handling command";

fn names_command(fields: &Value, command: &str) -> bool {
    fields
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|handled| handled.starts_with(command))
}

impl App {
    pub fn until<T>(
        &self,
        what: &str,
        found: impl FnMut(&ViewDto) -> Option<T>,
    ) -> Result<T, Failure> {
        self.until_within(what, WAIT, found)
    }

    pub fn until_within<T>(
        &self,
        what: &str,
        budget: Duration,
        mut found: impl FnMut(&ViewDto) -> Option<T>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + budget;
        let mut reply = self
            .probe
            .state(None)
            .map_err(|e| self.failure(format!("waiting for {what}: {e}")))?;
        loop {
            if let Some(value) = found(&reply.view) {
                return Ok(value);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(self.timed_out(what, budget));
            }
            reply = self
                .probe
                .state(Some((reply.seq, left.min(LONGEST_POLL))))
                .map_err(|e| self.failure(format!("waiting for {what}: {e}")))?;
        }
    }

    pub fn until_timeline<T>(
        &self,
        what: &str,
        mut found: impl FnMut(&TimelineDump) -> Option<T>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + WAIT;
        let mut last_error = String::new();
        loop {
            match self.probe.json::<TimelineDump>("/timeline") {
                Ok(timeline) => {
                    if let Some(value) = found(&timeline) {
                        return Ok(value);
                    }
                }
                Err(e) => last_error = e.to_string(),
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT).with(last_error));
            }
            thread::sleep(POLL);
        }
    }

    pub fn until_scroll<T>(
        &self,
        what: &str,
        mut found: impl FnMut(&Scroll) -> Option<T>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            let scroll = self.scroll()?;
            if let Some(value) = found(&scroll) {
                return Ok(value);
            }
            if Instant::now() > deadline {
                return Err(self
                    .timed_out(what, WAIT)
                    .with(format!("the scroller ends at {scroll:?}")));
            }
            thread::sleep(POLL);
        }
    }

    pub fn until_shown(&self, type_name: &str) -> Result<Vec<Element>, Failure> {
        self.until_inspected(&format!("a shown {type_name}"), |app| {
            Ok(shown(app.elements(type_name)?))
        })
    }

    pub fn until_labelled(&self, label: &str) -> Result<Vec<Element>, Failure> {
        self.until_inspected(&format!("something labelled {label:?} shown"), |app| {
            Ok(shown(app.labelled(label)?))
        })
    }

    pub fn until_inspected<T>(
        &self,
        what: &str,
        mut found: impl FnMut(&Self) -> Result<Option<T>, Failure>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(value) = found(self)? {
                return Ok(value);
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT));
            }
            thread::sleep(POLL);
        }
    }

    pub fn until_placed(&self, id: &str, wanted: &Area) -> Result<(), Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            let placed = Area::of(&self.by_id(id)?);
            if placed.near(wanted) {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(self
                    .timed_out(&format!("{id} at {wanted:?}"), WAIT)
                    .with(format!("it stays at {placed:?}")));
            }
            thread::sleep(POLL);
        }
    }

    pub fn readings_until(
        &self,
        what: &str,
        element: &Element,
        mut done: impl FnMut(&Element) -> bool,
    ) -> Result<Vec<Element>, Failure> {
        let deadline = Instant::now() + WAIT;
        let mut readings = Vec::new();
        loop {
            let reading = self.reread(element)?;
            let finished = done(&reading);
            readings.push(reading);
            if finished {
                return Ok(readings);
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT));
            }
        }
    }

    pub fn until_journal<T>(
        &self,
        what: &str,
        mut found: impl FnMut(&[Record]) -> Option<T>,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            let records = self.journal()?;
            if let Some(value) = found(&records) {
                return Ok(value);
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT));
            }
            thread::sleep(POLL);
        }
    }

    pub fn until_logged(&self, what: &str, needle: &str) -> Result<Value, Failure> {
        self.until_logged_where(what, needle, |_| true)
    }

    pub fn until_logged_where(
        &self,
        what: &str,
        needle: &str,
        mut matches: impl FnMut(&Value) -> bool,
    ) -> Result<Value, Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            let text = fs::read_to_string(self.dir.join(LOG)).unwrap_or_default();
            let found = text.lines().map(launch::log_fields).find(|fields| {
                fields
                    .get("message")
                    .and_then(Value::as_str)
                    .is_some_and(|message| message.contains(needle))
                    && matches(fields)
            });
            if let Some(fields) = found {
                return Ok(fields);
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT));
            }
            thread::sleep(POLL);
        }
    }

    pub fn until_logged_times(
        &self,
        what: &str,
        needle: &str,
        times: usize,
    ) -> Result<(), Failure> {
        self.until_counted(what, times, || self.logged_times(needle))
    }

    fn until_counted(
        &self,
        what: &str,
        times: usize,
        counted: impl Fn() -> usize,
    ) -> Result<(), Failure> {
        let deadline = Instant::now() + WAIT;
        loop {
            if counted() >= times {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(self.timed_out(what, WAIT));
            }
            thread::sleep(POLL);
        }
    }

    pub fn logged_fields(&self, needle: &str) -> Vec<Value> {
        fs::read_to_string(self.dir.join(LOG))
            .unwrap_or_default()
            .lines()
            .map(launch::log_fields)
            .filter(|fields| {
                fields
                    .get("message")
                    .and_then(Value::as_str)
                    .is_some_and(|message| message.contains(needle))
            })
            .collect()
    }

    pub fn logged(&self, needle: &str) -> bool {
        self.logged_times(needle) > 0
    }

    pub fn logged_times(&self, needle: &str) -> usize {
        fs::read_to_string(self.dir.join(LOG))
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                launch::log_message(line)
                    .unwrap_or_else(|| (*line).to_owned())
                    .contains(needle)
            })
            .count()
    }

    pub fn until_handled(&self, what: &str, command: &str) -> Result<(), Failure> {
        self.until_logged_where(what, HANDLED_COMMAND, |fields| {
            names_command(fields, command)
        })
        .map(drop)
    }

    pub fn until_handled_times(
        &self,
        what: &str,
        command: &str,
        times: usize,
    ) -> Result<(), Failure> {
        self.until_counted(what, times, || self.handled_times(command))
    }

    pub fn handled_times(&self, command: &str) -> usize {
        fs::read_to_string(self.dir.join(LOG))
            .unwrap_or_default()
            .lines()
            .map(launch::log_fields)
            .filter(|fields| {
                fields.get("message").and_then(Value::as_str) == Some(HANDLED_COMMAND)
                    && names_command(fields, command)
            })
            .count()
    }

    fn timed_out(&self, what: &str, budget: Duration) -> Failure {
        self.failure(format!(
            "waited {}s for {what}; the app's last state is kept beside its log",
            budget.as_secs()
        ))
    }
}

fn shown(elements: Vec<Element>) -> Option<Vec<Element>> {
    let shown: Vec<Element> = elements.into_iter().filter(Element::shown).collect();
    (!shown.is_empty()).then_some(shown)
}
