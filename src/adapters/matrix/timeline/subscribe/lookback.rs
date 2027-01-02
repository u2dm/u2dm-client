use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use matrix_sdk::Room;
use matrix_sdk::event_cache::{
    EventCacheDropHandles, RoomEventCache, RoomEventCacheUpdate, Subscriber,
};
use matrix_sdk::ruma::OwnedEventId;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use super::read_marks::ReadMarks;
use crate::adapters::matrix::timeline::event_filter::ShownEvents;
use crate::domain::timeline::{PaginationOutcome, TimelineUpdate};
use crate::domain::viewport::PAGINATION_BATCH_SIZE;
use crate::error::{AppError, Result};

const LOOKBACK_EVENTS: usize = 1000;
const LOOKBACK_WAIT: Duration = Duration::from_secs(10);
const BRIEF_WAIT: Duration = Duration::from_secs(1);
const LARGEST_PAGE: u16 = 400;
const READ_EVENTS_ABOVE: usize = 20;
const OTHER_ROWS_FURTHER_BACK: usize = 200;

pub(super) enum Goal {
    Newest,
    ReadPosition,
    Rows(HashSet<OwnedEventId>),
}

impl Goal {
    fn is_met_by(&self, survey: &Survey) -> bool {
        let first_page_loaded = survey.loaded >= usize::from(PAGINATION_BATCH_SIZE);
        let reached = survey.reached.len();
        match self {
            Self::Newest => first_page_loaded,
            Self::ReadPosition => {
                first_page_loaded && reached >= READ_EVENTS_ABOVE && survey.reached_row
            }
            Self::Rows(wanted) => {
                let FurtherBack { events, other_rows } = survey.further_back;
                let past_the_window =
                    other_rows >= OTHER_ROWS_FURTHER_BACK || events >= LOOKBACK_EVENTS;
                reached == wanted.len() || (reached > 0 && past_the_window)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    Goal,
    RoomStart,
    Failed,
    Spent,
}

#[derive(Default)]
struct FurtherBack {
    events: usize,
    other_rows: usize,
}

pub(super) struct Survey {
    loaded: usize,
    further_back: FurtherBack,
    pub(super) reached_row: bool,
    pub(super) reached: HashSet<OwnedEventId>,
    pub(super) read: HashSet<OwnedEventId>,
    pub(super) marks: ReadMarks,
}

impl Survey {
    pub(super) fn never_read(&self) -> bool {
        self.read.is_empty() && self.marks.newest_first().is_empty()
    }
}

pub(super) struct Lookback {
    room: Room,
    cache: RoomEventCache,
    shown: ShownEvents,
    announce: Option<mpsc::Sender<TimelineUpdate>>,
    deadline: Instant,
    next_page: u16,
    paged_events: usize,
    older: PaginationOutcome,
    updates: Subscriber<RoomEventCacheUpdate>,
    _cache_kept: Arc<EventCacheDropHandles>,
}

impl Lookback {
    pub(super) async fn through(
        room: &Room,
        announce: Option<mpsc::Sender<TimelineUpdate>>,
    ) -> Result<Self> {
        let client = room.client();
        client.event_cache().subscribe().map_err(AppError::other)?;
        let (cache, cache_kept) = room.event_cache().await.map_err(AppError::other)?;
        let (_, updates) = cache.subscribe().await.map_err(AppError::other)?;
        Ok(Self {
            room: room.clone(),
            cache,
            shown: ShownEvents::of(room).await,
            announce,
            deadline: Instant::now() + LOOKBACK_WAIT,
            next_page: PAGINATION_BATCH_SIZE,
            paged_events: 0,
            older: PaginationOutcome::Completed { hit_end: false },
            updates,
            _cache_kept: cache_kept,
        })
    }

    pub(super) fn older(&self) -> PaginationOutcome {
        self.older
    }

    pub(super) fn take_changes(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.updates.try_recv() {
                Ok(RoomEventCacheUpdate::UpdateTimelineEvents(_))
                | Err(TryRecvError::Lagged(_)) => changed = true,
                Ok(_) => {}
                Err(TryRecvError::Empty | TryRecvError::Closed) => return changed,
            }
        }
    }

    pub(super) async fn search(&mut self, goal: &Goal) -> Result<(Reach, Survey)> {
        self.search_until(self.deadline, goal).await
    }

    pub(super) async fn search_briefly(&mut self, goal: &Goal) -> Result<(Reach, Survey)> {
        let soon = Instant::now() + BRIEF_WAIT;
        self.search_until(self.deadline.min(soon), goal).await
    }

    async fn search_until(&mut self, deadline: Instant, goal: &Goal) -> Result<(Reach, Survey)> {
        self.paged_events = 0;
        let mut last_page = None;
        loop {
            let survey = self.survey(goal).await?;
            let still_no_row = !survey.reached_row && self.paged_events >= LOOKBACK_EVENTS;
            let reach = match last_page {
                _ if goal.is_met_by(&survey) => Reach::Goal,
                Some(PaginationOutcome::Failed) => Reach::Failed,
                Some(PaginationOutcome::Completed { hit_end: true }) => Reach::RoomStart,
                _ if still_no_row || Instant::now() >= deadline => Reach::Spent,
                _ => {
                    self.older = self.page(deadline).await;
                    last_page = Some(self.older);
                    continue;
                }
            };
            tracing::debug!(
                ?reach,
                paged_events = self.paged_events,
                loaded = survey.loaded,
                reached = survey.reached.len(),
                "looked back through the room"
            );
            return Ok((reach, survey));
        }
    }

    async fn survey(&self, goal: &Goal) -> Result<Survey> {
        let marks = ReadMarks::of(&self.room).await;
        let mut loaded = 0;
        let mut further_back = FurtherBack::default();
        let mut reached_row = false;
        let mut reached = HashSet::new();
        let mut read = HashSet::new();
        self.cache
            .rfind_map_event_in_memory_by(|event| {
                loaded += 1;
                let is_read = !read.is_empty() || marks.cover(event);
                if is_read {
                    read.extend(event.event_id().map(ToOwned::to_owned));
                }
                let belongs = match goal {
                    Goal::Newest => false,
                    Goal::ReadPosition => is_read,
                    Goal::Rows(wanted) => event.event_id().is_some_and(|id| wanted.contains(id)),
                };
                if belongs {
                    reached.extend(event.event_id().map(ToOwned::to_owned));
                    reached_row = reached_row || self.shown.include(event);
                    further_back = FurtherBack::default();
                } else if matches!(goal, Goal::Rows(_)) {
                    further_back.events += 1;
                    further_back.other_rows += usize::from(self.shown.include(event));
                }
                None::<()>
            })
            .await
            .map_err(AppError::other)?;
        Ok(Survey {
            loaded,
            further_back,
            reached_row,
            reached,
            read,
            marks,
        })
    }

    async fn page(&mut self, deadline: Instant) -> PaginationOutcome {
        if self.paged_events > 0
            && let Some(timeline_tx) = self.announce.take()
        {
            drop(timeline_tx.send(TimelineUpdate::ResolvingUnread).await);
        }
        let size = self.next_page;
        self.next_page = size.saturating_mul(2).min(LARGEST_PAGE);
        let pagination = self.cache.pagination();
        match timeout_at(deadline, pagination.run_backwards_once(size)).await {
            Ok(Ok(outcome)) => {
                self.paged_events += outcome.events.len().max(1);
                PaginationOutcome::Completed {
                    hit_end: outcome.reached_start,
                }
            }
            Ok(Err(e)) => {
                tracing::warn!("older messages could not be loaded: {e}");
                PaginationOutcome::Failed
            }
            Err(_) => {
                tracing::debug!("older messages are still loading, opening without them");
                PaginationOutcome::Completed { hit_end: false }
            }
        }
    }
}
