mod commands;
mod convert;
mod deletions;
mod diff;
mod edits;
mod emoji_files;
mod event_filter;
mod filter;
mod identity_hold;
mod local_profiles;
mod members;
mod merge;
mod missing_keys;
mod pinned;
mod poll_ends;
mod polls;
mod quotes;
pub(in crate::adapters::matrix) mod receipts;
mod refused;
mod row_ids;
mod rowless_sends;
mod send_gate;
mod size_limit;
mod source;
mod state_rows;
mod subscribe;
mod undecrypted;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_trait::async_trait;
use matrix_sdk::attachment::AttachmentConfig;
use matrix_sdk::room::reply::{EnforceThread, Reply};
use matrix_sdk::ruma::OwnedEventId;
use matrix_sdk::ruma::events::room::message::{
    AddMentions, MessageType, RoomMessageEventContent, RoomMessageEventContentWithoutRelation,
};
use matrix_sdk::ruma::events::{
    AnyMessageLikeEventContent, Mentions, MessageLikeEventContent, MessageLikeEventType,
};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::send_queue::{LocalEchoContent, SendHandle};
use matrix_sdk::{Client, EncryptionState, Room};
use mime::Mime;
use serde_json::{Map, Value};
use tokio::fs;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

use self::commands::Commands;
use self::edits::DiscardedEdits;
use self::emoji_files::EmojiFiles;
pub(super) use self::identity_hold::refuse_held;
use self::local_profiles::LocalProfiles;
use self::members::Members;
pub(super) use self::pinned::MatrixPinned;
use self::poll_ends::EndingPolls;
use self::quotes::Quotes;
use self::receipts::ReceiptLane;
use self::refused::RefusedMessages;
use self::row_ids::RowIds;
pub(super) use self::send_gate::refuse_unpermitted;
pub(super) use self::size_limit::refuse_oversized;
use self::subscribe::{Opening, subscribe_timeline};
use self::undecrypted::UndecryptedResponses;
use super::attachment;
use super::media::MediaService;
use super::permissions::message_permissions;
use super::profile::GlobalProfileCache;
use super::session::ClientHandle;
use crate::adapters::draft_size::MediaDraft;
use crate::adapters::markdown::{self, Composed, RoomMentions};
use crate::adapters::matrix::requests::in_time;
use crate::adapters::poll_content;
use crate::adapters::sent_profile::SentProfile;
use crate::domain::emote::Emote;
use crate::domain::event_size::Encryption;
use crate::domain::media::OutgoingAttachment;
use crate::domain::message::MessageEdit;
use crate::domain::poll::PollDraft;
use crate::domain::profile_book::SavedProfile;
use crate::domain::room::RoomId;
use crate::domain::settings::RowFilter;
use crate::domain::timeline::{TimelineCommand, TimelineFocus, TimelineUpdate};
use crate::error::{AppError, Result};
use crate::ports::matrix::{AttachmentHandoff, TimelinePort};

const ENRICH_INFLIGHT: usize = 8;
const PRE_QUEUE_LOOKUP_WAIT: Duration = Duration::from_secs(5);
const RELATION_FIELD: &str = "m.relates_to";

pub(super) struct TimelineContext<'a> {
    pub(super) matrix: &'a Arc<ClientHandle>,
    pub(super) client: &'a Client,
    pub(super) media: &'a Arc<MediaService>,
    pub(super) profiles: &'a Arc<GlobalProfileCache>,
    pub(super) members: &'a Arc<Members>,
    pub(super) emoji_files: &'a EmojiFiles,
    pub(super) ending: &'a EndingPolls,
    pub(super) undecrypted: &'a UndecryptedResponses,
    pub(super) refused: &'a Arc<RefusedMessages>,
    pub(super) discarded: &'a DiscardedEdits,
    pub(super) row_ids: &'a RowIds,
    pub(super) quotes: &'a Quotes,
    pub(super) local_profiles: &'a LocalProfiles,
    pub(super) own_user_id: Option<&'a str>,
    pub(super) focused: bool,
    pub(super) first_unread: Option<&'a str>,
    pub(super) timeline_tx: &'a mpsc::Sender<TimelineUpdate>,
    pub(super) enrich: &'a EnrichmentPool,
    pub(super) receipts: &'a ReceiptLane,
}

pub(super) struct InflightEnrichment {
    revision: u64,
    fingerprint: u64,
    cancel: CancellationToken,
}

pub(super) type InflightEntries = HashMap<String, InflightEnrichment>;
pub(super) type InflightMap = Arc<StdMutex<InflightEntries>>;

pub(super) struct EnrichmentClaim {
    pub(super) revision: u64,
    pub(super) fingerprint: u64,
    pub(super) cancel: CancellationToken,
}

pub(super) struct EnrichmentPool {
    pub(super) tracker: TaskTracker,
    pub(super) token: CancellationToken,
    pub(super) inflight: InflightMap,
    pub(super) semaphore: Arc<Semaphore>,
    next_revision: AtomicU64,
}

impl EnrichmentPool {
    pub(super) fn new() -> Self {
        Self {
            tracker: TaskTracker::new(),
            token: CancellationToken::new(),
            inflight: Arc::new(StdMutex::new(HashMap::new())),
            semaphore: Arc::new(Semaphore::new(ENRICH_INFLIGHT)),
            next_revision: AtomicU64::new(0),
        }
    }

    pub(super) fn claim(
        &self,
        unique_id: &str,
        fingerprint: u64,
        has_work: bool,
    ) -> Option<EnrichmentClaim> {
        let Ok(mut inflight) = self.inflight.lock() else {
            return None;
        };

        match inflight.remove(unique_id) {
            Some(same_revision) if same_revision.fingerprint == fingerprint => {
                inflight.insert(unique_id.to_owned(), same_revision);
                return None;
            }
            Some(superseded) => superseded.cancel.cancel(),
            None => {}
        }

        has_work.then(|| self.begin(&mut inflight, unique_id, fingerprint))
    }

    fn begin(
        &self,
        inflight: &mut InflightEntries,
        unique_id: &str,
        fingerprint: u64,
    ) -> EnrichmentClaim {
        let revision = self.next_revision.fetch_add(1, Ordering::Relaxed);
        let cancel = self.token.child_token();
        inflight.insert(
            unique_id.to_owned(),
            InflightEnrichment {
                revision,
                fingerprint,
                cancel: cancel.clone(),
            },
        );
        EnrichmentClaim {
            revision,
            fingerprint,
            cancel,
        }
    }

    pub(super) fn invalidate(&self, unique_id: &str) {
        if let Ok(mut inflight) = self.inflight.lock()
            && let Some(abandoned) = inflight.remove(unique_id)
        {
            abandoned.cancel.cancel();
        }
    }

    pub(super) fn finish(
        inflight: &StdMutex<InflightEntries>,
        unique_id: &str,
        finished_revision: u64,
    ) {
        if let Ok(mut inflight) = inflight.lock()
            && inflight
                .get(unique_id)
                .is_some_and(|current| current.revision == finished_revision)
        {
            inflight.remove(unique_id);
        }
    }
}

impl Drop for EnrichmentPool {
    fn drop(&mut self) {
        self.token.cancel();
        self.tracker.close();
    }
}

pub(super) struct MatrixTimeline {
    matrix: Arc<ClientHandle>,
    profiles: Arc<GlobalProfileCache>,
}

struct QueueableAttachment {
    filename: String,
    content_type: Mime,
    data: Vec<u8>,
    config: AttachmentConfig,
}

fn local_transaction(local_id: &str) -> &str {
    local_id
        .strip_prefix(convert::LOCAL_ID_PREFIX)
        .unwrap_or(local_id)
}

async fn queued_send(room: &Room, local_id: &str) -> Result<SendHandle> {
    let txn = local_transaction(local_id);
    let (echoes, _updates) = room
        .send_queue()
        .subscribe()
        .await
        .map_err(AppError::other)?;
    echoes
        .into_iter()
        .find(|echo| echo.transaction_id.as_str() == txn)
        .and_then(|echo| match echo.content {
            LocalEchoContent::Event { send_handle, .. } => Some(send_handle),
            LocalEchoContent::React { .. } | LocalEchoContent::Redaction { .. } => None,
        })
        .ok_or_else(|| AppError::Other(format!("no queued send for {local_id}")))
}

async fn composed(room: &Room, text: &str, emotes: &[Emote]) -> Composed {
    let notify_room = message_permissions(room).await.notify_room;
    markdown::compose(
        text,
        room.own_user_id().as_str(),
        RoomMentions::when(notify_room),
        emotes,
    )
}

async fn queue(room: &Room, content: AnyMessageLikeEventContent) -> Result<()> {
    let event_type = content.event_type();
    queue_raw(room, &serde_json::to_value(&content)?, event_type).await
}

async fn queue_raw(room: &Room, content: &Value, event_type: MessageLikeEventType) -> Result<()> {
    let wire_type = event_type.to_string();
    refuse_unpermitted(room, event_type).await?;
    refuse_held(room).await?;
    refuse_oversized(room, content, &wire_type).await?;
    room.send_queue()
        .send_raw(Raw::new(content)?.cast_unchecked(), wire_type)
        .await
        .map(|_handle| ())
        .map_err(AppError::other)
}

fn reply_relation(in_reply_to: &str) -> Result<Reply> {
    let event_id: OwnedEventId = in_reply_to.try_into().map_err(AppError::other)?;
    Ok(Reply {
        event_id,
        enforce_thread: EnforceThread::MaybeThreaded,
        add_mentions: AddMentions::Yes,
    })
}

async fn reply_event(
    room: &Room,
    content: RoomMessageEventContentWithoutRelation,
    in_reply_to: &str,
) -> Result<RoomMessageEventContent> {
    let reply = reply_relation(in_reply_to)?;
    in_time(
        PRE_QUEUE_LOOKUP_WAIT,
        format!("the replied-to event {in_reply_to} did not arrive in time"),
        room.make_reply_event(content, reply),
    )
    .await
}

struct ResolvedReply {
    relation: Value,
    mentions: Option<Mentions>,
}

async fn resolved_reply(
    room: &Room,
    in_reply_to: &str,
    mentions: Option<Mentions>,
) -> Result<ResolvedReply> {
    let mut content = RoomMessageEventContentWithoutRelation::text_plain("");
    content.mentions = mentions;
    let reply = reply_event(room, content, in_reply_to).await?;
    let relation = Raw::new(&reply)?
        .get_field::<Value>(RELATION_FIELD)?
        .ok_or_else(|| AppError::Other(format!("the reply to {in_reply_to} has no relation")))?;
    Ok(ResolvedReply {
        relation,
        mentions: reply.mentions,
    })
}

fn sent_msgtype(msgtype: MessageType, sent: Option<SentProfile<'_>>) -> MessageType {
    match sent {
        Some(sent) => sent.msgtype(msgtype),
        None => msgtype,
    }
}

async fn queue_message(
    room: &Room,
    content: &RoomMessageEventContent,
    sent: Option<SentProfile<'_>>,
) -> Result<()> {
    let mut content = serde_json::to_value(content)?;
    if let (Some(sent), Some(fields)) = (sent, content.as_object_mut()) {
        sent.carried_into(fields);
    }
    queue_raw(room, &content, MessageLikeEventType::RoomMessage).await
}

async fn latest_encryption(room: &Room) -> Encryption {
    match timeout(PRE_QUEUE_LOOKUP_WAIT, room.latest_encryption_state()).await {
        Ok(Ok(EncryptionState::NotEncrypted)) => Encryption::Plain,
        Ok(Ok(_)) => Encryption::Megolm,
        Ok(Err(e)) => {
            tracing::warn!(
                room_id = %room.room_id(),
                "treating the room as encrypted, since its encryption failed to load: {e}"
            );
            Encryption::Megolm
        }
        Err(_) => {
            tracing::warn!(
                room_id = %room.room_id(),
                waited = ?PRE_QUEUE_LOOKUP_WAIT,
                "treating the room as encrypted, since its encryption did not arrive in time"
            );
            Encryption::Megolm
        }
    }
}

pub(super) async fn upload_limit(client: &Client) -> Option<u64> {
    let lookup = client.load_or_fetch_max_upload_size();
    match timeout(PRE_QUEUE_LOOKUP_WAIT, lookup).await {
        Ok(Ok(limit)) => Some(u64::from(limit)),
        Ok(Err(e)) => {
            tracing::warn!("sending without the server's upload limit, which failed to load: {e}");
            None
        }
        Err(_) => {
            tracing::warn!(
                waited = ?PRE_QUEUE_LOOKUP_WAIT,
                "sending without the server's upload limit, which did not arrive in time"
            );
            None
        }
    }
}

async fn queueable_attachment(
    room: &Room,
    attachment: &OutgoingAttachment,
) -> Result<QueueableAttachment> {
    refuse_unpermitted(room, MessageLikeEventType::RoomMessage).await?;
    refuse_held(room).await?;
    let picked = &attachment.picked;
    let content_type = attachment::content_type(picked, attachment.as_document);
    size_limit::refuse_oversized_media(
        room,
        &MediaDraft {
            attachment,
            content_type: content_type.as_ref(),
            thumbnail: attachment::thumbnail_source(picked, &content_type).is_some(),
        },
    )
    .await?;
    if let Some(limit) = upload_limit(&room.client()).await
        && picked.size > limit
    {
        return Err(AppError::AttachmentTooLarge { limit });
    }

    let config = attachment_config(room, attachment, &content_type).await?;

    let data = fs::read(&picked.path).await?;
    let thumbnail = match attachment::thumbnail_source(picked, &content_type) {
        Some(source) => {
            let bytes = if source == picked.path {
                data.clone()
            } else {
                fs::read(&source).await?
            };
            spawn_blocking(move || attachment::make_thumbnail(&bytes))
                .await
                .ok()
                .flatten()
        }
        None => None,
    };

    Ok(QueueableAttachment {
        filename: picked.filename.clone(),
        content_type,
        data,
        config: config.thumbnail(thumbnail),
    })
}

async fn attachment_config(
    room: &Room,
    attachment: &OutgoingAttachment,
    content_type: &Mime,
) -> Result<AttachmentConfig> {
    let picked = &attachment.picked;
    let sent = attachment.profile.as_ref().map(SentProfile::with_fallback);
    let mut caption = None;
    let mut mentions = None;
    if let Some(text) = attachment.caption.as_deref() {
        let composed = composed(room, text, &attachment.caption_emotes).await;
        caption = Some(composed.content());
        mentions = Some(composed.mentions);
    }
    let caption = match sent {
        Some(sent) => sent.caption(caption, &picked.filename),
        None => caption,
    };
    let mut extra = Map::new();
    if let Some(in_reply_to) = attachment.reply_to.as_deref() {
        let reply = resolved_reply(room, in_reply_to, mentions).await?;
        extra.insert(RELATION_FIELD.to_owned(), reply.relation);
        mentions = reply.mentions;
    }
    if let Some(sent) = sent {
        sent.carried_into(&mut extra);
    }
    Ok(AttachmentConfig::new()
        .info(attachment::attachment_info(picked, content_type))
        .caption(caption)
        .mentions(mentions)
        .extra_content((!extra.is_empty()).then_some(extra)))
}

async fn queue_attachment(
    room: &Room,
    attachment: &OutgoingAttachment,
    abandon: &CancellationToken,
) -> Result<AttachmentHandoff> {
    let queueable = tokio::select! {
        biased;
        () = abandon.cancelled() => return Ok(AttachmentHandoff::Abandoned),
        queueable = queueable_attachment(room, attachment) => queueable?,
    };

    tracing::info!(
        room_id = %room.room_id(),
        filename = queueable.filename,
        content_type = %queueable.content_type,
        size = attachment.picked.size,
        "queueing an attachment"
    );
    room.send_queue()
        .send_attachment(
            queueable.filename,
            queueable.content_type,
            queueable.data,
            queueable.config,
        )
        .await
        .map_err(AppError::other)?;
    Ok(AttachmentHandoff::Queued)
}

impl MatrixTimeline {
    pub(super) fn new(matrix: Arc<ClientHandle>, profiles: Arc<GlobalProfileCache>) -> Self {
        Self { matrix, profiles }
    }
}

#[async_trait]
impl TimelinePort for MatrixTimeline {
    async fn subscribe_timeline(
        &self,
        room_id: &RoomId,
        focus: TimelineFocus,
        rows: RowFilter,
        timeline_tx: mpsc::Sender<TimelineUpdate>,
        cmd_rx: mpsc::UnboundedReceiver<TimelineCommand>,
        close: CancellationToken,
    ) -> Result<()> {
        tracing::info!(%room_id, ?focus, ?rows, "subscribing to timeline");
        Box::pin(
            subscribe_timeline(
                &self.matrix,
                &self.profiles,
                Opening {
                    room_id,
                    focus: &focus,
                    rows,
                },
                timeline_tx,
                Commands::new(cmd_rx, close),
            )
            .instrument(tracing::debug_span!("timeline", %room_id)),
        )
        .await
    }

    async fn send_text(
        &self,
        room_id: &RoomId,
        body: &str,
        emotes: &[Emote],
        profile: Option<&SavedProfile>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        let composed = composed(&room, body, emotes).await;
        let sent = profile.map(SentProfile::with_fallback);
        let content =
            RoomMessageEventContent::new(sent_msgtype(MessageType::Text(composed.content()), sent))
                .add_mentions(composed.mentions);
        queue_message(&room, &content, sent).await
    }

    async fn send_reply(
        &self,
        room_id: &RoomId,
        body: &str,
        emotes: &[Emote],
        in_reply_to: &str,
        profile: Option<&SavedProfile>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        let composed = composed(&room, body, emotes).await;
        let sent = profile.map(SentProfile::with_fallback);
        let content = RoomMessageEventContentWithoutRelation::new(sent_msgtype(
            MessageType::Text(composed.content()),
            sent,
        ))
        .add_mentions(composed.mentions);
        let content = reply_event(&room, content, in_reply_to).await?;
        queue_message(&room, &content, sent).await
    }

    async fn edit_message(&self, room_id: &RoomId, edit: &MessageEdit) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        tracing::info!(%room_id, edited = ?edit.target, "queueing an edit");
        edits::edit(&room, edit).await
    }

    async fn send_poll(&self, room_id: &RoomId, draft: &PollDraft) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        tracing::info!(
            %room_id,
            answers = draft.answers().len(),
            "queueing a poll"
        );
        queue(&room, poll_content::start_content(draft)?).await
    }

    async fn send_attachment(
        &self,
        room_id: &RoomId,
        attachment: &OutgoingAttachment,
        abandon: CancellationToken,
    ) -> Result<AttachmentHandoff> {
        let room = self.matrix.room(room_id).await?;
        queue_attachment(&room, attachment, &abandon).await
    }

    async fn resend(&self, room_id: &RoomId, local_id: &str) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        refuse_held(&room).await?;
        queued_send(&room, local_id)
            .await?
            .unwedge()
            .await
            .map_err(AppError::other)?;
        room.send_queue().set_enabled(true);
        Ok(())
    }

    async fn discard_send(&self, room_id: &RoomId, local_id: &str) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        queued_send(&room, local_id)
            .await?
            .abort()
            .await
            .map_err(AppError::other)?;
        room.send_queue().set_enabled(true);
        Ok(())
    }

    async fn delete_message(&self, room_id: &RoomId, event_id: &str) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        deletions::delete(&room, event_id).await?;
        tracing::info!(%room_id, event_id, "queued a deletion");
        Ok(())
    }
}
