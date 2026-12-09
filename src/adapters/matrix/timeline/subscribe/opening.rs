use std::collections::HashSet;
use std::result;
use std::sync::Arc;

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::event_cache::{EventCacheError, EventFocusThreadMode};
use matrix_sdk::paginators::PaginatorError;
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::eyeball_im::VectorDiff;
use matrix_sdk_ui::timeline::{
    Error as TimelineError, Timeline, TimelineBuilder, TimelineEventFocusThreadMode,
    TimelineFocus as SdkTimelineFocus, TimelineItem,
};
use tokio::sync::mpsc;

use super::far_unread::first_far_unread;
use super::lookback::{Goal, Lookback, Reach};
use super::lookups::{
    UnreadBoundary, row_after_last_of, row_after_read_marker, row_of_event, row_of_first,
};
use crate::adapters::matrix::timeline::event_filter::timeline_builder;
use crate::adapters::matrix::timeline::filter::remote_event_id;
use crate::domain::timeline::{PaginationOutcome, TimelineFocus, TimelineUpdate};
use crate::error::{AppError, Result};

const FIRST_VIEW_ITEMS: usize = 70;
const READ_ITEMS_ABOVE: usize = 20;
const OPENING_TRIES: usize = 4;
const FOCUS_CONTEXT_EVENTS: u16 = 50;

pub(super) type ItemUpdates = BoxStream<'static, Vec<VectorDiff<Arc<TimelineItem>>>>;

pub(super) struct OpenedTimeline {
    pub(super) timeline: Arc<Timeline>,
    pub(super) items: Vec<Arc<TimelineItem>>,
    pub(super) updates: ItemUpdates,
    pub(super) older: PaginationOutcome,
}

pub(super) async fn open_timeline(
    room: &Room,
    focus: &TimelineFocus,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> Result<(OpenedTimeline, UnreadBoundary)> {
    match focus {
        TimelineFocus::ReadPosition => open_at_read_position(room, timeline_tx).await,
        TimelineFocus::Latest => Ok((open_at_newest(room).await?, UnreadBoundary::CaughtUp)),
        TimelineFocus::FirstUnread(event_id) => {
            let first_unread: OwnedEventId =
                event_id.as_str().try_into().map_err(AppError::other)?;
            let opened = open_around(room, &first_unread, None)
                .await
                .map_err(AppError::other)?;
            let unread = row_of_event(&opened.items, &first_unread).into();
            Ok((opened, unread))
        }
        TimelineFocus::Event(event_id) => {
            let target: OwnedEventId = event_id.as_str().try_into().map_err(AppError::other)?;
            let opened = open_around(room, &target, None)
                .await
                .map_err(|e| focus_failure(&e))?;
            let unread = row_after_read_marker(&opened.items)
                .map_or(UnreadBoundary::CaughtUp, UnreadBoundary::UnreadFrom);
            Ok((opened, unread))
        }
    }
}

async fn open_at_read_position(
    room: &Room,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> Result<(OpenedTimeline, UnreadBoundary)> {
    let mut lookback =
        Lookback::towards(Goal::ReadPosition, room, Some(timeline_tx.clone())).await?;
    let mut tries = OPENING_TRIES;
    loop {
        let (reach, survey) = lookback.search().await?;
        if reach == Reach::Spent
            && survey.reached.is_empty()
            && let Some(first_unread) = first_far_unread(room, &survey.marks).await
        {
            let focus = TimelineFocus::FirstUnread(first_unread.to_string());
            return Err(AppError::ReopenTimeline(focus));
        }
        let timeline = live_timeline(room, &mut lookback, None).await?;
        let opened = show_live(timeline, &lookback, |items| {
            let newest = newest_view(items);
            first_unread_row(items, &survey.reached).map_or(newest, |first_unread| {
                newest.min(first_unread.saturating_sub(READ_ITEMS_ABOVE))
            })
        })
        .await?;
        let first_unread = first_unread_row(&opened.items, &survey.reached);
        tries -= 1;
        let read_rows_dropped_meanwhile = survey.reached_row && first_unread == Some(0);
        if read_rows_dropped_meanwhile && tries > 0 {
            continue;
        }
        let unread = if survey.never_read() {
            UnreadBoundary::CaughtUp
        } else {
            first_unread.into()
        };
        return Ok((opened, unread));
    }
}

fn first_unread_row(items: &[Arc<TimelineItem>], read: &HashSet<OwnedEventId>) -> Option<usize> {
    (!read.is_empty()).then(|| row_after_last_of(items, read))
}

async fn open_at_newest(room: &Room) -> Result<OpenedTimeline> {
    let mut lookback = Lookback::towards(Goal::Newest, room, None).await?;
    lookback.search().await?;
    let timeline = live_timeline(room, &mut lookback, None).await?;
    show_live(timeline, &lookback, newest_view).await
}

fn newest_view(items: &[Arc<TimelineItem>]) -> usize {
    items.len().saturating_sub(FIRST_VIEW_ITEMS)
}

pub(super) async fn open_again_with(
    rows: HashSet<OwnedEventId>,
    room: &Room,
    focus: &TimelineFocus,
    row_id_prefix: &str,
) -> Result<Option<OpenedTimeline>> {
    let Some(center) = focus.center() else {
        return open_live_with(rows, room, row_id_prefix).await;
    };
    let center: OwnedEventId = center.try_into().map_err(AppError::other)?;
    let opened = open_around(room, &center, Some(row_id_prefix))
        .await
        .map_err(AppError::other)?;
    let came_back = row_of_first(&opened.items, &rows).is_some();
    Ok(came_back.then_some(opened))
}

async fn open_live_with(
    rows: HashSet<OwnedEventId>,
    room: &Room,
    row_id_prefix: &str,
) -> Result<Option<OpenedTimeline>> {
    let mut lookback = Lookback::towards(Goal::Rows(rows), room, None).await?;
    for _ in 0..OPENING_TRIES {
        let (_, survey) = lookback.search().await?;
        if survey.reached.is_empty() {
            return Ok(None);
        }
        let timeline = live_timeline(room, &mut lookback, Some(row_id_prefix)).await?;
        let opened = show_live(timeline, &lookback, |items| {
            row_of_first(items, &survey.reached).unwrap_or(0)
        })
        .await?;
        if row_of_first(&opened.items, &survey.reached).is_some() {
            return Ok(Some(opened));
        }
    }
    Ok(None)
}

async fn live_timeline(
    room: &Room,
    lookback: &mut Lookback,
    row_id_prefix: Option<&str>,
) -> Result<Timeline> {
    lookback.take_changes();
    for _ in 1..OPENING_TRIES {
        let timeline = build_live(room, row_id_prefix).await?;
        if !lookback.take_changes() {
            return Ok(timeline);
        }
        tracing::debug!("events changed while the timeline was being built, building it again");
    }
    build_live(room, row_id_prefix).await
}

async fn build_live(room: &Room, row_id_prefix: Option<&str>) -> Result<Timeline> {
    prefixed_builder(room, row_id_prefix)
        .await
        .build()
        .await
        .map_err(AppError::other)
}

async fn prefixed_builder(room: &Room, row_id_prefix: Option<&str>) -> TimelineBuilder {
    let builder = timeline_builder(room).await;
    match row_id_prefix {
        Some(prefix) => builder.with_internal_id_prefix(prefix.to_owned()),
        None => builder,
    }
}

async fn show_live(
    timeline: Timeline,
    lookback: &Lookback,
    first_wanted: impl FnOnce(&[Arc<TimelineItem>]) -> usize,
) -> Result<OpenedTimeline> {
    let (shown_unasked, _) = timeline.subscribe().await;
    let items: Vec<Arc<TimelineItem>> = timeline.items().await.into_iter().collect();
    let hidden = shown_unasked
        .front()
        .and_then(|first| {
            items
                .iter()
                .position(|item| item.unique_id() == first.unique_id())
        })
        .unwrap_or(0);
    let wanted = hidden.saturating_sub(first_wanted(&items));
    if wanted > 0 {
        timeline
            .paginate_backwards(u16::try_from(wanted).unwrap_or(u16::MAX))
            .await
            .map_err(AppError::other)?;
    }
    let (items, updates) = timeline.subscribe().await;
    Ok(OpenedTimeline {
        timeline: Arc::new(timeline),
        items: items.into_iter().collect(),
        updates: updates.boxed(),
        older: match lookback.older() {
            PaginationOutcome::Completed { hit_end } => PaginationOutcome::Completed {
                hit_end: hit_end && wanted == hidden,
            },
            PaginationOutcome::Failed => PaginationOutcome::Failed,
        },
    })
}

async fn open_around(
    room: &Room,
    center: &EventId,
    row_id_prefix: Option<&str>,
) -> result::Result<OpenedTimeline, TimelineError> {
    let client = room.client();
    client.event_cache().subscribe()?;
    let (window, _cache_kept) = client
        .event_cache()
        .event_focused(
            room.room_id(),
            center,
            EventFocusThreadMode::Automatic,
            FOCUS_CONTEXT_EVENTS,
        )
        .await?;
    let mut tries = OPENING_TRIES;
    loop {
        let timeline = prefixed_builder(room, row_id_prefix)
            .await
            .with_focus(SdkTimelineFocus::Event {
                target: center.to_owned(),
                num_context_events: FOCUS_CONTEXT_EVENTS,
                thread_mode: TimelineEventFocusThreadMode::Automatic {
                    hide_threaded_events: false,
                },
            })
            .build()
            .await?;
        let (items, updates) = timeline.subscribe().await;
        tries -= 1;
        if tries == 0 || shows_only(&window.events().await?, items.iter()) {
            return Ok(OpenedTimeline {
                timeline: Arc::new(timeline),
                items: items.into_iter().collect(),
                updates: updates.boxed(),
                older: PaginationOutcome::Completed { hit_end: false },
            });
        }
        tracing::debug!("the window was filled with other rows, building it again");
    }
}

fn shows_only<'a>(
    window: &[TimelineEvent],
    mut items: impl Iterator<Item = &'a Arc<TimelineItem>>,
) -> bool {
    let window: HashSet<&EventId> = window.iter().filter_map(TimelineEvent::event_id).collect();
    items.all(|item| remote_event_id(item).is_none_or(|event_id| window.contains(event_id)))
}

fn focus_failure(error: &TimelineError) -> AppError {
    if names_unreachable_event(error) {
        return AppError::FocusedEventUnavailable;
    }
    AppError::other(error)
}

fn names_unreachable_event(error: &TimelineError) -> bool {
    let TimelineError::EventCacheError(EventCacheError::InitialPaginationError(paginator)) = error
    else {
        return false;
    };
    match paginator {
        PaginatorError::EventNotFound(_) => true,
        PaginatorError::SdkError(sdk) => matches!(
            sdk.client_api_error_kind(),
            Some(ErrorKind::Forbidden | ErrorKind::NotFound)
        ),
        PaginatorError::InvalidPreviousState { .. } => false,
    }
}
