use super::AppService;
use crate::app::event::KeyringEvent;
use crate::app::lifecycle::KeyringWait;

impl AppService {
    pub(super) fn restore_session(&mut self) {
        let trigger = self.lifecycle.begin_restore();
        self.session
            .spawn_restore_session(&mut self.operations, trigger);
    }

    pub(super) fn handle_keyring(&mut self, event: KeyringEvent) {
        if let Some(wait) = self.lifecycle.awaited_keyring()
            && self.keyring.ends(wait)
        {
            self.restore_session();
        }
        match event {
            KeyringEvent::StatusChanged => self.keyring.refresh(),
            KeyringEvent::Answered => self.keyring.answered(),
        }
    }

    pub(super) fn settle_closed_keyring(&mut self, wait: KeyringWait, asks: bool) {
        if !self.lifecycle.await_keyring(wait) {
            tracing::debug!("a closed keyring for a superseded restore, dropping");
            return;
        }
        self.keyring.begin_wait(wait);
        if self.keyring.ends(wait) {
            self.restore_session();
            return;
        }
        if asks {
            self.keyring.ask();
        }
        self.session.show_awaiting_keyring();
    }
}
