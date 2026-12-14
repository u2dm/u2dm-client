use std::sync::OnceLock;

use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::ruma::OwnedEventId;
use matrix_sdk::ruma::events::AnySyncTimelineEvent;
use matrix_sdk::ruma::events::relation::RelationType;
use matrix_sdk::ruma::events::room::message::MessageType;
use matrix_sdk::ruma::html::{HtmlSanitizerMode, RemoveReplyFallback};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::serde_helpers::extract_relation;
use matrix_sdk_ui::timeline::{EmbeddedEvent, PollState, TimelineItemContent};
use serde_json::Value;

use super::bodies::{
    SentVersions, emoji_states, extract_sticker_body, message_body, names_room,
    without_profile_fallback,
};
use super::{content_media, reply_info, shield_of};
use crate::adapters::matrix::media::EventMedia;
use crate::adapters::matrix::message_profile::profile_of_event;
use crate::adapters::matrix::timeline::TimelineContext;
use crate::adapters::poll_content;
use crate::domain::message::{MessageBody, RichText, Shield, TimelineMessage};
use crate::domain::message_profile::MessageProfile;

const REPLIED_TO: &str = "/m.relates_to/m.in_reply_to/event_id";

pub(in crate::adapters::matrix::timeline) struct RevealedMessage {
    pub(in crate::adapters::matrix::timeline) event: TimelineEvent,
    pub(in crate::adapters::matrix::timeline) media: Option<EventMedia>,
    pub(in crate::adapters::matrix::timeline) replied_to: Option<OwnedEventId>,
    pub(in crate::adapters::matrix::timeline) quote: OnceLock<EmbeddedEvent>,
    body: MessageBody,
    profile: Option<MessageProfile>,
    mentions_room: bool,
    edited: bool,
    shield: Shield,
}

impl RevealedMessage {
    pub(in crate::adapters::matrix::timeline) fn new(
        event: TimelineEvent,
        content: Option<&TimelineItemContent>,
        own: bool,
    ) -> Self {
        let replied_to = replied_to(event.raw());
        let profile = content
            .filter(|content| content.as_message().is_some() || content.as_sticker().is_some())
            .and_then(|_| profile_of_event(event.raw()));
        Self {
            media: content.and_then(content_media),
            quote: OnceLock::new(),
            body: content
                .and_then(|content| {
                    let sent = SentVersions::of_one(event.raw(), own);
                    body(content, &sent, replied_to.is_some(), profile.as_ref())
                })
                .unwrap_or_else(|| not_a_message(event.raw())),
            profile,
            mentions_room: content
                .and_then(TimelineItemContent::as_message)
                .is_some_and(|message| names_room(message.mentions())),
            edited: matches!(
                extract_relation(event.raw()),
                Some((RelationType::Replacement, _))
            ),
            shield: event.encryption_info().map_or(Shield::None, |info| {
                shield_of(info.verification_state.to_shield_state_lax().into())
            }),
            replied_to,
            event,
        }
    }

    pub(super) fn filling(
        &self,
        row: TimelineMessage,
        ctx: &TimelineContext<'_>,
    ) -> TimelineMessage {
        TimelineMessage {
            body: self.body.clone(),
            profile: self.profile.clone(),
            body_emoji: emoji_states(&self.body, ctx),
            mentions_room: self.mentions_room,
            reply: self
                .replied_to
                .as_deref()
                .zip(self.quote.get())
                .map(|(event_id, quote)| reply_info(event_id, quote, ctx)),
            edited: self.edited,
            shield: self.shield,
            ..row
        }
    }
}

fn replied_to(event: &Raw<AnySyncTimelineEvent>) -> Option<OwnedEventId> {
    let content = event.get_field::<Value>("content").ok()??;
    content.pointer(REPLIED_TO)?.as_str()?.try_into().ok()
}

fn body(
    content: &TimelineItemContent,
    sent: &SentVersions<'_>,
    is_reply: bool,
    profile: Option<&MessageProfile>,
) -> Option<MessageBody> {
    if let Some(message) = content.as_message() {
        return Some(if is_reply {
            message_body(&without_reply_fallback(message.msgtype()), sent, profile)
        } else {
            message_body(message.msgtype(), sent, profile)
        });
    }
    if let Some(sticker) = content.as_sticker() {
        return Some(without_profile_fallback(
            extract_sticker_body(sticker.content()),
            profile,
        ));
    }
    content.as_poll().map(poll_without_votes)
}

fn without_reply_fallback(msgtype: &MessageType) -> MessageType {
    let mut msgtype = msgtype.clone();
    msgtype.sanitize(HtmlSanitizerMode::Compat, RemoveReplyFallback::Yes);
    msgtype
}

fn poll_without_votes(poll: &PollState) -> MessageBody {
    let poll = poll.results();
    let answers = poll.answers.iter().map(|answer| answer.text.as_str());
    MessageBody::Text(RichText::plain(poll_content::fallback_text(
        &poll.question,
        answers,
    )))
}

fn not_a_message(event: &Raw<AnySyncTimelineEvent>) -> MessageBody {
    MessageBody::Unsupported {
        kind: event
            .get_field::<String>("type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        fallback: String::new(),
    }
}
