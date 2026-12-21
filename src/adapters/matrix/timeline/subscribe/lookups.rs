use std::collections::HashSet;
use std::sync::Arc;

use matrix_sdk::ruma::{EventId, OwnedEventId, UserId};
use matrix_sdk_ui::timeline::{EventTimelineItem, TimelineItem, VirtualTimelineItem};
use tokio::sync::mpsc;

use crate::adapters::matrix::timeline::convert::renders;
use crate::adapters::matrix::timeline::filter::TimelineItems;
use crate::adapters::matrix::timeline::{TimelineContext, source};
use crate::domain::settings::RowFilter;
use crate::domain::timeline::{
    AudioLookup, JumpTarget, MediaLookup, TimelineUpdate, locate_audio, locate_media,
};

pub(super) async fn report_jump(
    event_id: String,
    items: &TimelineItems,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) {
    let target = OwnedEventId::try_from(event_id.as_str())
        .ok()
        .map_or(JumpTarget::NotLoaded, |id| items.row_of_event(&id));
    tracing::debug!(event_id, ?target, "resolved a jump target");
    drop(
        timeline_tx
            .send(TimelineUpdate::JumpOutcome { event_id, target })
            .await,
    );
}

pub(super) async fn report_audio(
    request: u64,
    lookup: &AudioLookup,
    items: &TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    let anchor = OwnedEventId::try_from(lookup.anchor())
        .ok()
        .and_then(|event_id| items.position_of_event(&event_id));
    let track = anchor.and_then(|start| locate_audio(lookup, items.messages_from(start).cloned()));
    tracing::debug!(request, found = track.is_some(), "resolved an audio lookup");
    drop(
        ctx.timeline_tx
            .send(TimelineUpdate::AudioLocated {
                request,
                track: track.map(Box::new),
            })
            .await,
    );
}

pub(super) async fn report_media(
    request: u64,
    lookup: &MediaLookup,
    items: &TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    let media = locate_media(lookup, items.messages_from(0).cloned());
    tracing::debug!(request, found = media.is_some(), "resolved a media lookup");
    drop(
        ctx.timeline_tx
            .send(TimelineUpdate::MediaLocated {
                request,
                media: media.map(Box::new),
            })
            .await,
    );
}

pub(super) async fn report_source(
    request: u64,
    event_id: &str,
    items: &TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    let source = OwnedEventId::try_from(event_id)
        .ok()
        .and_then(|id| items.position_of_event(&id))
        .and_then(|raw| items.items().get(raw))
        .and_then(|item| item.as_event())
        .and_then(|event| source::of(event, ctx));
    tracing::debug!(
        request,
        event_id,
        found = source.is_some(),
        "resolved a source lookup"
    );
    drop(
        ctx.timeline_tx
            .send(TimelineUpdate::SourceLocated {
                request,
                source: source.map(Box::new),
            })
            .await,
    );
}

pub(super) async fn report_readers(
    request: u64,
    event_id: &str,
    items: &TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    let readers = OwnedEventId::try_from(event_id)
        .ok()
        .and_then(|id| items.readers_of(&id, ctx.own_user_id));
    tracing::debug!(
        request,
        event_id,
        readers = readers.as_ref().map(|found| found.readers.len()),
        "resolved a readers lookup"
    );
    drop(
        ctx.timeline_tx
            .send(TimelineUpdate::ReadersLocated {
                request,
                readers: readers.map(Box::new),
            })
            .await,
    );
}

#[derive(Debug)]
pub(super) enum UnreadBoundary {
    UnreadFrom(usize),
    CaughtUp,
    Unresolved,
}

impl UnreadBoundary {
    pub(super) fn first_unread(
        &self,
        items: &[Arc<TimelineItem>],
        own_user_id: Option<&UserId>,
        rows: RowFilter,
    ) -> Option<String> {
        match self {
            Self::UnreadFrom(raw_index) => {
                first_unread_event_id(items, *raw_index, own_user_id, rows)
            }
            Self::CaughtUp | Self::Unresolved => None,
        }
    }

    pub(super) fn is_unresolved(&self) -> bool {
        matches!(self, Self::Unresolved)
    }
}

impl From<Option<usize>> for UnreadBoundary {
    fn from(first_unread: Option<usize>) -> Self {
        first_unread.map_or(Self::Unresolved, Self::UnreadFrom)
    }
}

pub(super) fn event_id_of(item: &TimelineItem) -> Option<&EventId> {
    item.as_event().and_then(EventTimelineItem::event_id)
}

pub(super) fn row_of_event(items: &[Arc<TimelineItem>], event_id: &EventId) -> Option<usize> {
    items
        .iter()
        .position(|item| event_id_of(item) == Some(event_id))
}

pub(super) fn row_of_first(
    items: &[Arc<TimelineItem>],
    events: &HashSet<OwnedEventId>,
) -> Option<usize> {
    items.iter().position(|item| is_one_of(item, events))
}

pub(super) fn row_after_last_of(
    items: &[Arc<TimelineItem>],
    events: &HashSet<OwnedEventId>,
) -> usize {
    items
        .iter()
        .rposition(|item| is_one_of(item, events))
        .map_or(0, |last| last.saturating_add(1))
}

fn is_one_of(item: &TimelineItem, events: &HashSet<OwnedEventId>) -> bool {
    event_id_of(item).is_some_and(|event_id| events.contains(event_id))
}

pub(super) fn row_after_read_marker(items: &[Arc<TimelineItem>]) -> Option<usize> {
    items
        .iter()
        .rposition(|item| matches!(item.as_virtual(), Some(VirtualTimelineItem::ReadMarker)))
        .map(|marker| marker.saturating_add(1))
}

fn first_unread_event_id(
    items: &[Arc<TimelineItem>],
    first_unread: usize,
    own_user_id: Option<&UserId>,
    rows: RowFilter,
) -> Option<String> {
    items
        .get(first_unread..)?
        .iter()
        .filter(|item| renders(item, rows))
        .filter_map(|item| item.as_event())
        .find(|event| own_user_id != Some(event.sender()))
        .and_then(|event| event.event_id().map(ToString::to_string))
}
