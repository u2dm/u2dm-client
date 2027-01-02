use std::collections::HashSet;
use std::result;
use std::sync::Arc;

use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::event_cache::{
    EventCacheDropHandles, EventCacheError, EventFocusThreadMode, EventFocusedCache,
};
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
use super::lookback::{Goal, Lookback, Reach, Survey};
use super::lookups::{
    UnreadBoundary, row_after_last_of, row_after_read_marker, row_of_event, row_of_first,
};
use super::thread::{OpenedThread, ShownThread, open_thread};
use crate::adapters::matrix::timeline::event_filter::timeline_builder;
use crate::adapters::matrix::timeline::filter::remote_event_id;
use crate::domain::timeline::{
    PaginationOutcome, RoomPlace, ThreadEntry, TimelineFocus, TimelineUpdate,
};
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

pub(super) struct Opened {
    pub(super) timeline: OpenedTimeline,
    pub(super) unread: UnreadBoundary,
    pub(super) thread: Option<ShownThread>,
}

impl Opened {
    fn in_room((timeline, unread): (OpenedTimeline, UnreadBoundary)) -> Self {
        Self {
            timeline,
            unread,
            thread: None,
        }
    }
}

pub(super) async fn open_timeline(
    room: &Room,
    focus: &TimelineFocus,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> Result<Opened> {
    let opened = match focus {
        TimelineFocus::ReadPosition => open_at_read_position(room, timeline_tx).await?,
        TimelineFocus::Latest => (open_at_newest(room).await?, UnreadBoundary::CaughtUp),
        TimelineFocus::FirstUnread(event_id) => {
            let first_unread: OwnedEventId =
                event_id.as_str().try_into().map_err(AppError::other)?;
            let opened = open_around(room, &first_unread, None)
                .await
                .map_err(AppError::other)?;
            let unread = row_of_event(&opened.items, &first_unread).into();
            (opened, unread)
        }
        TimelineFocus::Event(event_id) => open_window(room, event_id).await?,
        TimelineFocus::Place(place) => open_at_place(room, place).await?,
        TimelineFocus::Thread { root, at } => {
            let OpenedThread { opened, shown } = open_thread(room, root, at).await?;
            return Ok(Opened {
                timeline: opened,
                unread: UnreadBoundary::CaughtUp,
                thread: Some(shown),
            });
        }
    };
    Ok(Opened::in_room(opened))
}

async fn open_window(room: &Room, event_id: &str) -> Result<(OpenedTimeline, UnreadBoundary)> {
    let target: OwnedEventId = event_id.try_into().map_err(AppError::other)?;
    let (window, _cache_kept) = window_around(room, &target)
        .await
        .map_err(|e| focus_failure(&e))?;
    if let Some(root) = window.thread_root().await.map_err(AppError::other)? {
        return Err(AppError::ReopenTimeline(TimelineFocus::Thread {
            root: root.to_string(),
            at: ThreadEntry::Message(event_id.to_owned()),
        }));
    }
    let opened = open_around(room, &target, None)
        .await
        .map_err(|e| focus_failure(&e))?;
    let unread = row_after_read_marker(&opened.items)
        .map_or(UnreadBoundary::CaughtUp, UnreadBoundary::UnreadFrom);
    Ok((opened, unread))
}

async fn open_at_place(room: &Room, place: &RoomPlace) -> Result<(OpenedTimeline, UnreadBoundary)> {
    if !place.live {
        return open_window(room, &place.event_id).await.map_err(|e| {
            tracing::debug!("the room opens at its read position, its place is gone: {e}");
            AppError::ReopenTimeline(TimelineFocus::ReadPosition)
        });
    }
    let row: OwnedEventId = place
        .event_id
        .as_str()
        .try_into()
        .map_err(AppError::other)?;
    open_live_at(&row, room).await?.ok_or_else(|| {
        AppError::ReopenTimeline(TimelineFocus::Place(RoomPlace {
            live: false,
            ..place.clone()
        }))
    })
}

async fn open_live_at(
    row: &EventId,
    room: &Room,
) -> Result<Option<(OpenedTimeline, UnreadBoundary)>> {
    let that_row = Goal::Rows(HashSet::from([row.to_owned()]));
    let mut lookback = Lookback::through(room, None).await?;
    for _ in 0..OPENING_TRIES {
        let (_, mut survey) = lookback.search(&that_row).await?;
        if survey.reached.is_empty() {
            return Ok(None);
        }
        if survey.read.is_empty() {
            (_, survey) = lookback.search_briefly(&Goal::ReadPosition).await?;
        }
        let timeline = live_timeline(room, &mut lookback, None).await?;
        let opened = show_live(timeline, &lookback, |items| {
            let place = row_of_event(items, row).unwrap_or(0);
            unread_view(items, &survey.read).min(place)
        })
        .await?;
        if row_of_event(&opened.items, row).is_some() {
            let unread = unread_after(&survey, &opened.items);
            return Ok(Some((opened, unread)));
        }
    }
    Ok(None)
}

fn unread_after(survey: &Survey, items: &[Arc<TimelineItem>]) -> UnreadBoundary {
    if survey.never_read() {
        UnreadBoundary::CaughtUp
    } else {
        first_unread_row(items, &survey.read).into()
    }
}

async fn open_at_read_position(
    room: &Room,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> Result<(OpenedTimeline, UnreadBoundary)> {
    let mut lookback = Lookback::through(room, Some(timeline_tx.clone())).await?;
    let mut tries = OPENING_TRIES;
    loop {
        let (reach, survey) = lookback.search(&Goal::ReadPosition).await?;
        if reach == Reach::Spent
            && survey.reached.is_empty()
            && let Some(first_unread) = first_far_unread(room, &survey.marks).await
        {
            let focus = TimelineFocus::FirstUnread(first_unread.to_string());
            return Err(AppError::ReopenTimeline(focus));
        }
        let timeline = live_timeline(room, &mut lookback, None).await?;
        let opened = show_live(timeline, &lookback, |items| {
            unread_view(items, &survey.read)
        })
        .await?;
        let first_unread = first_unread_row(&opened.items, &survey.read);
        tries -= 1;
        let read_rows_dropped_meanwhile = survey.reached_row && first_unread == Some(0);
        if read_rows_dropped_meanwhile && tries > 0 {
            continue;
        }
        let unread = unread_after(&survey, &opened.items);
        return Ok((opened, unread));
    }
}

fn first_unread_row(items: &[Arc<TimelineItem>], read: &HashSet<OwnedEventId>) -> Option<usize> {
    (!read.is_empty()).then(|| row_after_last_of(items, read))
}

async fn open_at_newest(room: &Room) -> Result<OpenedTimeline> {
    let mut lookback = Lookback::through(room, None).await?;
    lookback.search(&Goal::Newest).await?;
    let timeline = live_timeline(room, &mut lookback, None).await?;
    show_live(timeline, &lookback, newest_view).await
}

fn newest_view(items: &[Arc<TimelineItem>]) -> usize {
    items.len().saturating_sub(FIRST_VIEW_ITEMS)
}

fn unread_view(items: &[Arc<TimelineItem>], read: &HashSet<OwnedEventId>) -> usize {
    let newest = newest_view(items);
    first_unread_row(items, read).map_or(newest, |first_unread| {
        newest.min(first_unread.saturating_sub(READ_ITEMS_ABOVE))
    })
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
    let those_rows = Goal::Rows(rows);
    let mut lookback = Lookback::through(room, None).await?;
    for _ in 0..OPENING_TRIES {
        let (_, survey) = lookback.search(&those_rows).await?;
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

pub(super) async fn prefixed_builder(room: &Room, row_id_prefix: Option<&str>) -> TimelineBuilder {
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

async fn window_around(
    room: &Room,
    center: &EventId,
) -> result::Result<(EventFocusedCache, Arc<EventCacheDropHandles>), TimelineError> {
    let client = room.client();
    client.event_cache().subscribe()?;
    let window = client
        .event_cache()
        .event_focused(
            room.room_id(),
            center,
            EventFocusThreadMode::Automatic,
            FOCUS_CONTEXT_EVENTS,
        )
        .await?;
    Ok(window)
}

async fn open_around(
    room: &Room,
    center: &EventId,
    row_id_prefix: Option<&str>,
) -> result::Result<OpenedTimeline, TimelineError> {
    let (window, _cache_kept) = window_around(room, center).await?;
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
