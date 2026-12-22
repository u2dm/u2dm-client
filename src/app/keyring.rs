use std::sync::Arc;

use tokio::sync::watch;

use super::event::{AppEvent, KeyringEvent};
use super::input::EventSender;
use super::lifecycle::KeyringWait;
use super::task_group::TaskGroup;
use crate::commands::view::KeyringView;
use crate::domain::keyring::KeyringStatus;
use crate::ports::keyring::KeyringPort;
use crate::ports::output::AppOutputPort;

pub(super) struct Keyring {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    port: Arc<dyn KeyringPort>,
    status: watch::Receiver<KeyringStatus>,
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
        let mut controller = Self {
            output,
            events,
            port,
            status,
            tasks: TaskGroup::new("keyring"),
            shown: KeyringView::default(),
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

    pub(super) fn view(&self) -> KeyringView {
        self.shown.clone()
    }

    pub(super) fn ends(&self, wait: KeyringWait) -> bool {
        wait.is_over(&self.status.borrow())
    }

    pub(super) fn refresh(&mut self) {
        self.show(|_| {});
    }

    pub(super) fn begin_wait(&mut self, wait: KeyringWait) {
        let kept_by = match wait {
            KeyringWait::ForSession => self.port.last_keeper(),
            KeyringWait::ForLogin => None,
        };
        self.show(|view| view.kept_by = kept_by);
    }

    pub(super) fn ask(&mut self) {
        if self.shown.asking {
            return;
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

    fn show(&mut self, change: impl FnOnce(&mut KeyringView)) {
        let mut view = KeyringView {
            status: self.status.borrow().clone(),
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
        self.tasks.shutdown().await;
    }
}
