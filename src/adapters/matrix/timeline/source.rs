use matrix_sdk::deserialized_responses::EncryptionInfo;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk_ui::timeline::EventTimelineItem;
use serde_json::Value;

use super::TimelineContext;
use crate::domain::timeline::{EventSource, SourceEncryption};

pub(super) fn of(event: &EventTimelineItem, ctx: &TimelineContext<'_>) -> Option<EventSource> {
    let event_id = event.event_id()?.to_string();
    if let Some(revealed) = ctx.refused.revealed(event) {
        return Some(EventSource {
            event_id,
            json: pretty_raw(revealed.event.raw())?,
            edit_json: None,
            encryption: decrypted(revealed.event.encryption_info()?),
        });
    }
    let json = pretty_raw(event.original_json()?)?;
    let edit_json = event.latest_edit_json().and_then(pretty_raw);
    Some(EventSource {
        event_id,
        json,
        edit_json,
        encryption: encryption(event),
    })
}

fn encryption(event: &EventTimelineItem) -> SourceEncryption {
    if event.content().is_unable_to_decrypt() {
        return SourceEncryption::Undecryptable;
    }
    event
        .encryption_info()
        .map_or(SourceEncryption::Plain, decrypted)
}

fn decrypted(info: &EncryptionInfo) -> SourceEncryption {
    SourceEncryption::Decrypted {
        details: serde_json::to_string_pretty(info).unwrap_or_default(),
    }
}

fn pretty_raw<T>(raw: &Raw<T>) -> Option<String> {
    let value: Value = serde_json::from_str(raw.json().get()).ok()?;
    serde_json::to_string_pretty(&value).ok()
}
