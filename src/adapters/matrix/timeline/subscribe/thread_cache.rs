use std::collections::HashSet;
use std::time::Duration;

use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::{TimelineEvent, TimelineEventKind};
use matrix_sdk::event_cache::ThreadEventCache;
use matrix_sdk::room::{IncludeRelations, RelationsOptions};
use matrix_sdk::ruma::api::Direction;
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::room_version_rules::RedactionRules;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk::serde_helpers::{extract_redaction_target, extract_relation};
use matrix_sdk::sync::RoomUpdate;
use matrix_sdk_base::event_cache::Gap;
use matrix_sdk_base::event_cache::store::{EventCacheStoreLockGuard, EventCacheStoreLockState};
use matrix_sdk_base::linked_chunk::{
    ChunkIdentifier, ChunkMetadata, LinkedChunkId, Position, Update,
};
use serde_json::Value;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::time::{Instant, sleep, timeout_at};
use tracing::Instrument;

use crate::domain::viewport::PAGINATION_BATCH_SIZE;
use crate::error::{AppError, Result};

const STORING_TRIES: usize = 4;
const RELOAD_WAIT: Duration = Duration::from_secs(5);
const RELOAD_PAUSE: Duration = Duration::from_millis(2);

pub(super) async fn store_newest_replies(
    room: &Room,
    thread_root: &EventId,
    deadline: Instant,
) -> Result<()> {
    room.client()
        .event_cache()
        .subscribe()
        .map_err(AppError::other)?;
    let mut updates = room.subscribe_to_updates();
    for _ in 0..STORING_TRIES {
        let page = timeout_at(deadline, NewestPage::fetch(room, thread_root))
            .await
            .map_err(|_| {
                AppError::Other("the thread's replies did not arrive in time".to_owned())
            })??;
        let Some(page) = page else {
            tracing::debug!(%thread_root, "the homeserver shows nothing of the thread, the replies kept here are all there is");
            return Ok(());
        };
        let page = StoredThread::of(room, thread_root)
            .kept_up_with(page)
            .await?;
        if !page.misses_any_of(&mut updates, thread_root, room) {
            return Ok(());
        }
        tracing::debug!(%thread_root, "the thread changed while its newest replies were stored, asking again");
    }
    Ok(())
}

struct NewestPage {
    oldest_first: Vec<TimelineEvent>,
    older: Option<String>,
}

impl NewestPage {
    async fn fetch(room: &Room, thread_root: &EventId) -> Result<Option<Self>> {
        let newest = RelationsOptions {
            from: None,
            dir: Direction::Backward,
            limit: Some(PAGINATION_BATCH_SIZE.into()),
            include_relations: IncludeRelations::AllRelations,
            recurse: true,
        };
        let Some(page) = if_shown(room.relations(thread_root.to_owned(), newest).await)? else {
            return Ok(None);
        };
        let mut newest_first = page.chunk;
        if page.next_batch_token.is_none() {
            newest_first.extend(if_shown(room.load_or_fetch_event(thread_root, None).await)?);
        }
        newest_first.reverse();
        Ok(Some(Self {
            oldest_first: newest_first
                .into_iter()
                .map(without_bundled_relations)
                .collect(),
            older: page.next_batch_token,
        }))
    }

    fn is_whole_thread(&self) -> bool {
        self.older.is_none()
    }

    fn opens(&self, held: &[OwnedEventId]) -> bool {
        held.starts_with(&event_ids(&self.oldest_first))
    }

    fn misses_any_of(
        &self,
        updates: &mut broadcast::Receiver<RoomUpdate>,
        thread_root: &EventId,
        room: &Room,
    ) -> bool {
        let rules = room.clone_info().room_version_rules_or_default().redaction;
        let held: HashSet<&EventId> = self
            .oldest_first
            .iter()
            .filter_map(TimelineEvent::event_id)
            .chain([thread_root])
            .collect();
        let mut missed = false;
        loop {
            let timeline = match updates.try_recv() {
                Ok(RoomUpdate::Joined { updates, .. }) => updates.timeline,
                Ok(RoomUpdate::Left { updates, .. }) => updates.timeline,
                Ok(_) => continue,
                Err(TryRecvError::Lagged(_)) => {
                    missed = true;
                    continue;
                }
                Err(TryRecvError::Empty | TryRecvError::Closed) => return missed,
            };
            missed |= timeline.limited
                || timeline
                    .events
                    .iter()
                    .any(|event| changes_one_of(&held, event, &rules));
        }
    }
}

struct StoredThread {
    room: Room,
    root: OwnedEventId,
}

impl StoredThread {
    fn of(room: &Room, thread_root: &EventId) -> Self {
        Self {
            room: room.clone(),
            root: thread_root.to_owned(),
        }
    }

    async fn kept_up_with(self, page: NewestPage) -> Result<NewestPage> {
        tokio::spawn(self.replaced_by(page).in_current_span())
            .await
            .map_err(AppError::other)?
    }

    async fn replaced_by(self, page: NewestPage) -> Result<NewestPage> {
        let client = self.room.client();
        let (cache, _cache_kept) = client
            .event_cache()
            .thread(self.room.room_id(), &self.root)
            .await
            .map_err(AppError::other)?;
        let held = held_by(&cache).await?;
        if !(page.is_whole_thread() && page.opens(&held)) {
            let replies = self.write(&page).await?;
            self.load_again(&cache, &page, replies).await?;
        }
        Ok(page)
    }

    fn id(&self) -> LinkedChunkId<'_> {
        LinkedChunkId::Thread(self.room.room_id(), &self.root)
    }

    async fn store(&self) -> Result<EventCacheStoreLockGuard> {
        let client = self.room.client();
        let locked = client
            .event_cache_store()
            .lock()
            .await
            .map_err(AppError::other)?;
        let (EventCacheStoreLockState::Clean(store) | EventCacheStoreLockState::Dirty(store)) =
            locked;
        Ok(store)
    }

    async fn chunks(&self) -> Result<Vec<ChunkMetadata>> {
        self.store()
            .await?
            .load_all_chunks_metadata(self.id())
            .await
            .map_err(AppError::other)
    }

    async fn write(&self, page: &NewestPage) -> Result<ChunkIdentifier> {
        let unused = self
            .chunks()
            .await?
            .iter()
            .map(|chunk| chunk.identifier.index())
            .max()
            .map_or(0, |newest| newest.saturating_add(1));
        let gap = page.older.clone().map(|token| Gap { token });
        let before = gap.is_some().then(|| ChunkIdentifier::new(unused));
        let replies = ChunkIdentifier::new(before.map_or(unused, |_| unused.saturating_add(1)));
        let mut updates = vec![Update::Clear];
        if let (Some(new), Some(gap)) = (before, gap) {
            updates.push(Update::NewGapChunk {
                previous: None,
                new,
                next: None,
                gap,
            });
        }
        updates.push(Update::NewItemsChunk {
            previous: before,
            new: replies,
            next: None,
        });
        updates.push(Update::PushItems {
            at: Position::new(replies, 0),
            items: page.oldest_first.clone(),
        });
        self.store()
            .await?
            .handle_linked_chunk_updates(self.id(), updates)
            .await
            .map_err(AppError::other)?;
        Ok(replies)
    }

    async fn load_again(
        &self,
        cache: &ThreadEventCache,
        page: &NewestPage,
        replies: ChunkIdentifier,
    ) -> Result<()> {
        let deadline = Instant::now() + RELOAD_WAIT;
        loop {
            if page.opens(&held_by(cache).await?) || self.goes_on_after(replies).await? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(AppError::Other(
                    "the thread's stored replies were not loaded in time".to_owned(),
                ));
            }
            sleep(RELOAD_PAUSE).await;
        }
    }

    async fn goes_on_after(&self, replies: ChunkIdentifier) -> Result<bool> {
        let chunks = self.chunks().await?;
        Ok(chunks
            .iter()
            .any(|chunk| chunk.identifier == replies && chunk.next.is_some()))
    }
}

async fn held_by(cache: &ThreadEventCache) -> Result<Vec<OwnedEventId>> {
    let (events, _last_subscriber) = cache.subscribe().await.map_err(AppError::other)?;
    Ok(event_ids(&events))
}

fn if_shown<T>(answer: matrix_sdk::Result<T>) -> Result<Option<T>> {
    match answer {
        Ok(shown) => Ok(Some(shown)),
        Err(e)
            if matches!(
                e.client_api_error_kind(),
                Some(ErrorKind::Forbidden | ErrorKind::NotFound)
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(AppError::other(e)),
    }
}

fn event_ids(events: &[TimelineEvent]) -> Vec<OwnedEventId> {
    events
        .iter()
        .filter_map(TimelineEvent::event_id)
        .map(ToOwned::to_owned)
        .collect()
}

fn without_bundled_relations(mut event: TimelineEvent) -> TimelineEvent {
    if let TimelineEventKind::Decrypted(decrypted) = &mut event.kind {
        decrypted.unsigned_encryption_info = None;
    }
    let Ok(mut raw) = event.raw().deserialize_as_unchecked::<Value>() else {
        return event;
    };
    let bundled = raw
        .get_mut("unsigned")
        .and_then(Value::as_object_mut)
        .and_then(|unsigned| unsigned.remove("m.relations"));
    if bundled.is_some()
        && let Ok(bare) = Raw::new(&raw)
    {
        event.replace_raw(bare.cast_unchecked());
    }
    event
}

fn changes_one_of(held: &HashSet<&EventId>, event: &TimelineEvent, rules: &RedactionRules) -> bool {
    if event.event_id().is_none_or(|id| held.contains(id)) {
        return false;
    }
    let target = extract_relation(event.raw())
        .map(|(_, target)| target)
        .or_else(|| extract_redaction_target(event.raw(), rules));
    target.is_some_and(|target| held.contains(&*target))
}
