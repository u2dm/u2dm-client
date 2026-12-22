use std::mem;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::sleep;

use super::event::{AppEvent, KeyringEvent};
use super::input::EventSender;
use super::lifecycle::KeyringWait;
use super::task_group::TaskGroup;
use crate::commands::view::{KeyringReminder, KeyringView};
use crate::domain::keyring::{KeyringService, KeyringStatus};
use crate::ports::keyring::KeyringPort;
use crate::ports::output::AppOutputPort;

const REMIND_AFTER: Duration = Duration::from_secs(10);

pub(super) struct Keyring {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    port: Arc<dyn KeyringPort>,
    status: watch::Receiver<KeyringStatus>,
    wait: Option<KeyringWait>,
    quiet: bool,
    reminder: KeyringReminder,
    reminders: TaskGroup,
    tasks: TaskGroup,
    shown: KeyringView,
}

impl Keyring {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        port: Arc<dyn KeyringPort>,
    ) -> Self {
        let status = port.status();
        let shown = KeyringView {
            tells_status: port.tells_status(),
            ..KeyringView::default()
        };
        let mut controller = Self {
            output,
            events,
            port,
            status,
            wait: None,
            quiet: false,
            reminder: KeyringReminder::None,
            reminders: TaskGroup::new("keyring reminders"),
            tasks: TaskGroup::new("keyring"),
            shown,
        };
        controller.follow_status();
        controller.refresh();
        controller
    }

    fn follow_status(&mut self) {
        let mut status = self.status.clone();
        self.tasks.spawn_follow(
            &self.events,
            1,
            move |changes| async move {
                while status.changed().await.is_ok() && changes.send(()).await.is_ok() {}
            },
            |()| AppEvent::Keyring(KeyringEvent::StatusChanged),
        );
    }

    pub(super) fn close_with_session(&mut self) -> KeyringView {
        self.shown.unsaved = false;
        self.shown.clone()
    }

    pub(super) const fn has_unsaved_session(&self) -> bool {
        self.shown.unsaved
    }

    pub(super) fn ends(&self, wait: KeyringWait) -> bool {
        wait.is_over(&self.status.borrow())
    }

    pub(super) fn refresh(&mut self) {
        self.show(|_| {});
    }

    pub(super) const fn begin_quiet(&mut self) {
        self.quiet = true;
    }

    pub(super) const fn end_quiet(&mut self) {
        self.quiet = false;
    }

    pub(super) const fn is_quiet(&self) -> bool {
        self.quiet
    }

    pub(super) fn begin_wait(&mut self, wait: KeyringWait) {
        self.wait = Some(wait);
        if wait == KeyringWait::ForSession {
            if self.quiet {
                self.remind_if_it_stays_closed();
            } else {
                self.reminder = KeyringReminder::Icon;
            }
        }
        self.refresh();
    }

    pub(super) fn end_wait(&mut self) {
        self.wait = None;
        self.reminders.cancel_and_detach();
        self.reminder = KeyringReminder::None;
    }

    fn remind_if_it_stays_closed(&mut self) {
        let port = Arc::clone(&self.port);
        self.reminders.spawn_reporting(&self.events, async move {
            sleep(REMIND_AFTER).await;
            let closed = port.check().await.is_err();
            closed.then_some(AppEvent::Keyring(KeyringEvent::Overdue))
        });
    }

    pub(super) fn overdue(&mut self) {
        if self.quiet && self.wait.is_some() {
            self.reminder = KeyringReminder::IconAndNotice;
            self.refresh();
        }
    }

    pub(super) fn window_opened(&mut self) {
        let was_quiet = mem::take(&mut self.quiet);
        if !was_quiet || self.wait != Some(KeyringWait::ForSession) {
            return;
        }
        self.reminders.cancel_and_detach();
        self.reminder = KeyringReminder::Icon;
        self.refresh();
        if self.waits_for_unlock() {
            self.ask();
        }
    }

    fn waits_for_unlock(&self) -> bool {
        matches!(&*self.status.borrow(), KeyringStatus::Closed(closed) if closed.waits_for_unlock())
    }

    pub(super) fn session_waits(&mut self) {
        self.show(|view| view.unsaved = true);
    }

    pub(super) fn session_saved(&mut self) {
        self.show(|view| view.unsaved = false);
    }

    pub(super) fn ask(&mut self) {
        if self.shown.asking {
            return;
        }
        if self.reminder == KeyringReminder::IconAndNotice {
            self.reminder = KeyringReminder::Icon;
        }
        self.show(|view| view.asking = true);
        let port = Arc::clone(&self.port);
        self.tasks.spawn_reporting(&self.events, async move {
            if let Err(closed) = port.open().await {
                tracing::info!("{closed} after U2DM asked for it");
            }
            AppEvent::Keyring(KeyringEvent::Answered)
        });
    }

    pub(super) fn answered(&mut self) {
        self.show(|view| view.asking = false);
    }

    pub(super) fn open_manager(&mut self) {
        let port = Arc::clone(&self.port);
        self.tasks.spawn(async move { port.open_manager().await });
    }

    fn kept_by(&self) -> Option<KeyringService> {
        match self.wait {
            Some(KeyringWait::ForLogin) => None,
            Some(KeyringWait::ForSession) | None => self.port.last_keeper(),
        }
    }

    fn show(&mut self, change: impl FnOnce(&mut KeyringView)) {
        let mut view = KeyringView {
            status: self.status.borrow().clone(),
            kept_by: self.kept_by(),
            reminder: self.reminder,
            ..self.shown.clone()
        };
        change(&mut view);
        if self.shown == view {
            return;
        }
        self.shown = view.clone();
        self.output
            .publish(Box::new(move |state| state.keyring = view));
    }

    pub(super) async fn shutdown(&mut self) {
        self.reminders.shutdown().await;
        self.tasks.shutdown().await;
    }
}
