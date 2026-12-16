use std::ops::Range;

use ruma::events::room::message::{
    AudioMessageEventContent, EmoteMessageEventContent, FileMessageEventContent, FormattedBody,
    ImageMessageEventContent, MessageFormat, MessageType, NoticeMessageEventContent,
    TextMessageEventContent, VideoMessageEventContent,
};
use ruma::html::{HtmlSanitizerMode, RemoveReplyFallback, sanitize_html};

use super::markdown;
use crate::domain::message::{Markup, MessageBody, RichText};

pub const PROFILE_FIELD: &str = "m.per_message_profile";
pub const UNSTABLE_PROFILE_FIELD: &str = "com.beeper.per_message_profile";
pub const PROFILE_ID_FIELD: &str = "id";
pub const PROFILE_NAME_FIELD: &str = "displayname";
pub const HAS_FALLBACK_FIELD: &str = "has_fallback";

const SEPARATOR: &str = ": ";
const PARAGRAPH_OPEN: &str = "<p>";
const TAG_OPEN: char = '<';
const TAG_CLOSE: char = '>';
const MARKED_OPEN: &str = "<strong";
const MARKED_ATTRIBUTE: &str = "data-mx-profile-fallback";
const EMPTY_VALUE: &str = "=\"\"";
const MARKED_CLOSE: &str = "</strong";
const REPLY_CLOSE: &str = "</mx-reply>";

pub fn without_plain(body: &str, name: &str) -> Option<String> {
    body.strip_prefix(name)?
        .strip_prefix(SEPARATOR)
        .map(str::to_owned)
}

pub fn without_html(html: &str, name: &str) -> Option<String> {
    let shown = shown_fallback(name);
    let found = marked_fallback(html, &shown)
        .or_else(|| html.find(&shown).map(|start| start..start + shown.len()))?;
    let before = html.get(..found.start)?;
    let after_reply = before
        .rsplit_once(REPLY_CLOSE)
        .map_or(before, |(_, after)| after);
    if shows_text(after_reply) {
        return None;
    }
    Some(format!("{before}{}", html.get(found.end..)?))
}

pub fn without_fallback(body: MessageBody, name: &str) -> MessageBody {
    match body {
        MessageBody::Text(text) => MessageBody::Text(rich_without(text, name)),
        MessageBody::Notice(text) => MessageBody::Notice(rich_without(text, name)),
        MessageBody::Emote(text) => MessageBody::Emote(rich_without(text, name)),
        MessageBody::Image { caption, meta } => MessageBody::Image {
            caption: caption_without(caption, meta.filename.as_deref(), name),
            meta,
        },
        MessageBody::Video { caption, meta } => MessageBody::Video {
            caption: caption_without(caption, meta.image.filename.as_deref(), name),
            meta,
        },
        MessageBody::Audio { caption, meta } => MessageBody::Audio {
            caption: caption_without(caption, Some(&meta.filename), name),
            meta,
        },
        MessageBody::File { caption, meta } => MessageBody::File {
            caption: caption_without(caption, Some(&meta.filename), name),
            meta,
        },
        MessageBody::Sticker { alt, meta } => MessageBody::Sticker {
            alt: without_plain(&alt, name).unwrap_or(alt),
            meta,
        },
        MessageBody::Location(mut location) => {
            if let Some(description) = without_plain(&location.description, name) {
                location.description = description;
            }
            MessageBody::Location(location)
        }
        MessageBody::Unsupported { kind, fallback } => MessageBody::Unsupported {
            kind,
            fallback: without_plain(&fallback, name).unwrap_or(fallback),
        },
        other @ (MessageBody::Poll(_)
        | MessageBody::Service(_)
        | MessageBody::UnableToDecrypt(_)) => other,
    }
}

pub fn with_plain(body: &str, name: &str) -> String {
    format!("{name}{SEPARATOR}{body}")
}

pub fn with_html(html: &str, name: &str) -> String {
    let fallback = sent_fallback(name);
    match html.strip_prefix(PARAGRAPH_OPEN) {
        Some(paragraph) => format!("{PARAGRAPH_OPEN}{fallback}{paragraph}"),
        None => format!("{fallback}{html}"),
    }
}

pub fn text_with(mut text: TextMessageEventContent, name: &str) -> TextMessageEventContent {
    mark(&mut text.body, &mut text.formatted, name);
    text
}

pub fn msgtype_with(mut msgtype: MessageType, name: &str) -> MessageType {
    match &mut msgtype {
        MessageType::Text(TextMessageEventContent {
            body, formatted, ..
        })
        | MessageType::Notice(NoticeMessageEventContent {
            body, formatted, ..
        })
        | MessageType::Emote(EmoteMessageEventContent {
            body, formatted, ..
        }) => mark(body, formatted, name),
        MessageType::Image(ImageMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::Video(VideoMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::Audio(AudioMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::File(FileMessageEventContent {
            body,
            filename,
            formatted,
            ..
        }) => {
            filename.get_or_insert_with(|| body.clone());
            mark(body, formatted, name);
        }
        _ => {}
    }
    msgtype
}

pub fn msgtype_without(mut msgtype: MessageType, name: &str) -> MessageType {
    match &mut msgtype {
        MessageType::Text(TextMessageEventContent {
            body, formatted, ..
        })
        | MessageType::Notice(NoticeMessageEventContent {
            body, formatted, ..
        })
        | MessageType::Emote(EmoteMessageEventContent {
            body, formatted, ..
        }) => unmark(body, formatted, name),
        MessageType::Image(ImageMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::Video(VideoMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::Audio(AudioMessageEventContent {
            body,
            filename,
            formatted,
            ..
        })
        | MessageType::File(FileMessageEventContent {
            body,
            filename,
            formatted,
            ..
        }) if has_caption(body, filename.as_deref()) => unmark(body, formatted, name),
        _ => {}
    }
    msgtype
}

fn has_caption(body: &str, filename: Option<&str>) -> bool {
    filename.is_some_and(|file| file != body)
}

fn mark(body: &mut String, formatted: &mut Option<FormattedBody>, name: &str) {
    *body = with_plain(body, name);
    if let Some(html) = formatted
        .as_mut()
        .filter(|html| html.format == MessageFormat::Html)
    {
        html.body = with_html(&html.body, name);
    }
}

fn unmark(body: &mut String, formatted: &mut Option<FormattedBody>, name: &str) {
    if let Some(unmarked) = without_plain(body, name) {
        *body = unmarked;
    }
    if let Some(html) = formatted
        .as_mut()
        .filter(|html| html.format == MessageFormat::Html)
        && let Some(unmarked) = without_html(&html.body, name)
    {
        html.body = unmarked;
    }
}

pub fn rich_without(text: RichText, name: &str) -> RichText {
    let RichText { plain, markup } = text;
    RichText {
        plain: without_plain(&plain, name).unwrap_or(plain),
        markup: match markup {
            Markup::Plain => Markup::Plain,
            Markup::Html(html) => Markup::Html(without_html(&html, name).unwrap_or(html)),
            Markup::Markdown { html, composer } => Markup::Markdown {
                html: without_html(&html, name).unwrap_or(html),
                composer,
            },
        },
    }
}

fn caption_without(
    caption: Option<RichText>,
    filename: Option<&str>,
    name: &str,
) -> Option<RichText> {
    let caption = rich_without(caption?, name);
    let names_the_file = filename.is_some_and(|filename| filename == caption.plain);
    (!caption.plain.is_empty() && !names_the_file).then_some(caption)
}

fn sent_fallback(name: &str) -> String {
    format!(
        "<strong data-mx-profile-fallback>{}{SEPARATOR}</strong>",
        markdown::escaped(name)
    )
}

fn shown_fallback(name: &str) -> String {
    sanitize_html(
        &sent_fallback(name),
        HtmlSanitizerMode::Compat,
        RemoveReplyFallback::No,
    )
}

fn marked_fallback(html: &str, shown: &str) -> Option<Range<usize>> {
    html.match_indices(MARKED_OPEN).find_map(|(start, _)| {
        let end = start + marked_length(html.get(start..)?)?;
        let marked = html.get(start..end)?;
        (sanitize_html(marked, HtmlSanitizerMode::Compat, RemoveReplyFallback::No) == shown)
            .then_some(start..end)
    })
}

fn marked_length(html: &str) -> Option<usize> {
    let after_name = html.strip_prefix(MARKED_OPEN)?;
    let attribute = after_name.trim_start_matches(is_html_space);
    if attribute.len() == after_name.len() {
        return None;
    }
    let after_attribute = attribute.strip_prefix(MARKED_ATTRIBUTE)?;
    let after_value = after_attribute
        .strip_prefix(EMPTY_VALUE)
        .unwrap_or(after_attribute);
    let content = after_value
        .trim_start_matches(is_html_space)
        .strip_prefix(TAG_CLOSE)?;
    let text_length = content.find(TAG_OPEN)?;
    let text = content.get(..text_length)?;
    if text.len() <= SEPARATOR.len() || !text.ends_with(SEPARATOR) {
        return None;
    }
    let rest = content
        .get(text_length..)?
        .strip_prefix(MARKED_CLOSE)?
        .trim_start_matches(is_html_space)
        .strip_prefix(TAG_CLOSE)?;
    Some(html.len() - rest.len())
}

fn is_html_space(ch: char) -> bool {
    ch.is_ascii_whitespace()
}

fn shows_text(html: &str) -> bool {
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            TAG_OPEN => in_tag = true,
            TAG_CLOSE => in_tag = false,
            ch if !in_tag && !ch.is_whitespace() => return true,
            _ => {}
        }
    }
    false
}
