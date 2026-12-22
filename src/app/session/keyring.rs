use tokio_util::sync::CancellationToken;

use super::tasks::SessionTasks;
use crate::app::event::SessionEvent;
use crate::app::lifecycle::RestoreTrigger;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::LoginActivity;
use crate::domain::keyring::{ClosedKeyring, KeyringService, KeyringTrouble, WhyClosed};
use crate::error::AppError;

pub(super) fn closed_notice(closed: &ClosedKeyring) -> UserMessage {
    let service = closed.keeper.service;
    match &closed.why {
        WhyClosed::Locked => named(UserMessageKind::KeyringLocked, service),
        WhyClosed::AccessNeeded => named(UserMessageKind::KeyringAccessNeeded, service),
        WhyClosed::Missing => UserMessage::new(UserMessageKind::KeyringMissing),
        WhyClosed::NoDefault if closed.can_be_asked() => {
            UserMessage::new(UserMessageKind::KeyringNoDefault)
        }
        WhyClosed::NoDefault => named(UserMessageKind::KeyringNothingShared, service),
        WhyClosed::Unreadable(reason) => {
            UserMessage::about(UserMessageKind::KeyringUnreadable, reason)
        }
    }
}

fn closed_at_login(closed: &ClosedKeyring) -> UserMessage {
    let service = closed.keeper.service;
    match closed.why {
        WhyClosed::Locked => named(UserMessageKind::KeyringLockedAtLogin, service),
        WhyClosed::AccessNeeded => named(UserMessageKind::KeyringAccessNeededAtLogin, service),
        WhyClosed::Missing | WhyClosed::NoDefault | WhyClosed::Unreadable(_) => {
            closed_notice(closed)
        }
    }
}

fn named(kind: UserMessageKind, service: Option<KeyringService>) -> UserMessage {
    UserMessage::about(kind, &service.map_or("", KeyringService::name))
}

pub(super) fn unreadable_notice(cause: &AppError) -> UserMessage {
    match cause.keyring_trouble() {
        Some(KeyringTrouble::Closed(closed)) => closed_notice(closed),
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
            _ => named(UserMessageKind::StoreKeyMissing, running),
        }
    }

    pub(super) async fn open_for_restore(
        &self,
        trigger: RestoreTrigger,
        keeps_data: bool,
        quit: &CancellationToken,
    ) -> Result<(), ClosedKeyring> {
        let may_ask = |closed: &ClosedKeyring| match trigger {
            RestoreTrigger::Start => keeps_data && closed.waits_for_unlock(),
            RestoreTrigger::Retry => closed.can_be_asked(),
        };
        let waiting = || {
            self.send(SessionEvent::RestoreProgress(LoginActivity::OpeningKeyring));
        };
        self.open_keyring(may_ask, waiting, quit).await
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
