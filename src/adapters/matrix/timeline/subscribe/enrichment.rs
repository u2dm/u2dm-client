use std::collections::HashSet;
use std::sync::Arc;

use matrix_sdk::ruma::OwnedEventId;
use matrix_sdk::ruma::events::relation::RelationType;
use matrix_sdk::{Client, Room};
use matrix_sdk_ui::timeline::{EventTimelineItem, Timeline, TimelineItem};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tracing::Instrument;

use crate::adapters::matrix::media::{AvatarRequest, MediaService, ThumbnailRequest};
use crate::adapters::matrix::message_profile::{StoredProfile, profile_of_versions};
use crate::adapters::matrix::profile::GlobalProfileCache;
use crate::adapters::matrix::timeline::convert::{encrypted_avatar_source, event_media};
use crate::adapters::matrix::timeline::emoji_files::{Settled, download_emoji_files};
use crate::adapters::matrix::timeline::members::{Batch, resolve_members};
use crate::adapters::matrix::timeline::quotes::Quotes;
use crate::adapters::matrix::timeline::refused::reveal;
use crate::adapters::matrix::timeline::{EnrichmentClaim, EnrichmentPool, TimelineContext};
use crate::domain::media::{AvatarImage, ContentKey, ThumbnailOutcome};
use crate::domain::message::TimelineMessage;
use crate::domain::timeline::{EnrichmentDelta, TimelinePatch, TimelineUpdate};

pub(super) const REPLY_FETCH_INFLIGHT: usize = 4;

pub(super) const MEMBER_BATCHES: usize = 4;

fn needs_pronouns(msg: &TimelineMessage, profiles: &GlobalProfileCache) -> bool {
    !msg.is_own && msg.profile_name().is_none() && profiles.needs_fetch(&msg.sender)
}

pub(super) fn fetches_unasked(
    msg: &TimelineMessage,
    request: &ThumbnailRequest,
    media: &MediaService,
) -> bool {
    media.needs_thumbnail_download(&request.content)
        && (msg.is_own || !media.withholds(&request.content))
}

fn avatar_request(
    item: &TimelineItem,
    msg: &TimelineMessage,
    ctx: &TimelineContext<'_>,
) -> Option<AvatarRequest> {
    let avatar = msg
        .shown_avatar()
        .filter(|avatar| ctx.media.needs_avatar_download(avatar))?;
    Some(match avatar {
        AvatarImage::Mxc(mxc) => AvatarRequest::Mxc(mxc),
        AvatarImage::Encrypted(content) => {
            let source = encrypted_avatar_source(item, &content, ctx)?;
            AvatarRequest::Encrypted { content, source }
        }
    })
}

struct EnrichmentJob {
    unique_id: String,
    thumbnail: Option<ThumbnailRequest>,
    sender_avatar: Option<AvatarRequest>,
    pronouns_of: Option<String>,
}

impl EnrichmentJob {
    fn of(item: &TimelineItem, msg: &TimelineMessage, ctx: &TimelineContext<'_>) -> Self {
        let media = ctx.media;
        Self {
            unique_id: msg.unique_id.clone(),
            thumbnail: ThumbnailRequest::of(msg, event_media(item, ctx))
                .filter(|request| fetches_unasked(msg, request, media)),
            sender_avatar: avatar_request(item, msg, ctx),
            pronouns_of: needs_pronouns(msg, ctx.profiles).then(|| msg.sender.clone()),
        }
    }

    fn has_work(&self) -> bool {
        self.thumbnail.is_some() || self.sender_avatar.is_some() || self.pronouns_of.is_some()
    }

    async fn fetch_thumbnail(&self, client: &Client, media: &MediaService) -> ThumbnailOutcome {
        match &self.thumbnail {
            Some(request) => media.enrich_thumbnail(client, request).await,
            None => ThumbnailOutcome::Unchanged,
        }
    }

    async fn fetch_avatar(&self, client: &Client, media: &MediaService) -> Option<AvatarImage> {
        let request = self.sender_avatar.as_ref()?;
        media.enrich_avatar(client, request).await
    }

    async fn resolve_pronouns(
        &self,
        client: &Client,
        profiles: &GlobalProfileCache,
    ) -> Option<Vec<String>> {
        let sender = self.pronouns_of.as_deref()?;
        let resolved = profiles.resolve(client, sender).await;
        (!resolved.is_empty()).then_some(resolved)
    }

    fn thumbnail_content(&self) -> Option<ContentKey> {
        self.thumbnail
            .as_ref()
            .map(|request| request.content.clone())
    }
}

fn spawn_enrichment(ctx: &TimelineContext<'_>, job: EnrichmentJob, claim: EnrichmentClaim) {
    let client = ctx.client.clone();
    let media = Arc::clone(ctx.media);
    let profiles = Arc::clone(ctx.profiles);
    let inflight = Arc::clone(&ctx.enrich.inflight);
    let semaphore = Arc::clone(&ctx.enrich.semaphore);
    let EnrichmentClaim {
        revision,
        fingerprint,
        cancel: token,
    } = claim;
    let tx = ctx.timeline_tx.clone();

    let enrichment = async move {
        let work = async {
            let _permit = semaphore.acquire().await.ok()?;
            let (thumbnail, avatar, pronouns) = tokio::join!(
                job.fetch_thumbnail(&client, &media),
                job.fetch_avatar(&client, &media),
                job.resolve_pronouns(&client, &profiles),
            );
            Some(EnrichmentDelta {
                unique_id: job.unique_id.clone(),
                thumbnail_content: job.thumbnail_content(),
                fingerprint,
                thumbnail,
                avatar,
                pronouns,
            })
        };

        let delta = token.run_until_cancelled(work).await.flatten();

        EnrichmentPool::finish(&inflight, &job.unique_id, revision);

        if let Some(delta) = delta
            && !delta.is_noop()
        {
            drop(
                tx.send(TimelineUpdate::patch(TimelinePatch::Enrich(delta)))
                    .await,
            );
        }
    };
    ctx.enrich.tracker.spawn(enrichment.in_current_span());
}

pub(in crate::adapters::matrix::timeline) fn enrich_message(
    item: &TimelineItem,
    msg: &TimelineMessage,
    ctx: &TimelineContext<'_>,
) {
    let job = EnrichmentJob::of(item, msg, ctx);
    let claim = ctx
        .enrich
        .claim(&msg.unique_id, msg.enrichment_fingerprint(), job.has_work());
    if let Some(claim) = claim {
        spawn_enrichment(ctx, job, claim);
    }
}

pub(in crate::adapters::matrix::timeline) fn enrich_messages<'a>(
    rendered: impl Iterator<Item = (&'a TimelineItem, &'a TimelineMessage)>,
    ctx: &TimelineContext<'_>,
) {
    for (item, msg) in rendered {
        enrich_message(item, msg, ctx);
    }
}

pub(super) fn spawn_thumbnail_fetch(
    ctx: &TimelineContext<'_>,
    msg: &TimelineMessage,
    request: ThumbnailRequest,
) {
    let client = ctx.client.clone();
    let media = Arc::clone(ctx.media);
    let semaphore = Arc::clone(&ctx.enrich.semaphore);
    let token = ctx.enrich.token.clone();
    let tx = ctx.timeline_tx.clone();
    let unique_id = msg.unique_id.clone();
    let fingerprint = msg.enrichment_fingerprint();
    let fetch = async move {
        let download = async {
            let _permit = semaphore.acquire().await.ok()?;
            Some(media.enrich_thumbnail(&client, &request).await)
        };
        let Some(thumbnail) = token.run_until_cancelled(download).await.flatten() else {
            return;
        };
        let delta = EnrichmentDelta {
            unique_id,
            thumbnail_content: Some(request.content),
            fingerprint,
            thumbnail,
            avatar: None,
            pronouns: None,
        };
        drop(
            tx.send(TimelineUpdate::patch(TimelinePatch::Enrich(delta)))
                .await,
        );
    };
    ctx.enrich.tracker.spawn(fetch.in_current_span());
}

pub(super) fn spawn_quote_fetches(
    items: &[Arc<TimelineItem>],
    timeline: &Arc<Timeline>,
    quotes: &Quotes,
    fetched: &mut HashSet<OwnedEventId>,
    reply_limit: &Arc<Semaphore>,
    side_tasks: &mut JoinSet<()>,
) {
    for item in items {
        let Some(event) = item.as_event().filter(|event| keeps_fetched_quote(event)) else {
            continue;
        };
        let Some(details) = event.content().in_reply_to() else {
            continue;
        };
        if !details.event.is_unavailable() || quotes.holds(&details.event_id) {
            continue;
        }
        let Some(reply) = event.event_id().map(ToOwned::to_owned) else {
            continue;
        };
        if !fetched.insert(details.event_id.clone()) {
            continue;
        }
        let timeline = Arc::clone(timeline);
        let reply_limit = Arc::clone(reply_limit);
        let fetch = async move {
            let Ok(_permit) = reply_limit.acquire().await else {
                return;
            };
            if let Err(e) = timeline.fetch_details_for_event(&reply).await {
                tracing::debug!("failed to fetch reply details: {e}");
            }
        };
        side_tasks.spawn(fetch.in_current_span());
    }
}

fn keeps_fetched_quote(reply: &EventTimelineItem) -> bool {
    reply.content().as_message().is_some()
}

pub(super) fn spawn_member_fetch(
    ctx: &TimelineContext<'_>,
    room: &Room,
    side_tasks: &mut JoinSet<()>,
    batches: &mpsc::Sender<Batch>,
) {
    let wanted = ctx.members.take_wanted();
    if wanted.is_empty() {
        return;
    }
    let room = room.clone();
    let client = ctx.client.clone();
    let media = Arc::clone(ctx.media);
    let batches = batches.clone();
    let resolve = async move {
        resolve_members(&room, &client, &media, wanted, &batches).await;
    };
    side_tasks.spawn(resolve.in_current_span());
}

pub(super) fn spawn_emoji_downloads(
    ctx: &TimelineContext<'_>,
    side_tasks: &mut JoinSet<()>,
    settled: &mpsc::Sender<Settled>,
) {
    let wanted = ctx.emoji_files.take_wanted();
    if wanted.is_empty() {
        return;
    }
    let client = ctx.client.clone();
    let media = Arc::clone(ctx.media);
    let settled = settled.clone();
    let download = async move {
        download_emoji_files(&client, &media, wanted, &settled).await;
    };
    side_tasks.spawn(download.in_current_span());
}

pub(super) fn spawn_quoted_profile_lookups(
    ctx: &TimelineContext<'_>,
    room: &Room,
    side_tasks: &mut JoinSet<()>,
    stored: &mpsc::Sender<(OwnedEventId, StoredProfile)>,
) {
    let wanted = ctx.quotes.take_wanted_profiles();
    if wanted.is_empty() {
        return;
    }
    let room = room.clone();
    let stored = stored.clone();
    let look_up = async move {
        let Ok((cache, _drop_handles)) = room.event_cache().await else {
            return;
        };
        for event_id in wanted {
            let found = cache
                .find_event_with_relations(&event_id, Some(vec![RelationType::Replacement]))
                .await;
            let Ok(Some((original, edits))) = found else {
                continue;
            };
            let profile = profile_of_versions(&original, &edits);
            if stored.send((event_id, profile)).await.is_err() {
                return;
            }
        }
    };
    side_tasks.spawn(look_up.in_current_span());
}

pub(super) fn spawn_reveals(
    ctx: &TimelineContext<'_>,
    timeline: &Arc<Timeline>,
    side_tasks: &mut JoinSet<()>,
    changed_rows: &mpsc::Sender<OwnedEventId>,
) {
    for wanted in ctx.refused.take_wanted() {
        let matrix = Arc::clone(ctx.matrix);
        let timeline = Arc::clone(timeline);
        let refused = Arc::clone(ctx.refused);
        let changed_rows = changed_rows.clone();
        let timeline_tx = ctx.timeline_tx.clone();
        let show = async move {
            if let Err(e) = reveal(wanted, &matrix, &timeline, &refused, &changed_rows).await {
                tracing::warn!("a refused message could not be shown: {e}");
                drop(timeline_tx.send(TimelineUpdate::ShowRefusedFailed).await);
            }
        };
        side_tasks.spawn(show.in_current_span());
    }
}
