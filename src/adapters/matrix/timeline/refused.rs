use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::{Arc, Mutex as StdMutex};

use matrix_sdk::ruma::events::AnySyncTimelineEvent;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::timeline::{EmbeddedEvent, EventTimelineItem, Timeline};
use tokio::sync::mpsc;

use super::convert::RevealedMessage;
use super::filter::TimelineItems;
use crate::adapters::matrix::session::ClientHandle;
use crate::error::{AppError, Result};

pub(super) struct Wanted {
    event_id: OwnedEventId,
    encrypted: Raw<AnySyncTimelineEvent>,
}

#[derive(Default)]
struct Store {
    wanted: Vec<Wanted>,
    decrypting: HashSet<OwnedEventId>,
    revealed: HashMap<OwnedEventId, Arc<RevealedMessage>>,
}

#[derive(Default)]
pub(in crate::adapters::matrix) struct RefusedMessages {
    store: StdMutex<Store>,
}

impl RefusedMessages {
    pub(super) fn want(&self, event_id: &str, items: &TimelineItems) {
        let Some(wanted) = refused_row(event_id, items) else {
            tracing::debug!(event_id, "no refused message to show in that row");
            return;
        };
        if let Ok(mut store) = self.store.lock()
            && store.decrypting.insert(wanted.event_id.clone())
        {
            store.wanted.push(wanted);
        }
    }

    pub(super) fn take_wanted(&self) -> Vec<Wanted> {
        self.store
            .lock()
            .map(|mut store| mem::take(&mut store.wanted))
            .unwrap_or_default()
    }

    pub(super) fn revealed(&self, event: &EventTimelineItem) -> Option<Arc<RevealedMessage>> {
        event.content().as_unable_to_decrypt()?;
        let store = self.store.lock().ok()?;
        store.revealed.get(event.event_id()?).map(Arc::clone)
    }

    fn reveal(&self, event_id: &EventId, message: &Arc<RevealedMessage>) {
        if let Ok(mut store) = self.store.lock() {
            store.decrypting.remove(event_id);
            store
                .revealed
                .insert(event_id.to_owned(), Arc::clone(message));
        }
    }

    fn give_up(&self, event_id: &EventId) {
        if let Ok(mut store) = self.store.lock() {
            store.decrypting.remove(event_id);
        }
    }
}

fn refused_row(event_id: &str, items: &TimelineItems) -> Option<Wanted> {
    let event_id = OwnedEventId::try_from(event_id).ok()?;
    let raw_index = items.position_of_event(&event_id)?;
    if !items.message_at(raw_index)?.body.is_refused() {
        return None;
    }
    let encrypted = items
        .items()
        .get(raw_index)?
        .as_event()?
        .original_json()?
        .clone();
    Some(Wanted {
        event_id,
        encrypted,
    })
}

pub(super) async fn reveal(
    wanted: Wanted,
    matrix: &Arc<ClientHandle>,
    timeline: &Timeline,
    refused: &RefusedMessages,
    changed_rows: &mpsc::Sender<OwnedEventId>,
) -> Result<()> {
    let Wanted {
        event_id,
        encrypted,
    } = wanted;
    let message = match decrypted(encrypted, matrix, timeline).await {
        Ok(message) => Arc::new(message),
        Err(e) => {
            refused.give_up(&event_id);
            return Err(e);
        }
    };
    if let Some(media) = &message.media {
        matrix.media().remember_revealed(&event_id, media.clone());
    }
    refused.reveal(&event_id, &message);
    drop(changed_rows.send(event_id.clone()).await);

    if let Some(replied_to) = &message.replied_to
        && let Some(quote) = quote(replied_to, timeline).await
        && message.quote.set(quote).is_ok()
    {
        drop(changed_rows.send(event_id).await);
    }
    Ok(())
}

async fn decrypted(
    encrypted: Raw<AnySyncTimelineEvent>,
    matrix: &Arc<ClientHandle>,
    timeline: &Timeline,
) -> Result<RevealedMessage> {
    let room = timeline.room();
    let event = matrix
        .decrypt_from_any_device(room.room_id().to_owned(), encrypted.cast_unchecked())
        .await?;
    let own = event.sender().as_deref() == Some(room.own_user_id());
    let standalone = timeline
        .make_replied_to(event.clone())
        .await
        .map_err(AppError::other)?;
    let content = standalone.as_ref().map(|standalone| &standalone.content);
    Ok(RevealedMessage::new(event, content, own))
}

async fn quote(replied_to: &EventId, timeline: &Timeline) -> Option<EmbeddedEvent> {
    if let Some(item) = timeline.item_by_event_id(replied_to).await {
        return Some(EmbeddedEvent::from_timeline_item(&item));
    }
    let event = timeline
        .room()
        .load_or_fetch_event(replied_to, None)
        .await
        .inspect_err(|e| tracing::debug!(%replied_to, "no quote for a revealed reply: {e}"))
        .ok()?;
    timeline.make_replied_to(event).await.ok().flatten()
}
