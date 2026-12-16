use std::collections::HashSet;
use std::mem;
use std::sync::Mutex as StdMutex;

use matrix_sdk::Room;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::ruma::events::relation::RelationType;
use matrix_sdk::ruma::events::room::message::{
    FormattedBody, MessageFormat, MessageType, OriginalSyncRoomMessageEvent, Relation,
    ReplacementMetadata, RoomMessageEventContent, RoomMessageEventContentWithoutRelation,
};
use matrix_sdk::ruma::events::{
    AnyMessageLikeEventContent, AnySyncMessageLikeEvent, AnySyncTimelineEvent, Mentions,
    MessageLikeEventType, SyncMessageLikeEvent,
};
use matrix_sdk::ruma::html::{HtmlSanitizerMode, RemoveReplyFallback};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{EventId, OwnedEventId, OwnedUserId, UserId};
use matrix_sdk::send_queue::{LocalEcho, LocalEchoContent, RoomSendQueueStorageError, SendHandle};
use matrix_sdk_ui::timeline::EventTimelineItem;
use serde_json::Value;
use tokio::time::timeout;

use super::{
    PRE_QUEUE_LOOKUP_WAIT, composed, local_transaction, queue_raw, refuse_held, refuse_oversized,
    refuse_unpermitted,
};
use crate::adapters::body_emoji;
use crate::adapters::draft_size::MESSAGE_TYPE;
use crate::adapters::markdown::{self, Composed};
use crate::adapters::matrix::message_profile::CarriedProfile;
use crate::adapters::matrix::requests::in_time;
use crate::domain::emote::Emote;
use crate::domain::message::{EditKind, EditTarget, MessageEdit};
use crate::error::{AppError, Result};

const SANITIZER_MODE: HtmlSanitizerMode = HtmlSanitizerMode::Compat;

struct Version {
    content: RoomMessageEventContentWithoutRelation,
    profile: CarriedProfile,
}

struct Queued<'a> {
    content: RoomMessageEventContent,
    handle: &'a SendHandle,
    profile: CarriedProfile,
}

pub(super) async fn edit(room: &Room, edit: &MessageEdit) -> Result<()> {
    match &edit.target {
        EditTarget::Sent(event_id) => {
            let target = OwnedEventId::try_from(event_id.as_str()).map_err(AppError::other)?;
            let content = replacement(room, &target, edit).await?;
            queue_raw(room, &content, MessageLikeEventType::RoomMessage).await
        }
        EditTarget::Queued(local_id) => edit_queued(room, local_id, edit).await,
    }
}

async fn replacement(room: &Room, target: &EventId, edit: &MessageEdit) -> Result<Value> {
    let queued = queued_version(room, target).await;
    let (event, related) = match cached_with_replacements(room, target).await {
        Some(cached) => cached,
        None => fetched_with_replacements(room, target).await?,
    };
    let original = original_message(event.raw())
        .filter(|original| original.sender == room.own_user_id())
        .ok_or_else(|| AppError::Other(format!("{target} is not a message of yours")))?;
    let shown =
        queued.unwrap_or_else(|| latest_version(&original, &event, &related, room.own_user_id()));
    let emotes = with_target_emotes(&edit.emotes, version_html(&shown.content.msgtype));
    let composed = composed(room, &edit.body, &emotes).await;
    let unmarked = CarriedProfile::of_event(event.raw()).without_fallback(original.content.msgtype);
    let msgtype = revised(unmarked, &edit.body, &composed)
        .ok_or_else(|| AppError::Other(format!("{target} has no plain text or caption to edit")))?;
    let mentions = resolved_mentions(
        room,
        replied_to(original.content.relates_to.as_ref()),
        shown.content.mentions.as_ref(),
        &composed.mentions,
    )
    .await;
    let mut revised =
        RoomMessageEventContentWithoutRelation::new(shown.profile.with_fallback(msgtype));
    revised.mentions = Some(mentions);
    let replacement = revised.make_replacement(ReplacementMetadata::new(
        target.to_owned(),
        shown.content.mentions,
    ));
    let mut content = serde_json::to_value(replacement)?;
    shown.profile.carried_into(&mut content);
    Ok(content)
}

async fn queued_version(room: &Room, target: &EventId) -> Option<Version> {
    let (echoes, _updates) = room.send_queue().subscribe().await.ok()?;
    echoes
        .iter()
        .rev()
        .filter_map(queued_message)
        .find_map(|queued| match queued.content.relates_to {
            Some(Relation::Replacement(replacement)) if replacement.event_id == target => {
                Some(Version {
                    content: replacement.new_content,
                    profile: queued.profile,
                })
            }
            _ => None,
        })
}

async fn resolved_mentions(
    room: &Room,
    replied_to: Option<&OwnedEventId>,
    shown: Option<&Mentions>,
    tags: &Mentions,
) -> Mentions {
    let mut resolved = tags.clone();
    let Some(replied_to) = replied_to else {
        return resolved;
    };
    let Some(shown) = shown.filter(|shown| !shown.user_ids.is_subset(&tags.user_ids)) else {
        return resolved;
    };
    match replied_to_sender(room, replied_to).await {
        Ok(sender) if shown.user_ids.contains(&sender) => {
            resolved.user_ids.insert(sender);
        }
        Ok(_) => {}
        Err(e) => {
            tracing::warn!(
                %replied_to,
                "the edit keeps every mention of the version it replaces: {e}"
            );
            resolved.user_ids.extend(shown.user_ids.iter().cloned());
        }
    }
    resolved
}

fn replied_to<C>(relation: Option<&Relation<C>>) -> Option<&OwnedEventId> {
    match relation? {
        Relation::Reply(reply) => Some(&reply.in_reply_to.event_id),
        Relation::Thread(thread) => thread
            .in_reply_to
            .as_ref()
            .map(|in_reply_to| &in_reply_to.event_id),
        _ => None,
    }
}

async fn replied_to_sender(room: &Room, replied_to: &EventId) -> Result<OwnedUserId> {
    timeout(
        PRE_QUEUE_LOOKUP_WAIT,
        room.load_or_fetch_event(replied_to, Some(RequestConfig::short_retry())),
    )
    .await
    .map_err(|_| {
        AppError::Other(format!(
            "the replied-to event {replied_to} did not arrive in time"
        ))
    })?
    .map_err(|e| {
        AppError::Other(format!(
            "the replied-to event {replied_to} did not load: {e}"
        ))
    })?
    .sender()
    .ok_or_else(|| AppError::Other(format!("the replied-to event {replied_to} has no sender")))
}

async fn cached_with_replacements(
    room: &Room,
    target: &EventId,
) -> Option<(TimelineEvent, Vec<TimelineEvent>)> {
    let (cache, _drop_handles) = room.event_cache().await.ok()?;
    cache
        .find_event_with_relations(target, Some(vec![RelationType::Replacement]))
        .await
        .ok()
        .flatten()
}

async fn fetched_with_replacements(
    room: &Room,
    target: &EventId,
) -> Result<(TimelineEvent, Vec<TimelineEvent>)> {
    in_time(
        PRE_QUEUE_LOOKUP_WAIT,
        format!("the edited event {target} did not arrive in time"),
        room.load_or_fetch_event_with_relations(
            target,
            Some(vec![RelationType::Replacement]),
            Some(RequestConfig::short_retry()),
        ),
    )
    .await
}

fn revised(msgtype: MessageType, text: &str, composed: &Composed) -> Option<MessageType> {
    match msgtype {
        MessageType::Text(original)
            if !text.trim().is_empty()
                && is_composed(&original.body, original.formatted.as_ref()) =>
        {
            Some(MessageType::Text(composed.content()))
        }
        MessageType::Image(mut image)
            if caption_is_composed(image.caption(), image.formatted_caption()) =>
        {
            recaption(
                &mut image.body,
                &mut image.filename,
                &mut image.formatted,
                composed,
            );
            Some(MessageType::Image(image))
        }
        MessageType::Video(mut video)
            if caption_is_composed(video.caption(), video.formatted_caption()) =>
        {
            recaption(
                &mut video.body,
                &mut video.filename,
                &mut video.formatted,
                composed,
            );
            Some(MessageType::Video(video))
        }
        MessageType::Audio(mut audio)
            if caption_is_composed(audio.caption(), audio.formatted_caption()) =>
        {
            recaption(
                &mut audio.body,
                &mut audio.filename,
                &mut audio.formatted,
                composed,
            );
            Some(MessageType::Audio(audio))
        }
        MessageType::File(mut file)
            if caption_is_composed(file.caption(), file.formatted_caption()) =>
        {
            recaption(
                &mut file.body,
                &mut file.filename,
                &mut file.formatted,
                composed,
            );
            Some(MessageType::File(file))
        }
        _ => None,
    }
}

fn is_composed(body: &str, formatted: Option<&FormattedBody>) -> bool {
    match formatted {
        None => true,
        Some(formatted) if formatted.format == MessageFormat::Html => {
            markdown::composer_text(body, Some(&markdown::sanitized(&formatted.body))).is_some()
        }
        Some(_) => false,
    }
}

fn caption_is_composed(caption: Option<&str>, formatted: Option<&FormattedBody>) -> bool {
    caption.is_none_or(|caption| is_composed(caption, formatted))
}

fn composer_form(body: &str, formatted: Option<&FormattedBody>) -> String {
    let html = formatted
        .filter(|formatted| formatted.format == MessageFormat::Html)
        .map(|formatted| markdown::sanitized(&formatted.body));
    markdown::composer_text(body, html.as_deref()).unwrap_or_else(|| body.to_owned())
}

fn caption_form(caption: Option<&str>, formatted: Option<&FormattedBody>) -> String {
    caption.map_or_else(String::new, |caption| composer_form(caption, formatted))
}

fn recaption(
    body: &mut String,
    filename: &mut Option<String>,
    formatted: &mut Option<FormattedBody>,
    composed: &Composed,
) {
    let name = filename.take().unwrap_or_else(|| mem::take(body));
    if composed.markdown.is_empty() {
        *body = name;
        *formatted = None;
    } else {
        composed.markdown.clone_into(body);
        *formatted = composed.html.clone().map(FormattedBody::html);
        *filename = Some(name);
    }
}

fn original_message(raw: &Raw<AnySyncTimelineEvent>) -> Option<OriginalSyncRoomMessageEvent> {
    match raw.deserialize().ok()? {
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
            SyncMessageLikeEvent::Original(original),
        )) => Some(original),
        _ => None,
    }
}

async fn edit_queued(room: &Room, local_id: &str, edit: &MessageEdit) -> Result<()> {
    refuse_unpermitted(room, MessageLikeEventType::RoomMessage).await?;
    refuse_held(room).await?;
    let transaction = local_transaction(local_id);
    let (echoes, _updates) = room
        .send_queue()
        .subscribe()
        .await
        .map_err(AppError::other)?;
    let queued = echoes
        .iter()
        .filter(|echo| echo.transaction_id.as_str() == transaction)
        .find_map(queued_message)
        .ok_or_else(|| {
            AppError::Other(format!(
                "{local_id} is no longer a message waiting in the send queue"
            ))
        })?;
    let emotes = with_target_emotes(&edit.emotes, version_html(&queued.content.msgtype));
    let composed = &composed(room, &edit.body, &emotes).await;
    let unmarked = queued.profile.without_fallback(queued.content.msgtype);
    let msgtype = revised(unmarked, &edit.body, composed).ok_or_else(|| {
        AppError::Other(format!("{local_id} has no plain text or caption to edit"))
    })?;
    let mentions = resolved_mentions(
        room,
        replied_to(queued.content.relates_to.as_ref()),
        queued.content.mentions.as_ref(),
        &composed.mentions,
    )
    .await;
    let mut revised =
        RoomMessageEventContentWithoutRelation::new(queued.profile.with_fallback(msgtype));
    revised.mentions = Some(mentions);
    let revised = revised.with_relation(queued.content.relates_to);
    let mut content = serde_json::to_value(&revised)?;
    queued.profile.carried_into(&mut content);
    refuse_oversized(room, &content, MESSAGE_TYPE).await?;
    let content = Raw::new(&content)?.cast_unchecked();
    let replaced = if matches!(revised.msgtype, MessageType::Text(_)) {
        queued
            .handle
            .edit_raw(content, MESSAGE_TYPE.to_owned())
            .await
            .map_err(AppError::other)?
    } else {
        replace_queued_media(queued.handle, content, revised).await?
    };
    if replaced {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "{local_id} was sent before its edit reached the send queue"
        )))
    }
}

async fn replace_queued_media(
    handle: &SendHandle,
    content: Raw<AnyMessageLikeEventContent>,
    revised: RoomMessageEventContent,
) -> Result<bool> {
    match handle.edit_raw(content, MESSAGE_TYPE.to_owned()).await {
        Err(RoomSendQueueStorageError::OperationNotImplementedYet) => {
            let (caption, formatted) = caption_of(&revised.msgtype).unwrap_or_default();
            handle
                .edit_media_caption(
                    caption.map(str::to_owned),
                    formatted.cloned(),
                    revised.mentions,
                )
                .await
                .map_err(AppError::other)
        }
        replaced => replaced.map_err(AppError::other),
    }
}

fn latest_version(
    original: &OriginalSyncRoomMessageEvent,
    event: &TimelineEvent,
    related: &[TimelineEvent],
    own_user: &UserId,
) -> Version {
    related
        .iter()
        .filter_map(|edit| Some((own_replacement(edit, own_user)?, edit)))
        .max_by_key(|(replacement, _)| replacement.origin_server_ts)
        .and_then(|(replacement, edit)| match replacement.content.relates_to {
            Some(Relation::Replacement(replaced)) => Some(Version {
                content: replaced.new_content,
                profile: CarriedProfile::of_event(edit.raw()),
            }),
            _ => None,
        })
        .unwrap_or_else(|| Version {
            content: original.content.clone().into(),
            profile: CarriedProfile::of_event(event.raw()),
        })
}

fn own_replacement(
    event: &TimelineEvent,
    own_user: &UserId,
) -> Option<OriginalSyncRoomMessageEvent> {
    original_message(event.raw()).filter(|event| {
        event.sender == own_user
            && matches!(event.content.relates_to, Some(Relation::Replacement(_)))
    })
}

fn version_html(msgtype: &MessageType) -> Option<&str> {
    let formatted = match msgtype {
        MessageType::Text(text) => text.formatted.as_ref(),
        captioned => caption_of(captioned)?.1,
    }?;
    (formatted.format == MessageFormat::Html).then_some(formatted.body.as_str())
}

fn caption_of(msgtype: &MessageType) -> Option<(Option<&str>, Option<&FormattedBody>)> {
    match msgtype {
        MessageType::Image(image) => Some((image.caption(), image.formatted_caption())),
        MessageType::Video(video) => Some((video.caption(), video.formatted_caption())),
        MessageType::Audio(audio) => Some((audio.caption(), audio.formatted_caption())),
        MessageType::File(file) => Some((file.caption(), file.formatted_caption())),
        _ => None,
    }
}

fn with_target_emotes(picked: &[Emote], target_html: Option<&str>) -> Vec<Emote> {
    let mut emotes = target_html
        .map(|html| body_emoji::emotes_in(&markdown::sanitized(html)))
        .unwrap_or_default();
    for emote in picked {
        if !emotes.iter().any(|known| known.token == emote.token) {
            emotes.push(emote.clone());
        }
    }
    emotes
}

fn queued_message(echo: &LocalEcho) -> Option<Queued<'_>> {
    let LocalEchoContent::Event {
        serialized_event,
        send_handle,
        send_error: None,
    } = &echo.content
    else {
        return None;
    };
    let AnyMessageLikeEventContent::RoomMessage(content) = serialized_event.deserialize().ok()?
    else {
        return None;
    };
    let (raw, _event_type) = serialized_event.raw();
    Some(Queued {
        content,
        handle: send_handle,
        profile: CarriedProfile::of_content(raw),
    })
}

pub(super) fn replaced_text(content: &Raw<AnyMessageLikeEventContent>) -> Option<MessageEdit> {
    let profile = CarriedProfile::of_content(content);
    let content = content
        .deserialize_as_unchecked::<RoomMessageEventContent>()
        .ok()?;
    let Some(Relation::Replacement(replacement)) = content.relates_to else {
        return None;
    };
    let msgtype = profile.without_fallback(replacement.new_content.msgtype);
    let emotes = version_html(&msgtype)
        .map(|html| body_emoji::emotes_in(&markdown::sanitized(html)))
        .unwrap_or_default();
    let (kind, body) = match &msgtype {
        MessageType::Text(text) => (
            EditKind::Message,
            composer_form(&text.body, text.formatted.as_ref()),
        ),
        captioned => {
            let (caption, formatted) = caption_of(captioned)?;
            (EditKind::Caption, caption_form(caption, formatted))
        }
    };
    Some(MessageEdit {
        target: EditTarget::Sent(replacement.event_id.to_string()),
        kind,
        body,
        original: None,
        emotes,
    })
}

#[derive(Default)]
pub(in crate::adapters::matrix) struct DiscardedEdits {
    targets: StdMutex<HashSet<OwnedEventId>>,
}

impl DiscardedEdits {
    pub(super) fn record(&self, target: &str) {
        let Ok(target) = OwnedEventId::try_from(target) else {
            return;
        };
        if let Ok(mut targets) = self.targets.lock() {
            targets.insert(target);
        }
    }

    pub(super) fn original_content(
        &self,
        event: &EventTimelineItem,
    ) -> Option<RoomMessageEventContent> {
        let event_id = event.event_id()?;
        let discarded = self
            .targets
            .lock()
            .is_ok_and(|targets| targets.contains(event_id));
        if !discarded || event.latest_edit_json().is_some() || event.edit_send_state().is_some() {
            return None;
        }
        let mut content = original_message(event.original_json()?)?.content;
        content.sanitize(SANITIZER_MODE, RemoveReplyFallback::Yes);
        Some(content)
    }
}
