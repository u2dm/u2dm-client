use super::AppService;
use crate::app::event::KeyringEvent;
use crate::app::lifecycle::KeyringWait;
use crate::app::show_toast;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{AppViewState, SettingsPage, Toast};
use crate::domain::keyring::{ClosedKeyring, WhyClosed};

fn not_saved(closed: Option<&ClosedKeyring>) -> UserMessage {
    let Some(closed) = closed else {
        return UserMessage::new(UserMessageKind::SessionSaveFailed);
    };
    let service = closed.keeper.service;
    match closed.why {
        WhyClosed::Locked => UserMessage::naming(UserMessageKind::KeyringLockedAtSave, service),
        WhyClosed::AccessNeeded => {
            UserMessage::naming(UserMessageKind::KeyringAccessNeededAtSave, service)
        }
        WhyClosed::Missing | WhyClosed::NoDefault | WhyClosed::Unreadable(_) => {
            UserMessage::new(UserMessageKind::KeyringUnusableAtSave)
        }
    }
}

const fn says_not_saved(kind: UserMessageKind) -> bool {
    matches!(
        kind,
        UserMessageKind::KeyringLockedAtSave
            | UserMessageKind::KeyringAccessNeededAtSave
            | UserMessageKind::KeyringUnusableAtSave
            | UserMessageKind::SessionSaveFailed
    )
}

fn withdraw_not_saved(view: &mut AppViewState) {
    if matches!(&view.toast, Toast::Error(message) if says_not_saved(message.kind)) {
        view.toast = Toast::None;
    }
}

impl AppService {
    pub(super) fn restore_aloud(&mut self) {
        self.keyring.end_quiet();
        self.restore_session();
    }

    pub(super) fn restore_quietly(&mut self) {
        self.keyring.begin_quiet();
        self.restore_session();
    }

    fn restore_session(&mut self) {
        self.keyring.end_wait();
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
            KeyringEvent::Overdue => self.keyring.overdue(),
        }
    }

    pub(super) fn settle_closed_keyring(&mut self, wait: KeyringWait, asks: bool) {
        if !self.lifecycle.await_keyring(wait) {
            tracing::debug!("a closed keyring for a superseded restore, dropping");
            return;
        }
        if self.keyring.ends(wait) {
            self.restore_session();
            return;
        }
        self.keyring.begin_wait(wait);
        if asks && !self.keyring.is_quiet() {
            self.keyring.ask();
        }
        self.session.show_awaiting_keyring();
    }

    pub(super) fn settle_unsaved_session(&mut self, session: u64, closed: Option<&ClosedKeyring>) {
        if !self.lifecycle.runs(session) {
            tracing::debug!("a save that waits for a session that no longer runs, dropping");
            return;
        }
        self.keyring.session_waits();
        if !self.settings.shows(SettingsPage::Privacy) {
            show_toast(self.output.as_ref(), Toast::Error(not_saved(closed)));
        }
    }

    pub(super) fn leave_unsaved_session_to_settings(&self) {
        if self.keyring.has_unsaved_session() && self.settings.shows(SettingsPage::Privacy) {
            self.output.publish(Box::new(withdraw_not_saved));
        }
    }

    pub(super) fn settle_saved_session(&mut self, session: u64) {
        if !self.lifecycle.runs(session) {
            tracing::debug!("a late save for a session that no longer runs, dropping");
            return;
        }
        self.keyring.session_saved();
        self.output.publish(Box::new(withdraw_not_saved));
    }
}
