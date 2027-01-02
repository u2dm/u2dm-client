use matrix_sdk::Room;
use matrix_sdk::room::reply::{EnforceThread, Reply};
use matrix_sdk::ruma::events::Mentions;
use matrix_sdk::ruma::events::relation::Thread;
use matrix_sdk::ruma::events::room::message::{
    AddMentions, Relation, ReplyWithinThread, RoomMessageEventContent,
    RoomMessageEventContentWithoutRelation,
};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk::serde_helpers::extract_thread_root;
use serde_json::{Map, Value};

use super::PRE_QUEUE_LOOKUP_WAIT;
use crate::adapters::draft_size::RELATION_FIELD;
use crate::adapters::matrix::requests::in_time;
use crate::domain::thread::Conversation;
use crate::error::{AppError, Result};

pub(in crate::adapters::matrix) struct SentRelation {
    relation: Option<Value>,
    pub(in crate::adapters::matrix) mentions: Option<Mentions>,
}

impl SentRelation {
    pub(in crate::adapters::matrix) fn carried_into(self, fields: &mut Map<String, Value>) {
        if let Some(relation) = self.relation {
            fields.insert(RELATION_FIELD.to_owned(), relation);
        }
    }
}

pub(in crate::adapters::matrix) async fn relation_in(
    room: &Room,
    conversation: &Conversation,
    in_reply_to: Option<&str>,
    mentions: Option<Mentions>,
) -> Result<SentRelation> {
    let mut content = RoomMessageEventContentWithoutRelation::text_plain("");
    content.mentions = mentions;
    let content = related(room, conversation, in_reply_to, content).await?;
    Ok(SentRelation {
        relation: Raw::new(&content)?.get_field(RELATION_FIELD)?,
        mentions: content.mentions,
    })
}

pub(super) async fn related(
    room: &Room,
    conversation: &Conversation,
    in_reply_to: Option<&str>,
    content: RoomMessageEventContentWithoutRelation,
) -> Result<RoomMessageEventContent> {
    let replied_to = in_reply_to
        .map(OwnedEventId::try_from)
        .transpose()
        .map_err(AppError::other)?;
    match (root_of(conversation)?, replied_to) {
        (None, None) => Ok(content.into()),
        (None, Some(replied_to)) => {
            let mut reply =
                reply_event(room, content, replied_to, EnforceThread::MaybeThreaded).await?;
            if let Some(Relation::Thread(thread)) = &mut reply.relates_to {
                thread.is_falling_back = false;
            }
            Ok(reply)
        }
        (Some(thread_root), None) => {
            let thread = plain_thread(room, thread_root).await;
            Ok(content.with_relation(Some(Relation::Thread(thread))))
        }
        (Some(thread_root), Some(replied_to)) => {
            let within = EnforceThread::Threaded(ReplyWithinThread::Yes);
            let mut reply = reply_event(room, content, replied_to.clone(), within).await?;
            reply.relates_to = Some(Relation::Thread(Thread::reply(thread_root, replied_to)));
            Ok(reply)
        }
    }
}

pub(super) async fn thread_of(room: &Room, conversation: &Conversation) -> Result<Option<Thread>> {
    Ok(match root_of(conversation)? {
        Some(thread_root) => Some(plain_thread(room, thread_root).await),
        None => None,
    })
}

fn root_of(conversation: &Conversation) -> Result<Option<OwnedEventId>> {
    conversation
        .thread
        .as_deref()
        .map(OwnedEventId::try_from)
        .transpose()
        .map_err(AppError::other)
}

async fn plain_thread(room: &Room, thread_root: OwnedEventId) -> Thread {
    let newest = newest_message_in(room, &thread_root)
        .await
        .unwrap_or_else(|| thread_root.clone());
    Thread::plain(thread_root, newest)
}

async fn newest_message_in(room: &Room, thread_root: &EventId) -> Option<OwnedEventId> {
    let client = room.client();
    let (cache, _cache_kept) = client
        .event_cache()
        .thread(room.room_id(), thread_root)
        .await
        .inspect_err(
            |e| tracing::debug!(root = %thread_root, "could not read the thread's messages: {e}"),
        )
        .ok()?;
    let (oldest_first, _) = cache.subscribe().await.ok()?;
    oldest_first
        .iter()
        .rev()
        .find(|event| extract_thread_root(event.raw()).is_some_and(|thread| thread == thread_root))
        .and_then(|event| event.event_id().map(ToOwned::to_owned))
}

async fn reply_event(
    room: &Room,
    content: RoomMessageEventContentWithoutRelation,
    event_id: OwnedEventId,
    enforce_thread: EnforceThread,
) -> Result<RoomMessageEventContent> {
    let late = format!("the replied-to event {event_id} did not arrive in time");
    let reply = Reply {
        event_id,
        enforce_thread,
        add_mentions: AddMentions::Yes,
    };
    in_time(
        PRE_QUEUE_LOOKUP_WAIT,
        late,
        room.make_reply_event(content, reply),
    )
    .await
}
