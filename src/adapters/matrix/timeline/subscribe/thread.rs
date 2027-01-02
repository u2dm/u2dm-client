use std::collections::HashSet;
use std::future::pending;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::event_cache::{
    EventCacheDropHandles, EventsOrigin, RoomEventCacheUpdate, Subscriber, ThreadEventCache,
    TimelineVectorDiffs,
};
use matrix_sdk::ruma::events::relation::RelationType;
use matrix_sdk::ruma::room_version_rules::RedactionRules;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk::serde_helpers::{extract_redaction_target, extract_relation};
use matrix_sdk_ui::eyeball_im::VectorDiff;
use matrix_sdk_ui::timeline::{TimelineFocus as SdkTimelineFocus, TimelineItem};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::{Instant, timeout_at};

use super::opening::{OpenedTimeline, prefixed_builder};
use super::thread_cache::store_newest_replies;
use crate::adapters::matrix::diff_values::values_of;
use crate::adapters::matrix::timeline::convert::thread_root_of;
use crate::domain::timeline::{Freshness, PaginationOutcome, ThreadEntry};
use crate::domain::viewport::PAGINATION_BATCH_SIZE;
use crate::error::{AppError, Result};

const NEWEST_REPLIES_WAIT: Duration = Duration::from_secs(5);
const OLDER_REPLIES_WAIT: Duration = Duration::from_secs(10);
const BUILDING_TRIES: usize = 4;

pub(super) struct OpenedThread {
    pub(super) opened: OpenedTimeline,
    pub(super) shown: ShownThread,
}

pub(super) struct ShownThread {
    root: OwnedEventId,
    freshness: Freshness,
    news: ThreadNews,
}

impl ShownThread {
    pub(super) const fn freshness(&self) -> Freshness {
        self.freshness
    }

    pub(super) fn lets_others_in(&self, diffs: &[VectorDiff<Arc<TimelineItem>>]) -> bool {
        diffs
            .iter()
            .cloned()
            .flat_map(values_of)
            .any(|item| !belongs_to(&item, &self.root))
    }

    pub(super) async fn load_again(
        &mut self,
        missed: Missed,
        room: &Room,
        rows: &HashSet<OwnedEventId>,
        row_id_prefix: &str,
    ) -> Result<OpenedTimeline> {
        if missed == Missed::Replies {
            let before = self.freshness;
            self.freshness = load_newest_replies(room, &self.root).await;
            self.news.skip_waiting();
            self.news.ask_again_once_connected =
                before == Freshness::UpToDate && self.freshness == Freshness::Outdated;
        }
        show_thread(room, &self.root, rows, Some(row_id_prefix)).await
    }

    pub(super) async fn show_kept(
        &self,
        room: &Room,
        row_id_prefix: &str,
    ) -> Result<OpenedTimeline> {
        show_thread(room, &self.root, &HashSet::new(), Some(row_id_prefix)).await
    }
}

pub(super) async fn open_thread(
    room: &Room,
    thread_root: &str,
    at: &ThreadEntry,
) -> Result<OpenedThread> {
    let thread_root = OwnedEventId::try_from(thread_root).map_err(AppError::other)?;
    let wanted = match at {
        ThreadEntry::Newest => HashSet::new(),
        ThreadEntry::Message(event_id) => {
            HashSet::from([OwnedEventId::try_from(event_id.as_str()).map_err(AppError::other)?])
        }
    };
    let mut news = ThreadNews::about(room, &thread_root).await?;
    let freshness = load_newest_replies(room, &thread_root).await;
    news.ask_again_once_connected = freshness == Freshness::Outdated;
    let opened = show_thread(room, &thread_root, &wanted, None).await?;
    if !opened.items.iter().any(|item| item.as_event().is_some()) {
        return Err(AppError::Other(format!(
            "nothing of the thread {thread_root} could be loaded"
        )));
    }
    Ok(OpenedThread {
        opened,
        shown: ShownThread {
            root: thread_root,
            freshness,
            news,
        },
    })
}

async fn load_newest_replies(room: &Room, thread_root: &EventId) -> Freshness {
    let deadline = Instant::now() + NEWEST_REPLIES_WAIT;
    match store_newest_replies(room, thread_root, deadline).await {
        Ok(()) => Freshness::UpToDate,
        Err(e) => {
            tracing::warn!(%thread_root, "the thread shows the replies kept here, its newest could not be loaded: {e}");
            Freshness::Outdated
        }
    }
}

async fn show_thread(
    room: &Room,
    thread_root: &EventId,
    wanted: &HashSet<OwnedEventId>,
    row_id_prefix: Option<&str>,
) -> Result<OpenedTimeline> {
    let client = room.client();
    client.event_cache().subscribe().map_err(AppError::other)?;
    let (cache, _cache_kept) = client
        .event_cache()
        .thread(room.room_id(), thread_root)
        .await
        .map_err(AppError::other)?;
    let (_, _pages_kept) = cache.subscribe().await.map_err(AppError::other)?;
    let older = page_back_to(&cache, wanted, thread_root).await?;
    for _ in 0..BUILDING_TRIES {
        let timeline = prefixed_builder(room, row_id_prefix)
            .await
            .with_focus(SdkTimelineFocus::Thread {
                root_event_id: thread_root.to_owned(),
            })
            .build()
            .await
            .map_err(AppError::other)?;
        let (items, updates) = timeline.subscribe().await;
        if items.iter().all(|item| belongs_to(item, thread_root)) {
            return Ok(OpenedTimeline {
                timeline: Arc::new(timeline),
                items: items.into_iter().collect(),
                updates: updates.boxed(),
                older,
            });
        }
        tracing::debug!(%thread_root, "the thread was filled with other rows, building it again");
    }
    Err(AppError::Other(format!(
        "the thread {thread_root} kept showing messages of the room"
    )))
}

async fn page_back_to(
    cache: &ThreadEventCache,
    wanted: &HashSet<OwnedEventId>,
    root: &EventId,
) -> Result<PaginationOutcome> {
    let deadline = Instant::now() + OLDER_REPLIES_WAIT;
    loop {
        let (events, _) = cache.subscribe().await.map_err(AppError::other)?;
        let from_the_start = events.iter().any(|event| event.event_id() == Some(root));
        if from_the_start || (!events.is_empty() && reaches_back_to(&events, wanted)) {
            return Ok(PaginationOutcome::Completed {
                hit_end: from_the_start,
            });
        }
        let pagination = cache.pagination();
        let page = pagination.run_backwards_once(PAGINATION_BATCH_SIZE);
        match timeout_at(deadline, page).await {
            Ok(Ok(page)) if page.reached_start => {
                return Ok(PaginationOutcome::Completed { hit_end: true });
            }
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                tracing::warn!(%root, "older replies could not be loaded: {e}");
                return Ok(PaginationOutcome::Failed);
            }
            Err(_) => {
                tracing::debug!(%root, "older replies are still loading, showing the thread without them");
                return Ok(PaginationOutcome::Completed { hit_end: false });
            }
        }
    }
}

fn reaches_back_to(oldest_first: &[TimelineEvent], wanted: &HashSet<OwnedEventId>) -> bool {
    let is_wanted = |event: &TimelineEvent| event.event_id().is_some_and(|id| wanted.contains(id));
    let found = oldest_first.iter().filter(|event| is_wanted(event)).count();
    let loaded_past_the_oldest_found = oldest_first
        .iter()
        .position(is_wanted)
        .is_some_and(|at| at > 0);
    found == wanted.len() || loaded_past_the_oldest_found
}

fn belongs_to(item: &TimelineItem, root: &EventId) -> bool {
    let Some(event) = item.as_event().filter(|event| event.is_remote_event()) else {
        return true;
    };
    event.event_id() == Some(root)
        || event.content().is_redacted()
        || thread_root_of(event).is_some_and(|thread| thread == root)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Missed {
    AboutTheRoot,
    Replies,
}

pub(super) async fn next_missed(thread: Option<&mut ShownThread>) -> Missed {
    match thread {
        Some(thread) => thread.news.next_missed().await,
        None => pending().await,
    }
}

struct ThreadNews {
    root: OwnedEventId,
    about_root: HashSet<OwnedEventId>,
    rules: RedactionRules,
    ask_again_once_connected: bool,
    updates: Subscriber<RoomEventCacheUpdate>,
    _cache_kept: Arc<EventCacheDropHandles>,
}

impl ThreadNews {
    async fn about(room: &Room, thread_root: &EventId) -> Result<Self> {
        room.client()
            .event_cache()
            .subscribe()
            .map_err(AppError::other)?;
        let (cache, cache_kept) = room.event_cache().await.map_err(AppError::other)?;
        let (_, updates) = cache.subscribe().await.map_err(AppError::other)?;
        let about_root = cache
            .find_event_relations(thread_root, None)
            .await
            .map_err(AppError::other)?
            .iter()
            .filter(|event| is_about(event, thread_root))
            .filter_map(|event| event.event_id().map(ToOwned::to_owned))
            .collect();
        Ok(Self {
            root: thread_root.to_owned(),
            about_root,
            rules: room.clone_info().room_version_rules_or_default().redaction,
            ask_again_once_connected: false,
            updates,
            _cache_kept: cache_kept,
        })
    }

    async fn next_missed(&mut self) -> Missed {
        loop {
            let missed = match self.updates.recv().await {
                Ok(update) => self.missed_in(update),
                Err(RecvError::Lagged(_)) => Some(Missed::Replies),
                Err(RecvError::Closed) => pending().await,
            };
            if let Some(missed) = missed {
                return self.waiting().map_or(missed, |also| also.max(missed));
            }
        }
    }

    fn skip_waiting(&mut self) {
        let skipped = self.waiting();
        tracing::debug!(
            ?skipped,
            "the thread was loaded again with what changed meanwhile"
        );
    }

    fn waiting(&mut self) -> Option<Missed> {
        let mut missed = None;
        loop {
            let also = match self.updates.try_recv() {
                Ok(update) => self.missed_in(update),
                Err(TryRecvError::Lagged(_)) => Some(Missed::Replies),
                Err(TryRecvError::Empty | TryRecvError::Closed) => return missed,
            };
            missed = missed.max(also);
        }
    }

    fn missed_in(&mut self, update: RoomEventCacheUpdate) -> Option<Missed> {
        let RoomEventCacheUpdate::UpdateTimelineEvents(TimelineVectorDiffs { diffs, origin }) =
            update
        else {
            return None;
        };
        if matches!(origin, EventsOrigin::Pagination) {
            return None;
        }
        let cut_short = diffs.iter().any(|diff| matches!(diff, VectorDiff::Clear));
        let mut about_root = false;
        for event in diffs.into_iter().flat_map(values_of) {
            about_root |= self.concerns_root(&event);
        }
        let connected_again =
            matches!(origin, EventsOrigin::Sync) && mem::take(&mut self.ask_again_once_connected);
        if cut_short || connected_again {
            Some(Missed::Replies)
        } else {
            about_root.then_some(Missed::AboutTheRoot)
        }
    }

    fn concerns_root(&mut self, event: &TimelineEvent) -> bool {
        if is_about(event, &self.root) {
            self.about_root
                .extend(event.event_id().map(ToOwned::to_owned));
            return true;
        }
        extract_redaction_target(event.raw(), &self.rules)
            .is_some_and(|target| self.about_root.remove(&target))
    }
}

fn is_about(event: &TimelineEvent, root: &EventId) -> bool {
    extract_relation(event.raw())
        .is_some_and(|(kind, target)| target == root && kind != RelationType::Thread)
}
