mod enrichment;
mod far_unread;
mod lookback;
mod lookups;
mod opening;
mod reactions;
mod read_marks;
mod rejoin;
mod row_fetches;
mod thread;
mod thread_cache;

use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::Arc;

use futures_util::StreamExt;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::eyeball_im::VectorDiff;
use matrix_sdk_ui::timeline::{EventTimelineItem, Timeline, TimelineItem};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tracing::Instrument;

use self::enrichment::{REPLY_FETCH_INFLIGHT, spawn_quote_fetches};
pub(super) use self::enrichment::{enrich_message, enrich_messages};
use self::lookups::{report_audio, report_jump, report_media, report_readers, report_source};
use self::opening::{ItemUpdates, Opened, OpenedTimeline, open_timeline};
use self::reactions::toggle_reaction;
use self::rejoin::{Rejoins, drops_every_row};
use self::row_fetches::{
    Fetched, RowFetches, fetched_patch, load_row_media, recheck_media, reconvert_rows, send_patch,
};
use self::thread::{Missed, ShownThread, next_missed};
use super::commands::Commands;
use super::convert::{quotes_any_of, quotes_one_of};
use super::diff::{apply_diff, stamp_editable_polls, stamp_read_marks};
use super::edits::DiscardedEdits;
use super::emoji_files::EmojiFiles;
use super::filter::TimelineItems;
use super::local_profiles::LocalProfiles;
use super::members::Members;
use super::missing_keys::MissingKeys;
use super::poll_ends::EndingPolls;
use super::quotes::Quotes;
use super::receipts::ReceiptLane;
use super::refused::RefusedMessages;
use super::row_ids::RowIds;
use super::rowless_sends::{RowlessSendEvent, RowlessSendGuard};
use super::undecrypted::UndecryptedResponses;
use super::{EnrichmentPool, TimelineContext, polls};
use crate::adapters::matrix::profile::GlobalProfileCache;
use crate::adapters::matrix::session::{ClientHandle, known_room};
use crate::domain::room::RoomId;
use crate::domain::settings::RowFilter;
use crate::domain::timeline::{
    Freshness, PaginationDirection, PaginationOutcome, TimelineCommand, TimelineFocus,
    TimelinePatch, TimelineUpdate,
};
use crate::domain::viewport::PAGINATION_BATCH_SIZE;
use crate::error::{AppError, Result};

async fn send_initial_timeline(
    initial_items: Vec<Arc<TimelineItem>>,
    rows: RowFilter,
    older: PaginationOutcome,
    ctx: &TimelineContext<'_>,
    room_id: &RoomId,
) -> Option<TimelineItems> {
    let raw_items = initial_items.len();
    let (items, messages) = TimelineItems::load(initial_items, rows, ctx);
    tracing::info!(
        raw_items,
        messages = messages.len(),
        %room_id,
        "timeline loaded"
    );
    enrich_messages(items.rendered_from(0), ctx);
    ctx.timeline_tx
        .send(TimelineUpdate::patch(TimelinePatch::Reset(messages)))
        .await
        .ok()?;
    ctx.timeline_tx
        .send(TimelineUpdate::Pagination {
            direction: PaginationDirection::Backwards,
            outcome: older,
        })
        .await
        .ok()?;
    Some(items)
}

fn process_diffs(
    items: &mut TimelineItems,
    diffs: Vec<VectorDiff<Arc<TimelineItem>>>,
    ctx: &TimelineContext<'_>,
) -> Option<TimelineUpdate> {
    tracing::debug!(num_diffs = diffs.len(), "processing incoming diffs");
    let earlier = items.items().to_vec();
    let mut batch = Vec::new();
    for diff in diffs {
        apply_diff(items, diff, &mut batch, ctx);
    }
    tracing::debug!(patches = batch.len(), "diffs produced patches");
    rows_changed(items, &earlier, batch, ctx)
}

fn rows_changed(
    items: &mut TimelineItems,
    earlier: &[Arc<TimelineItem>],
    mut batch: Vec<TimelinePatch>,
    ctx: &TimelineContext<'_>,
) -> Option<TimelineUpdate> {
    let arrivals = items.arrivals_since(earlier);
    let learnt = ctx.quotes.take_learnt();
    let learnt_profiles = ctx.quotes.take_learnt_profiles();
    if !learnt.is_empty() || !learnt_profiles.is_empty() {
        batch.extend(reconvert_rows(items, ctx, |item, _| {
            quotes_one_of(item, &learnt) || quotes_any_of(item, &learnt_profiles, ctx)
        }));
    }
    stamp_editable_polls(items, &mut batch, ctx);
    stamp_read_marks(items, &mut batch, ctx);
    let result = bundled(batch);
    tracing::debug!(
        produced = result.is_some(),
        label = result.as_ref().map(TimelinePatch::label),
        new_messages = arrivals.new_messages,
        from_others = arrivals.from_others,
        "process_diffs result"
    );
    result.map(|patch| TimelineUpdate::Patch {
        patch: Box::new(patch),
        arrivals,
    })
}

fn reconverted_row(
    items: &mut TimelineItems,
    event_id: &EventId,
    ctx: &TimelineContext<'_>,
) -> Option<TimelinePatch> {
    let raw_index = items.position_of_event(event_id)?;
    let message = items.reconvert(raw_index, ctx)?;
    Some(TimelinePatch::Set {
        index: items.msg_index_at(raw_index),
        message,
    })
}

async fn refresh_row(items: &mut TimelineItems, event_id: &EventId, ctx: &TimelineContext<'_>) {
    if let Some(patch) = reconverted_row(items, event_id, ctx) {
        drop(ctx.timeline_tx.send(TimelineUpdate::patch(patch)).await);
    }
}

async fn reclassify(items: &mut TimelineItems, rows: RowFilter, ctx: &TimelineContext<'_>) {
    let mut batch = items.reclassify(rows, ctx);
    if batch.is_empty() {
        return;
    }
    stamp_read_marks(items, &mut batch, ctx);
    tracing::debug!(
        patches = batch.len(),
        "the timeline rows follow a new filter"
    );
    drop(
        ctx.timeline_tx
            .send(TimelineUpdate::patch(TimelinePatch::Batch(batch)))
            .await,
    );
}

async fn settle_rowless_send(
    sends: &mut RowlessSendGuard,
    event: RowlessSendEvent,
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
) {
    if let Some(poll) = sends.settle(event, ctx.timeline_tx).await {
        refresh_row(items, &poll, ctx).await;
    }
    let changed = ctx.local_profiles.take_changed();
    if changed.is_empty() {
        return;
    }
    let patches = reconvert_rows(items, ctx, |item, _| {
        item.as_event()
            .and_then(EventTimelineItem::transaction_id)
            .is_some_and(|transaction_id| changed.contains(transaction_id.as_str()))
    });
    if let Some(patch) = bundled(patches) {
        drop(ctx.timeline_tx.send(TimelineUpdate::patch(patch)).await);
    }
}

async fn handle_timeline_command(
    cmd: TimelineCommand,
    timeline: &Timeline,
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
    sends: &RowlessSendGuard,
) {
    let timeline_tx = ctx.timeline_tx;
    let (direction, outcome) = match cmd {
        TimelineCommand::PaginateBackwards => (
            PaginationDirection::Backwards,
            paginate_backwards(timeline).await,
        ),
        TimelineCommand::PaginateForwards => (
            PaginationDirection::Forwards,
            paginate_forwards(timeline).await,
        ),
        TimelineCommand::MarkRead(visibility) => {
            ctx.receipts.mark_read(timeline, visibility).await;
            return;
        }
        TimelineCommand::JumpTo(event_id) => {
            report_jump(event_id, items, timeline_tx).await;
            return;
        }
        TimelineCommand::ToggleReaction {
            event_id,
            key,
            shortcode,
        } => {
            toggle_reaction(timeline, &event_id, &key, shortcode.as_deref()).await;
            return;
        }
        TimelineCommand::VotePoll {
            event_id,
            answer_id,
        } => {
            polls::vote(timeline, items, &event_id, &answer_id, timeline_tx).await;
            return;
        }
        TimelineCommand::EndPoll { event_id } => {
            if let Some(poll) = polls::end(timeline, items, &event_id, sends, timeline_tx).await {
                refresh_row(items, &poll, ctx).await;
            }
            return;
        }
        TimelineCommand::EditPoll { event_id, draft } => {
            polls::edit(timeline, items, &event_id, &draft, timeline_tx).await;
            return;
        }
        TimelineCommand::LocateAudio { request, lookup } => {
            report_audio(request, &lookup, items, ctx).await;
            return;
        }
        TimelineCommand::LocateMedia { request, lookup } => {
            report_media(request, &lookup, items, ctx).await;
            return;
        }
        TimelineCommand::LocateSource { request, event_id } => {
            report_source(request, &event_id, items, ctx).await;
            return;
        }
        TimelineCommand::LocateReaders { request, event_id } => {
            report_readers(request, &event_id, items, ctx).await;
            return;
        }
        TimelineCommand::LoadMedia { event_id } => {
            load_row_media(&event_id, items, ctx).await;
            return;
        }
        TimelineCommand::ShowRefused { event_id } => {
            ctx.refused.want(&event_id, items);
            return;
        }
        TimelineCommand::RecheckMedia => {
            recheck_media(items, ctx).await;
            return;
        }
        TimelineCommand::Reclassify(rows) => {
            reclassify(items, rows, ctx).await;
            return;
        }
    };

    if timeline_tx
        .send(TimelineUpdate::Pagination { direction, outcome })
        .await
        .is_err()
    {
        tracing::debug!("timeline update channel closed");
    }
}

async fn run_command(
    command: TimelineCommand,
    commands: &Commands,
    timeline: &Timeline,
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
    sends: &RowlessSendGuard,
) {
    if command.sends_an_event() {
        handle_timeline_command(command, timeline, items, ctx, sends).await;
        return;
    }
    tokio::select! {
        biased;
        () = commands.closed() => {
            tracing::debug!("the timeline closed during a command, abandoning it");
        }
        () = handle_timeline_command(command, timeline, items, ctx, sends) => {}
    }
}

async fn hand_over_event_sends(
    commands: &mut Commands,
    timeline: &Timeline,
    items: &mut TimelineItems,
    ctx: &TimelineContext<'_>,
    sends: &mut RowlessSendGuard,
) {
    let mut handed_over = 0_usize;
    for command in commands.close_and_take_event_sends() {
        handle_timeline_command(command, timeline, items, ctx, sends).await;
        handed_over += 1;
    }
    sends.report_unsent_ends(ctx.timeline_tx).await;
    tracing::debug!(
        handed_over,
        "the closed timeline handed over its queued event sends"
    );
}

async fn paginate_backwards(timeline: &Timeline) -> PaginationOutcome {
    tracing::debug!("paginating backwards");
    match timeline.paginate_backwards(PAGINATION_BATCH_SIZE).await {
        Ok(hit_start) => {
            tracing::debug!(hit_start, "paginated backwards");
            PaginationOutcome::Completed { hit_end: hit_start }
        }
        Err(e) => {
            tracing::warn!("backward pagination failed: {e}");
            PaginationOutcome::Failed
        }
    }
}

async fn paginate_forwards(timeline: &Timeline) -> PaginationOutcome {
    tracing::debug!("paginating forwards");
    match timeline.paginate_forwards(PAGINATION_BATCH_SIZE).await {
        Ok(hit_end) => {
            tracing::debug!(hit_end, "paginated forwards");
            PaginationOutcome::Completed { hit_end }
        }
        Err(e) => {
            tracing::warn!("forward pagination failed: {e}");
            PaginationOutcome::Failed
        }
    }
}

pub(crate) struct Opening<'a> {
    pub(crate) room_id: &'a RoomId,
    pub(crate) focus: &'a TimelineFocus,
    pub(crate) rows: RowFilter,
}

pub(crate) async fn subscribe_timeline(
    matrix: &Arc<ClientHandle>,
    profiles: &Arc<GlobalProfileCache>,
    opening: Opening<'_>,
    timeline_tx: mpsc::Sender<TimelineUpdate>,
    commands: Commands,
) -> Result<()> {
    let Opening {
        room_id,
        focus,
        rows,
    } = opening;
    let client = matrix.client().await?;
    let media = matrix.media();
    let room = known_room(&client, room_id)?;
    let ending = Arc::new(EndingPolls::default());
    let discarded = Arc::new(DiscardedEdits::default());
    let local_profiles = Arc::new(LocalProfiles::default());
    let opening = async {
        let sends = RowlessSendGuard::watch(
            room.clone(),
            Arc::clone(&ending),
            Arc::clone(&discarded),
            Arc::clone(&local_profiles),
            &timeline_tx,
        )
        .await;
        media.ensure_dirs().await;
        let opened = open_timeline(&room, focus, &timeline_tx).await?;
        Ok::<_, AppError>((sends, opened))
    };
    let (sends, opened) = tokio::select! {
        biased;
        () = commands.closed() => return Ok(()),
        opened = opening => opened?,
    };
    let Opened {
        timeline:
            OpenedTimeline {
                timeline,
                items: initial_items,
                updates,
                older,
            },
        unread,
        thread,
    } = opened;

    tracing::debug!(
        ?unread,
        items = initial_items.len(),
        %room_id,
        "resolved the read position"
    );
    if unread.is_unresolved() {
        drop(timeline_tx.send(TimelineUpdate::UnreadUnresolved).await);
    }

    let own_user_id = client.user_id().map(ToString::to_string);
    let first_unread = unread.first_unread(&initial_items, client.user_id(), rows);
    let enrich = EnrichmentPool::new();
    let receipts = ReceiptLane::spawn(thread.is_none().then(|| Arc::clone(&timeline)));
    let members = Arc::new(Members::default());
    let emoji_files = EmojiFiles::default();
    let undecrypted = UndecryptedResponses::default();
    let refused = Arc::new(RefusedMessages::default());
    let row_ids = RowIds::default();
    let quotes = Quotes::default();
    let ctx = TimelineContext {
        matrix,
        client: &client,
        media,
        profiles,
        members: &members,
        emoji_files: &emoji_files,
        ending: &ending,
        undecrypted: &undecrypted,
        refused: &refused,
        discarded: &discarded,
        row_ids: &row_ids,
        quotes: &quotes,
        local_profiles: &local_profiles,
        own_user_id: own_user_id.as_deref(),
        focused: !focus.is_live(),
        first_unread: first_unread.as_deref(),
        timeline_tx: &timeline_tx,
        enrich: &enrich,
        receipts: &receipts,
    };

    let Some(items) = send_initial_timeline(initial_items, rows, older, &ctx, room_id).await else {
        return Ok(());
    };

    if let Some(target) = focus.target() {
        report_jump(target.to_owned(), &items, &timeline_tx).await;
    }
    if let Some(thread) = &thread {
        report_freshness(Freshness::UpToDate, thread.freshness(), &timeline_tx).await;
    }

    let shown = ShownTimeline {
        timeline,
        items,
        updates,
        rejoins: Rejoins::of(focus),
        thread,
    };
    Box::pin(run_timeline_loop(&ctx, shown, sends, commands)).await
}

async fn report_freshness(
    shown: Freshness,
    now: Freshness,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) {
    if now != shown {
        drop(timeline_tx.send(TimelineUpdate::Freshness(now)).await);
    }
}

fn bundled(mut patches: Vec<TimelinePatch>) -> Option<TimelinePatch> {
    match patches.len() {
        0 => None,
        1 => patches.pop(),
        _ => Some(TimelinePatch::Batch(patches)),
    }
}

struct ShownTimeline {
    timeline: Arc<Timeline>,
    items: TimelineItems,
    updates: ItemUpdates,
    rejoins: Rejoins,
    thread: Option<ShownThread>,
}

enum Followed {
    SameTimeline,
    NewTimeline,
    ThreadDropped,
}

impl ShownTimeline {
    async fn follow(
        &mut self,
        diffs: Vec<VectorDiff<Arc<TimelineItem>>>,
        commands: &Commands,
        ctx: &TimelineContext<'_>,
    ) -> ControlFlow<Result<()>, Followed> {
        let drops_rows = drops_every_row(self.items.items(), &diffs);
        if let Some(thread) = &self.thread {
            if drops_rows || thread.lets_others_in(&diffs) {
                return ControlFlow::Continue(Followed::ThreadDropped);
            }
        } else if drops_rows {
            return self.rejoin(commands, ctx).await;
        }
        if let Some(update) = process_diffs(&mut self.items, diffs, ctx)
            && ctx.timeline_tx.send(update).await.is_err()
        {
            return ControlFlow::Break(Ok(()));
        }
        ControlFlow::Continue(Followed::SameTimeline)
    }

    async fn rejoin(
        &mut self,
        commands: &Commands,
        ctx: &TimelineContext<'_>,
    ) -> ControlFlow<Result<()>, Followed> {
        let loading = Box::pin(self.rejoins.load_rows_again(&self.timeline, &self.items));
        let loaded = tokio::select! {
            biased;
            () = commands.closed() => return ControlFlow::Break(Ok(())),
            loaded = loading => loaded,
        };
        let opened = match loaded {
            Ok(opened) => opened,
            Err(open_anew) => return ControlFlow::Break(Err(open_anew)),
        };
        ctx.receipts.follow(&opened.timeline);
        self.timeline = opened.timeline;
        self.updates = opened.updates;
        merge_rows(&mut self.items, opened.items, opened.older, ctx).await;
        ControlFlow::Continue(Followed::NewTimeline)
    }

    async fn load_thread_again(
        self,
        missed: Missed,
        commands: &Commands,
        ctx: &TimelineContext<'_>,
    ) -> Result<Self> {
        let Self {
            timeline,
            mut items,
            updates,
            mut rejoins,
            thread,
        } = self;
        let Some(mut thread) = thread else {
            return Err(AppError::Other("only a thread is loaded again".to_owned()));
        };
        let room = timeline.room().clone();
        drop(timeline);
        drop(updates);
        let rows = items.remote_events();
        let shown_freshness = thread.freshness();
        tracing::info!(?missed, rows = rows.len(), "loading the open thread again");
        let row_id_prefix = rejoins.next_prefix();
        let opened = tokio::select! {
            biased;
            () = commands.closed() => None,
            opened = thread.load_again(missed, &room, &rows, &row_id_prefix) => Some(opened?),
        };
        let OpenedTimeline {
            timeline,
            items: loaded,
            updates,
            older,
        } = match opened {
            Some(opened) => opened,
            None => thread.show_kept(&room, &row_id_prefix).await?,
        };
        merge_rows(&mut items, loaded, older, ctx).await;
        report_freshness(shown_freshness, thread.freshness(), ctx.timeline_tx).await;
        Ok(Self {
            timeline,
            items,
            updates,
            rejoins,
            thread: Some(thread),
        })
    }
}

async fn merge_rows(
    items: &mut TimelineItems,
    loaded: Vec<Arc<TimelineItem>>,
    older: PaginationOutcome,
    ctx: &TimelineContext<'_>,
) {
    let earlier = items.items().to_vec();
    let batch = items.replace(loaded, ctx);
    let rows = rows_changed(items, &earlier, batch, ctx);
    let older = TimelineUpdate::Pagination {
        direction: PaginationDirection::Backwards,
        outcome: older,
    };
    for update in rows.into_iter().chain([older]) {
        if ctx.timeline_tx.send(update).await.is_err() {
            tracing::debug!("timeline update channel closed");
            return;
        }
    }
}

fn spawn_member_sync(timeline: &Arc<Timeline>, side_tasks: &mut JoinSet<()>) {
    let timeline = Arc::clone(timeline);
    side_tasks.spawn(async move { timeline.fetch_members().await }.in_current_span());
}

async fn run_timeline_loop(
    ctx: &TimelineContext<'_>,
    mut shown: ShownTimeline,
    mut sends: RowlessSendGuard,
    mut commands: Commands,
) -> Result<()> {
    let mut side_tasks = JoinSet::new();
    spawn_member_sync(&shown.timeline, &mut side_tasks);
    let mut fetched_quotes: HashSet<OwnedEventId> = HashSet::new();
    let reply_limit = Arc::new(Semaphore::new(REPLY_FETCH_INFLIGHT));
    spawn_quote_fetches(
        shown.items.items(),
        &shown.timeline,
        ctx.quotes,
        &mut fetched_quotes,
        &reply_limit,
        &mut side_tasks,
    );

    let mut row_fetches = RowFetches::new();
    row_fetches.spawn(ctx, &shown.timeline, &mut side_tasks);
    let room_id = shown.timeline.room().room_id().to_owned();
    let mut missing_keys = MissingKeys::new(ctx.client, room_id);

    let ended = loop {
        tokio::select! {
            biased;
            command = commands.recv() => {
                let Some(command) = command else { break Ok(()) };
                run_command(command, &commands, &shown.timeline, &mut shown.items, ctx, &sends).await;
                row_fetches.spawn(ctx, &shown.timeline, &mut side_tasks);
            }
            Some(_) = side_tasks.join_next(), if !side_tasks.is_empty() => {}
            event = sends.next() => {
                settle_rowless_send(&mut sends, event, &mut shown.items, ctx).await;
            }
            Some(fetched) = row_fetches.next() => {
                let new_content = matches!(fetched, Fetched::Revealed(_));
                if send_patch(ctx, fetched_patch(&mut shown.items, fetched, ctx)).await.is_break() {
                    break Ok(());
                }
                if new_content {
                    row_fetches.spawn(ctx, &shown.timeline, &mut side_tasks);
                }
            }
            from_backup = missing_keys.step(ctx.client, shown.items.items()) => {
                from_backup.retry_decryption(&shown.timeline).await;
            }
            missed = next_missed(shown.thread.as_mut()) => {
                side_tasks.shutdown().await;
                shown = shown.load_thread_again(missed, &commands, ctx).await?;
                fetched_quotes.clear();
                spawn_member_sync(&shown.timeline, &mut side_tasks);
                spawn_quote_fetches(shown.items.items(), &shown.timeline, ctx.quotes, &mut fetched_quotes, &reply_limit, &mut side_tasks);
                row_fetches.spawn(ctx, &shown.timeline, &mut side_tasks);
            }
            diffs = shown.updates.next() => {
                let Some(diffs) = diffs else { break Ok(()) };
                match shown.follow(diffs, &commands, ctx).await {
                    ControlFlow::Continue(Followed::SameTimeline) => {}
                    ControlFlow::Continue(Followed::NewTimeline) => {
                        fetched_quotes.clear();
                        spawn_member_sync(&shown.timeline, &mut side_tasks);
                    }
                    ControlFlow::Continue(Followed::ThreadDropped) => {
                        side_tasks.shutdown().await;
                        shown = shown.load_thread_again(Missed::Replies, &commands, ctx).await?;
                        fetched_quotes.clear();
                        spawn_member_sync(&shown.timeline, &mut side_tasks);
                    }
                    ControlFlow::Break(ended) => break ended,
                }
                spawn_quote_fetches(shown.items.items(), &shown.timeline, ctx.quotes, &mut fetched_quotes, &reply_limit, &mut side_tasks);
                row_fetches.spawn(ctx, &shown.timeline, &mut side_tasks);
            }
        }
    };

    ctx.receipts.abandon();
    hand_over_event_sends(
        &mut commands,
        &shown.timeline,
        &mut shown.items,
        ctx,
        &mut sends,
    )
    .await;
    ended
}
