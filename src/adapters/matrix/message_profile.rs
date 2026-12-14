use matrix_sdk::ruma::MxcUri;
use matrix_sdk::ruma::events::AnySyncTimelineEvent;
use matrix_sdk::ruma::serde::Raw;
use serde_json::{Map, Value};

use crate::domain::message_profile::{MessageProfile, ProfileAvatar};

const PROFILE_FIELDS: [&str; 2] = ["m.per_message_profile", "com.beeper.per_message_profile"];
const CONTENT_FIELD: &str = "content";
const RELATION_FIELD: &str = "m.relates_to";
const RELATION_TYPE_FIELD: &str = "rel_type";
const REPLACEMENT: &str = "m.replace";
const NEW_CONTENT_FIELD: &str = "m.new_content";
const ID_FIELD: &str = "id";
const NAME_FIELD: &str = "displayname";
const AVATAR_URL_FIELD: &str = "avatar_url";
const HAS_FALLBACK_FIELD: &str = "has_fallback";

pub(super) fn profile_in(content: &Value) -> Option<MessageProfile> {
    let profile = PROFILE_FIELDS
        .iter()
        .find_map(|field| content.get(field).filter(|value| !value.is_null()))?
        .as_object()?;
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
    match profile.get(AVATAR_URL_FIELD).and_then(Value::as_str) {
        Some("") => ProfileAvatar::Cleared,
        Some(url) if <&MxcUri>::from(url).is_valid() => ProfileAvatar::Plain(url.to_owned()),
        _ => ProfileAvatar::Member,
    }
}
