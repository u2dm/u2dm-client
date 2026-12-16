use ruma::events::room::message::{MessageType, TextMessageEventContent};
use serde_json::{Map, Value};

use super::profile_fallback::{
    self, HAS_FALLBACK_FIELD, PROFILE_ID_FIELD, PROFILE_NAME_FIELD, UNSTABLE_PROFILE_FIELD,
};
use crate::domain::media::AvatarImage;
use crate::domain::message_profile::ProfileAvatar;
use crate::domain::profile_book::SavedProfile;

const TRIGGERS_FIELD: &str = "triggers";
const AVATAR_URL_FIELD: &str = "avatar_url";
const CLEARED_AVATAR: &str = "";

#[derive(Debug, Clone, Copy)]
pub struct SentProfile<'a> {
    profile: &'a SavedProfile,
    fallback: Option<&'a str>,
}

impl<'a> SentProfile<'a> {
    pub fn with_fallback(profile: &'a SavedProfile) -> Self {
        Self {
            profile,
            fallback: profile.name.as_deref(),
        }
    }

    pub const fn without_fallback(profile: &'a SavedProfile) -> Self {
        Self {
            profile,
            fallback: None,
        }
    }

    pub const fn fallback(self) -> Option<&'a str> {
        self.fallback
    }

    pub fn msgtype(self, msgtype: MessageType) -> MessageType {
        match self.fallback {
            Some(name) => profile_fallback::msgtype_with(msgtype, name),
            None => msgtype,
        }
    }

    pub fn caption(
        self,
        caption: Option<TextMessageEventContent>,
        filename: &str,
    ) -> Option<TextMessageEventContent> {
        let Some(name) = self.fallback else {
            return caption;
        };
        let caption = caption.unwrap_or_else(|| TextMessageEventContent::plain(filename));
        Some(profile_fallback::text_with(caption, name))
    }

    pub fn carried_into(self, content: &mut Map<String, Value>) {
        content.insert(UNSTABLE_PROFILE_FIELD.to_owned(), self.object());
    }

    fn object(self) -> Value {
        let mut object = match serde_json::from_str(self.profile.outgoing.json()) {
            Ok(Value::Object(object)) => object,
            _ => self.known_fields(),
        };
        object.remove(TRIGGERS_FIELD);
        object.insert(
            PROFILE_ID_FIELD.to_owned(),
            Value::from(self.profile.id.as_str()),
        );
        if self.fallback.is_some() {
            object.insert(HAS_FALLBACK_FIELD.to_owned(), Value::Bool(true));
        } else {
            object.remove(HAS_FALLBACK_FIELD);
        }
        Value::Object(object)
    }

    fn known_fields(self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(name) = &self.profile.name {
            fields.insert(PROFILE_NAME_FIELD.to_owned(), Value::from(name.as_str()));
        }
        let avatar = match &self.profile.avatar {
            ProfileAvatar::Image(AvatarImage::Mxc(mxc)) => Some(mxc.as_str()),
            ProfileAvatar::Cleared => Some(CLEARED_AVATAR),
            ProfileAvatar::Image(AvatarImage::Encrypted(_)) | ProfileAvatar::Member => None,
        };
        if let Some(avatar) = avatar {
            fields.insert(AVATAR_URL_FIELD.to_owned(), Value::from(avatar));
        }
        fields
    }
}
