use std::sync::LazyLock;

use tokio::sync::{mpsc, watch};

use crate::domain::auth::Session;

static REFRESHES: LazyLock<watch::Sender<u32>> = LazyLock::new(watch::Sender::default);

pub fn refresh() {
    REFRESHES.send_modify(|count| *count = count.saturating_add(1));
}

pub async fn follow(signed_in: &Session, session_tx: &mpsc::UnboundedSender<Session>) {
    let mut refreshes = REFRESHES.subscribe();
    let mut current = signed_in.clone();
    while session_tx.send(current).is_ok() && refreshes.changed().await.is_ok() {
        let count = *refreshes.borrow_and_update();
        tracing::info!(count, "demo: the homeserver refreshed the session's tokens");
        current = Session {
            access_token: format!("demo-token-{count}"),
            ..signed_in.clone()
        };
    }
}
