use std::sync::Arc;

use matrix_sdk::check_validity_of_replacement_events;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::ruma::MxcUri;
use matrix_sdk::ruma::events::room::{EncryptedFile, MediaSource};
use matrix_sdk::ruma::events::{AnyMessageLikeEventContent, AnySyncTimelineEvent};
use matrix_sdk::ruma::serde::Raw;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::media::file_content;
use crate::domain::media::{AvatarImage, ContentKey};
use crate::domain::message_profile::{MessageProfile, ProfileAvatar};

const PROFILE_FIELDS: [&str; 2] = ["m.per_message_profile", "com.beeper.per_message_profile"];
const PROFILED_TYPES: [&str; 2] = ["m.room.message", "m.sticker"];
const ENCRYPTED_TYPE: &str = "m.room.encrypted";
const TYPE_FIELD: &str = "type";
const CONTENT_FIELD: &str = "content";
const RELATION_FIELD: &str = "m.relates_to";
const RELATION_TYPE_FIELD: &str = "rel_type";
const REPLACEMENT: &str = "m.replace";
const NEW_CONTENT_FIELD: &str = "m.new_content";
const ID_FIELD: &str = "id";
const NAME_FIELD: &str = "displayname";
const AVATAR_URL_FIELD: &str = "avatar_url";
const AVATAR_FILE_FIELD: &str = "avatar_file";
const HAS_FALLBACK_FIELD: &str = "has_fallback";

pub(super) fn profile_in(content: &Value) -> Option<MessageProfile> {
    let profile = profile_object(content)?;
    let id = profile.get(ID_FIELD)?.as_str()?;
    let name = match profile.get(NAME_FIELD) {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name.as_str()),
        Some(_) => return None,
    };
    let fallback = profile.get(HAS_FALLBACK_FIELD) == Some(&Value::Bool(true));
    MessageProfile::new(id, name, avatar_of(profile), fallback)
}

pub(super) fn profile_of_event(event: &Raw<AnySyncTimelineEvent>) -> Option<MessageProfile> {
    let content = event.get_field::<Value>(CONTENT_FIELD).ok()??;
    profile_in(shown_content(&content))
}

pub(super) enum StoredProfile {
    Read(Option<MessageProfile>),
    Undecrypted,
}

pub(super) fn profile_of_versions(
    original: &TimelineEvent,
    edits: &[TimelineEvent],
) -> StoredProfile {
    let event_type = original
        .raw()
        .get_field::<String>(TYPE_FIELD)
        .ok()
        .flatten();
    match event_type.as_deref() {
        Some(ENCRYPTED_TYPE) => StoredProfile::Undecrypted,
        Some(event_type) if PROFILED_TYPES.contains(&event_type) => {
            let shown = edits
                .iter()
                .rev()
                .find(|edit| replaces(original, edit))
                .unwrap_or(original);
            StoredProfile::Read(profile_of_event(shown.raw()))
        }
        _ => StoredProfile::Read(None),
    }
}

fn replaces(original: &TimelineEvent, edit: &TimelineEvent) -> bool {
    check_validity_of_replacement_events(
        original.raw(),
        original.encryption_info().map(Arc::as_ref),
        edit.raw(),
        edit.encryption_info().map(Arc::as_ref),
    )
    .is_ok()
}

pub(super) fn profile_of_content(
    content: &Raw<AnyMessageLikeEventContent>,
) -> Option<MessageProfile> {
    let content = content.deserialize_as_unchecked::<Value>().ok()?;
    profile_in(shown_content(&content))
}

pub(super) fn encrypted_avatar_of_event(
    event: &Raw<AnySyncTimelineEvent>,
    wanted: &ContentKey,
) -> Option<MediaSource> {
    let content = event.get_field::<Value>(CONTENT_FIELD).ok()??;
    let source = encrypted_avatar(profile_object(shown_content(&content))?)?;
    (file_content(&source) == *wanted).then_some(source)
}

fn profile_object(content: &Value) -> Option<&Map<String, Value>> {
    PROFILE_FIELDS
        .iter()
        .find_map(|field| content.get(field).filter(|value| !value.is_null()))?
        .as_object()
}

fn shown_content(content: &Value) -> &Value {
    let replaces = content
        .get(RELATION_FIELD)
        .and_then(|relation| relation.get(RELATION_TYPE_FIELD))
        .and_then(Value::as_str)
        == Some(REPLACEMENT);
    match content.get(NEW_CONTENT_FIELD) {
        Some(new_content) if replaces => new_content,
        _ => content,
    }
}

fn avatar_of(profile: &Map<String, Value>) -> ProfileAvatar {
    if let Some(source) = encrypted_avatar(profile) {
        return ProfileAvatar::Image(AvatarImage::Encrypted(file_content(&source)));
    }
    match profile.get(AVATAR_URL_FIELD).and_then(Value::as_str) {
        Some("") => ProfileAvatar::Cleared,
        Some(url) if <&MxcUri>::from(url).is_valid() => {
            ProfileAvatar::Image(AvatarImage::Mxc(url.to_owned()))
        }
        _ => ProfileAvatar::Member,
    }
}

fn encrypted_avatar(profile: &Map<String, Value>) -> Option<MediaSource> {
    let file = EncryptedFile::deserialize(profile.get(AVATAR_FILE_FIELD)?).ok()?;
    file.url
        .is_valid()
        .then(|| MediaSource::Encrypted(Box::new(file)))
}
