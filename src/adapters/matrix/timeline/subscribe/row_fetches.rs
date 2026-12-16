use std::ops::ControlFlow;
use std::sync::Arc;

use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::timeline::{Timeline, TimelineItem};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use super::enrichment::{
    MEMBER_BATCHES, enrich_message, fetches_unasked, spawn_emoji_downloads, spawn_member_fetch,
    spawn_quoted_profile_lookups, spawn_reveals, spawn_thumbnail_fetch,
};
use super::{bundled, reconverted_row, refresh_row};
use crate::adapters::matrix::media::ThumbnailRequest;
use crate::adapters::matrix::message_profile::StoredProfile;
use crate::adapters::matrix::timeline::TimelineContext;
use crate::adapters::matrix::timeline::convert::{
    event_media, involves, quotes_any_of, reacted_with,
};
use crate::adapters::matrix::timeline::diff::stamp_read_marks;
use crate::adapters::matrix::timeline::emoji_files::Settled;
use crate::adapters::matrix::timeline::filter::TimelineItems;
use crate::adapters::matrix::timeline::members::{Arrived, Batch, Need};
use crate::domain::message::TimelineMessage;
use crate::domain::timeline::{TimelinePatch, TimelineUpdate};

const SETTLED_IMAGES: usize = 8;

const REVEALED_ROWS: usize = 4;

const QUOTED_PROFILES: usize = 8;

pub(super) enum Fetched {
    Members(Batch),
    Image(Settled),
    Revealed(OwnedEventId),
    QuotedProfile(OwnedEventId, StoredProfile),
}

pub(super) struct RowFetches {
    members_tx: mpsc::Sender<Batch>,
    members_rx: mpsc::Receiver<Batch>,
    images_tx: mpsc::Sender<Settled>,
    images_rx: mpsc::Receiver<Settled>,
    revealed_tx: mpsc::Sender<OwnedEventId>,
    revealed_rx: mpsc::Receiver<OwnedEventId>,
    quoted_tx: mpsc::Sender<(OwnedEventId, StoredProfile)>,
    quoted_rx: mpsc::Receiver<(OwnedEventId, StoredProfile)>,
}

impl RowFetches {
    pub(super) fn new() -> Self {
        let (members_tx, members_rx) = mpsc::channel(MEMBER_BATCHES);
        let (images_tx, images_rx) = mpsc::channel(SETTLED_IMAGES);
        let (revealed_tx, revealed_rx) = mpsc::channel(REVEALED_ROWS);
        let (quoted_tx, quoted_rx) = mpsc::channel(QUOTED_PROFILES);
        Self {
            members_tx,
            members_rx,
            images_tx,
            images_rx,
            revealed_tx,
            revealed_rx,
            quoted_tx,
            quoted_rx,
        }
    }

    pub(super) fn spawn(
        &self,
        ctx: &TimelineContext<'_>,
        timeline: &Arc<Timeline>,
        side_tasks: &mut JoinSet<()>,
    ) {
        spawn_member_fetch(ctx, timeline.room(), side_tasks, &self.members_tx);
        spawn_emoji_downloads(ctx, side_tasks, &self.images_tx);
        spawn_reveals(ctx, timeline, side_tasks, &self.revealed_tx);
        spawn_quoted_profile_lookups(ctx, timeline.room(), side_tasks, &self.quoted_tx);
    }

    pub(super) async fn next(&mut self) -> Option<Fetched> {
        tokio::select! {
            Some(batch) = self.members_rx.recv() => Some(Fetched::Members(batch)),
            Some(settled) = self.images_rx.recv() => Some(Fetched::Image(settled)),
            Some(event_id) = self.revealed_rx.recv() => Some(Fetched::Revealed(event_id)),
            Some((event_id, stored)) = self.quoted_rx.recv() => {
                Some(Fetched::QuotedProfile(event_id, stored))
            }
            else => None,
        }
    }
}

pub(super) fn fetched_patch(
    items: &mut TimelineItems,
    fetched: Fetched,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    match fetched {
        Fetched::Members(batch) => member_patch(items, &ctx.members.record(batch), ctx),
        Fetched::Image(settled) => image_patch(items, settled, ctx),
        Fetched::Revealed(event_id) => revealed_patch(items, &event_id, ctx),
        Fetched::QuotedProfile(event_id, stored) => {
            quoted_profile_patch(items, &event_id, stored, ctx)
        }
    }
}

fn quoted_profile_patch(
    items: &mut TimelineItems,
    event_id: &EventId,
    stored: StoredProfile,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    ctx.quotes.learn_stored(event_id, stored);
    let learnt = ctx.quotes.take_learnt_profiles();
    if learnt.is_empty() {
        return None;
    }
    bundled(reconvert_rows(items, ctx, |item, _| {
        quotes_any_of(item, &learnt, ctx)
    }))
}

fn member_patch(
    items: &mut TimelineItems,
    arrived: &Arrived,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    if arrived.users.is_empty() {
        return None;
    }
    let mut batch = reconvert_rows(items, ctx, |item, message| {
        involves(item, message, arrived, &ctx.members.names)
    });
    if matches!(arrived.need, Need::Name) {
        stamp_read_marks(items, &mut batch, ctx);
    }
    bundled(batch)
}

fn image_patch(
    items: &mut TimelineItems,
    settled: Settled,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    let mxc = ctx.emoji_files.record(settled);
    bundled(reconvert_rows(items, ctx, |item, message| {
        reacted_with(item, &mxc)
            || message.is_some_and(|message| message.body_emoji.contains_key(&mxc))
    }))
}

fn revealed_patch(
    items: &mut TimelineItems,
    event_id: &EventId,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    let patch = reconverted_row(items, event_id, ctx)?;
    let raw_index = items.position_of_event(event_id)?;
    if let Some((item, message)) = items.rendered_from(raw_index).next() {
        enrich_message(item, message, ctx);
    }
    Some(patch)
}

pub(super) async fn send_patch(
    ctx: &TimelineContext<'_>,
    patch: Option<TimelinePatch>,
) -> ControlFlow<()> {
    let Some(patch) = patch else {
        return ControlFlow::Continue(());
    };
    match ctx.timeline_tx.send(TimelineUpdate::patch(patch)).await {
        Ok(()) => ControlFlow::Continue(()),
        Err(_) => ControlFlow::Break(()),
    }
}

pub(super) async fn load_row_media(
    event_id: &str,
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    let Ok(event_id) = OwnedEventId::try_from(event_id) else {
        return;
    };
    let wanted = items
        .position_of_event(&event_id)
        .and_then(|raw_index| Some((items.items().get(raw_index)?, items.message_at(raw_index)?)))
        .and_then(|(item, message)| {
            let request = ThumbnailRequest::of(message, event_media(item, ctx))?;
            Some((message.clone(), request))
        });
    let Some((message, request)) = wanted else {
        tracing::debug!(%event_id, "no media to load in that row");
        return;
    };
    tracing::debug!(%event_id, "loading media you asked for");
    ctx.media.admit(request.content.clone());
    refresh_row(items, &event_id, ctx).await;
    spawn_thumbnail_fetch(ctx, &message, request);
}

pub(super) async fn recheck_media(items: &mut TimelineItems, ctx: &TimelineContext<'_>) {
    let rows = reconvert_rows(items, ctx, |_, message| {
        message
            .is_some_and(|message| message.body.media().is_some() || message.body.audio().is_some())
    });
    tracing::debug!(rows = rows.len(), "asking every media row again");
    if send_patch(ctx, bundled(rows)).await.is_break() {
        return;
    }
    for (item, message) in items.rendered_from(0) {
        let request = ThumbnailRequest::of(message, event_media(item, ctx))
            .filter(|request| fetches_unasked(message, request, ctx.media));
        if let Some(request) = request {
            spawn_thumbnail_fetch(ctx, message, request);
        }
    }
}

pub(super) fn reconvert_rows(
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
    involved: impl Fn(&TimelineItem, Option<&TimelineMessage>) -> bool,
) -> Vec<TimelinePatch> {
    let rows: Vec<usize> = items
        .items()
        .iter()
        .enumerate()
        .filter(|(raw_index, item)| involved(item, items.message_at(*raw_index)))
        .map(|(raw_index, _)| raw_index)
        .collect();
    let mut patches: Vec<TimelinePatch> = Vec::new();
    for raw_index in rows {
        if let Some(message) = items.reconvert(raw_index, ctx) {
            patches.push(TimelinePatch::Set {
                index: items.msg_index_at(raw_index),
                message,
            });
        }
    }
    patches
}
