use tokio_util::sync::CancellationToken;

use super::tasks::SessionTasks;
use crate::app::event::SessionEvent;
use crate::app::lifecycle::{KeyringWait, RestoreTrigger};
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::LoginActivity;
use crate::domain::keyring::{ClosedKeyring, KeyringTrouble, WhyClosed};
use crate::error::AppError;

fn closed_at_login(closed: &ClosedKeyring) -> UserMessage {
    let service = closed.keeper.service;
    match closed.why {
        WhyClosed::Locked => UserMessage::naming(UserMessageKind::KeyringLockedAtLogin, service),
        WhyClosed::AccessNeeded => {
            UserMessage::naming(UserMessageKind::KeyringAccessNeededAtLogin, service)
        }
        WhyClosed::Missing | WhyClosed::NoDefault | WhyClosed::Unreadable(_) => {
            UserMessage::from(closed)
        }
    }
}

pub(super) fn unreadable_notice(cause: &AppError) -> UserMessage {
    match cause.keyring_trouble() {
        Some(KeyringTrouble::Closed(closed)) => UserMessage::from(closed),
        Some(KeyringTrouble::Failed(reason)) => {
            UserMessage::about(UserMessageKind::KeyringUnreadable, reason)
        }
        None => UserMessage::about(UserMessageKind::KeyringUnreadable, cause),
    }
}

pub(super) fn not_saved_notice(cause: &AppError) -> Option<UserMessage> {
    Some(match cause.keyring_trouble()? {
        KeyringTrouble::Closed(closed) => closed_at_login(closed),
        KeyringTrouble::Failed(reason) => {
            UserMessage::about(UserMessageKind::SessionNotStored, reason)
        }
    })
}

impl SessionTasks {
    pub(super) fn key_missing_notice(&self) -> UserMessage {
        let running = self.keyring.status().borrow().service();
        match self.keyring.last_keeper() {
            Some(keeper) if Some(keeper) != running => {
                UserMessage::about(UserMessageKind::StoreKeyElsewhere, &keeper.name())
            }
            _ => UserMessage::naming(UserMessageKind::StoreKeyMissing, running),
        }
    }

    pub(super) async fn finds_keyring_open(&self, trigger: RestoreTrigger) -> bool {
        let Err(closed) = self.keyring.check().await else {
            return true;
        };
        let asks = match trigger {
            RestoreTrigger::Start => closed.waits_for_unlock(),
            RestoreTrigger::Retry => closed.can_be_asked(),
            RestoreTrigger::KeyringChange => false,
        };
        self.report_closed_keyring(&closed, asks).await;
        false
    }

    async fn report_closed_keyring(&self, closed: &ClosedKeyring, asks: bool) {
        let wait = if self.auth.keeps_account_data().await {
            tracing::warn!("{closed}, so the saved session waits");
            KeyringWait::ForSession
        } else if closed.waits_for_unlock() {
            tracing::info!("{closed}, and no account has data here, showing login");
            self.send(SessionEvent::RestoreFailed(Vec::new()));
            return;
        } else {
            tracing::warn!("{closed}, so signing in waits");
            KeyringWait::ForLogin
        };
        self.send(SessionEvent::KeyringClosed { wait, asks });
    }

    pub(super) async fn report_unread_entry(&self, cause: &AppError) {
        if let Some(KeyringTrouble::Closed(closed)) = cause.keyring_trouble() {
            self.report_closed_keyring(closed, false).await;
            return;
        }
        tracing::warn!("the saved session cannot be read, preserving local data: {cause}");
        self.send(SessionEvent::RestorePaused(unreadable_notice(cause)));
    }

    pub(super) async fn open_for_sign_in(
        &self,
        attempt: u64,
        next: LoginActivity,
        cancel: &CancellationToken,
    ) -> Result<(), ClosedKeyring> {
        let activity = |activity| self.send(SessionEvent::AuthActivity { attempt, activity });
        let waiting = || activity(LoginActivity::OpeningKeyring);
        let opened = self
            .open_keyring(ClosedKeyring::can_be_asked, waiting, cancel)
            .await;
        activity(next);
        opened
    }

    pub(super) async fn open_for_erasure(
        &self,
        session: u64,
        next: LoginActivity,
        quit: &CancellationToken,
    ) {
        let activity = |activity| self.send(SessionEvent::EndingActivity { session, activity });
        let waiting = || activity(LoginActivity::OpeningKeyring);
        let opened = self
            .open_keyring(ClosedKeyring::waits_for_unlock, waiting, quit)
            .await;
        if let Err(closed) = opened {
            tracing::warn!("the keyring's entries cannot be erased: {closed}");
        }
        activity(next);
    }

    async fn open_keyring(
        &self,
        may_ask: impl FnOnce(&ClosedKeyring) -> bool + Send,
        waiting: impl FnOnce() + Send,
        abandoned: &CancellationToken,
    ) -> Result<(), ClosedKeyring> {
        let Err(closed) = self.keyring.check().await else {
            return Ok(());
        };
        if !may_ask(&closed) {
            return Err(closed);
        }
        waiting();
        tokio::select! {
            biased;
            () = abandoned.cancelled() => Err(closed),
            opened = self.keyring.open() => opened,
        }
    }
}
