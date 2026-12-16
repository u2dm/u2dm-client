use matrix_sdk::ruma::events::poll::unstable_start::UnstablePollStartEventContent;
use matrix_sdk::ruma::events::room::message::{MessageFormat, MessageType};

use crate::adapters::profile_fallback::{without_html, without_plain};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessagePreviewKind, RichText, ServiceEvent};
use crate::domain::message_profile::MessageProfile;

pub(super) struct MessagePreview {
    pub kind: MessagePreviewKind,
    pub body: RichText,
    pub profile: Option<String>,
    pub service: Option<ServiceEvent>,
    pub edited: bool,
    pub server_notice: bool,
}

impl MessagePreview {
    pub(super) fn labelled(kind: MessagePreviewKind) -> Self {
        Self {
            kind,
            body: RichText::default(),
            profile: None,
            service: None,
            edited: false,
            server_notice: false,
        }
    }

    pub(super) fn service(event: ServiceEvent) -> Self {
        Self {
            kind: MessagePreviewKind::Text,
            body: RichText::default(),
            profile: None,
            service: Some(event),
            edited: false,
            server_notice: false,
        }
    }

    pub(super) fn named_by(self, profile: Option<&MessageProfile>) -> Self {
        Self {
            profile: profile.and_then(|profile| profile.name.clone()),
            ..self
        }
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn formatted_html(msgtype: &MessageType, fallback: Option<&str>) -> Option<String> {
    let formatted = match msgtype {
        MessageType::Text(content) => content.formatted.as_ref(),
        MessageType::Notice(content) => content.formatted.as_ref(),
        MessageType::Emote(content) => content.formatted.as_ref(),
        _ => None,
    }?;
    (formatted.format == MessageFormat::Html).then(|| {
        fallback
            .and_then(|name| without_html(&formatted.body, name))
            .unwrap_or_else(|| formatted.body.clone())
    })
}

pub(super) fn from_msgtype(
    msgtype: &MessageType,
    profile: Option<&MessageProfile>,
) -> MessagePreview {
    match msgtype {
        MessageType::VerificationRequest(request) => {
            MessagePreview::service(ServiceEvent::VerificationRequested {
                target: NamedUser::unnamed(request.to.as_str()),
            })
        }
        _ => message_preview(msgtype, profile.and_then(MessageProfile::fallback_name))
            .named_by(profile),
    }
}

fn message_preview(msgtype: &MessageType, fallback: Option<&str>) -> MessagePreview {
    let (kind, body) = match msgtype {
        MessageType::Text(content) => (MessagePreviewKind::Text, content.body.as_str()),
        MessageType::Notice(content) => (MessagePreviewKind::Text, content.body.as_str()),
        MessageType::Emote(content) => (MessagePreviewKind::Text, content.body.as_str()),
        MessageType::Image(_) => return MessagePreview::labelled(MessagePreviewKind::Image),
        MessageType::Video(_) => return MessagePreview::labelled(MessagePreviewKind::Video),
        MessageType::Audio(content) if content.voice.is_some() => {
            return MessagePreview::labelled(MessagePreviewKind::Voice);
        }
        MessageType::Audio(_) => return MessagePreview::labelled(MessagePreviewKind::Audio),
        MessageType::File(content) => (
            MessagePreviewKind::File,
            content.filename.as_deref().unwrap_or(&content.body),
        ),
        MessageType::Location(_) => return MessagePreview::labelled(MessagePreviewKind::Location),
        other => (MessagePreviewKind::Text, other.body()),
    };
    let body = fallback
        .and_then(|name| without_plain(body, name))
        .unwrap_or_else(|| body.to_owned());
    MessagePreview {
        kind,
        body: RichText::with_html(one_line(&body), formatted_html(msgtype, fallback)),
        profile: None,
        service: None,
        edited: false,
        server_notice: matches!(msgtype, MessageType::ServerNotice(_)),
    }
}

pub(super) fn poll_start(content: &UnstablePollStartEventContent) -> MessagePreview {
    MessagePreview {
        kind: MessagePreviewKind::Poll,
        body: RichText::plain(one_line(&content.poll_start().question.text)),
        profile: None,
        service: None,
        edited: matches!(content, UnstablePollStartEventContent::Replacement(_)),
        server_notice: false,
    }
}
