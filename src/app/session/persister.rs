use std::mem::{self, Discriminant};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::send;
use crate::app::event::SessionEvent;
use crate::app::input::EventSender;
use crate::domain::auth::Session;
use crate::domain::keyring::{ClosedKeyring, KeyringStatus, KeyringTrouble, WhyClosed};
use crate::error::AppError;
use crate::ports::matrix::SessionPort;
use crate::ports::storage::StoragePort;

const PERSIST_RETRY_FLOOR: Duration = Duration::from_secs(1);

const PERSIST_RETRY_CEILING: Duration = Duration::from_mins(1);

pub(super) struct SessionPersister {
    storage: Arc<dyn StoragePort>,
    keyring: watch::Receiver<KeyringStatus>,
    events: EventSender,
    session: u64,
    saved: Option<Session>,
    retry_in: Duration,
    reported: Option<Cause>,
}

#[derive(Clone, Copy)]
enum Retry {
    After(Duration),
    OnceOpen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cause {
    KeyringClosed(Discriminant<WhyClosed>),
    SaveFailed,
}

struct Unsaved {
    retry: Retry,
    closed: Option<ClosedKeyring>,
}

impl Unsaved {
    fn cause(&self) -> Cause {
        self.closed.as_ref().map_or(Cause::SaveFailed, |closed| {
            Cause::KeyringClosed(mem::discriminant(&closed.why))
        })
    }
}

impl SessionPersister {
    pub(super) fn new(
        storage: Arc<dyn StoragePort>,
        keyring: watch::Receiver<KeyringStatus>,
        events: EventSender,
        session: u64,
        saved: Option<Session>,
    ) -> Self {
        Self {
            storage,
            keyring,
            events,
            session,
            saved,
            retry_in: PERSIST_RETRY_FLOOR,
            reported: None,
        }
    }

    pub(super) async fn run(mut self, mut session_rx: mpsc::UnboundedReceiver<Session>) {
        let mut dirty: Option<Session> = None;
        let mut retry = None;

        loop {
            match self.next_step(&mut session_rx, retry).await {
                PersistStep::Refreshed(session) => dirty = self.unless_saved(session),
                PersistStep::Retry => {}
                PersistStep::Closed => break,
            }
            let Some(session) = dirty.take() else {
                retry = None;
                continue;
            };
            retry = match self.store(&session).await {
                Ok(()) => {
                    self.saved = Some(session);
                    None
                }
                Err(unsaved) => {
                    dirty = Some(session);
                    let retry = unsaved.retry;
                    self.report_each_cause_once(unsaved);
                    Some(retry)
                }
            };
        }

        if let Some(session) = dirty {
            self.flush(&session).await;
        }
    }

    async fn next_step(
        &mut self,
        session_rx: &mut mpsc::UnboundedReceiver<Session>,
        retry: Option<Retry>,
    ) -> PersistStep {
        let Some(retry) = retry else {
            return recv_newest_session(session_rx).await;
        };
        tokio::select! {
            biased;
            step = recv_newest_session(session_rx) => step,
            () = wait_out(retry, &mut self.keyring) => PersistStep::Retry,
        }
    }

    fn unless_saved(&self, session: Session) -> Option<Session> {
        if self.saved.as_ref() == Some(&session) {
            tracing::debug!("the session tokens in hand are already saved");
            return None;
        }
        Some(session)
    }

    async fn store(&mut self, session: &Session) -> Result<(), Unsaved> {
        match self.storage.save_session(session).await {
            Ok(()) => {
                self.report_saved();
                Ok(())
            }
            Err(e) => Err(self.plan_retry(&e)),
        }
    }

    fn report_saved(&mut self) {
        self.retry_in = PERSIST_RETRY_FLOOR;
        if self.reported.take().is_none() {
            tracing::info!("persisted the current session tokens");
            return;
        }
        tracing::info!("persisted the session tokens after earlier failures");
        let session = self.session;
        send(&self.events, SessionEvent::TokensPersisted { session });
    }

    fn plan_retry(&mut self, error: &AppError) -> Unsaved {
        if let Some(KeyringTrouble::Closed(closed)) = error.keyring_trouble() {
            tracing::warn!("{closed}, so the newest session tokens wait until it opens");
            return Unsaved {
                retry: Retry::OnceOpen,
                closed: Some(closed.clone()),
            };
        }
        let retry_in = self.retry_in;
        self.retry_in = retry_in.saturating_mul(2).min(PERSIST_RETRY_CEILING);
        tracing::warn!(
            retry_in = retry_in.as_secs(),
            "failed to persist refreshed session, retrying: {error}"
        );
        Unsaved {
            retry: Retry::After(retry_in),
            closed: None,
        }
    }

    fn report_each_cause_once(&mut self, unsaved: Unsaved) {
        let cause = unsaved.cause();
        if self.reported.replace(cause) == Some(cause) {
            return;
        }
        send(
            &self.events,
            SessionEvent::TokensNotPersisted {
                session: self.session,
                closed: unsaved.closed,
            },
        );
    }

    async fn flush(&mut self, session: &Session) {
        if self.store(session).await.is_err() {
            tracing::warn!("the newest session tokens were not persisted before shutting down");
        }
    }
}

enum PersistStep {
    Refreshed(Session),
    Retry,
    Closed,
}

pub(super) async fn listen_for_session_changes(
    port: Arc<dyn SessionPort>,
    session_tx: mpsc::UnboundedSender<Session>,
    token: CancellationToken,
) {
    let listened = token
        .run_until_cancelled(port.subscribe_session_changes(session_tx))
        .await;
    match listened {
        Some(Ok(())) => tracing::debug!("session change listener ended"),
        Some(Err(e)) => tracing::warn!("session change listener failed: {e}"),
        None => tracing::debug!("session change listener cancelled"),
    }
}

async fn wait_out(retry: Retry, keyring: &mut watch::Receiver<KeyringStatus>) {
    match retry {
        Retry::After(delay) => sleep(delay).await,
        Retry::OnceOpen => {
            if keyring.wait_for(KeyringStatus::is_open).await.is_err() {
                sleep(PERSIST_RETRY_CEILING).await;
            }
        }
    }
}

async fn recv_newest_session(session_rx: &mut mpsc::UnboundedReceiver<Session>) -> PersistStep {
    let Some(mut newest) = session_rx.recv().await else {
        return PersistStep::Closed;
    };
    while let Ok(newer) = session_rx.try_recv() {
        newest = newer;
    }
    PersistStep::Refreshed(newest)
}
