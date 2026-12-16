use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use futures_util::StreamExt;
use matrix_sdk::Client;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::ruma::OwnedUserId;
use matrix_sdk::ruma::api::client::config::{get_global_account_data, set_global_account_data};
use matrix_sdk::ruma::events::{AnyGlobalAccountDataEvent, GlobalAccountDataEventType};
use matrix_sdk::ruma::serde::Raw;
use mime::Mime;
use serde_json::{Map, Value};
use tokio::fs;
use tokio::sync::mpsc;

use super::message_profile::profile_of_object;
use super::requests::absent_as_none;
use super::session::ClientHandle;
use super::user_info::own_user;
use crate::adapters::profile_fallback::{PROFILE_ID_FIELD, PROFILE_NAME_FIELD};
use crate::domain::media::PickedAttachment;
use crate::domain::profile_book::{
    AvatarWrite, DefaultProfile, ProfileBook, ProfileWrite, SavedProfile, Trigger,
};
use crate::error::{AppError, Result};
use crate::ports::matrix::ProfilePort;

const PROFILES_TYPE: &str = "fi.mau.msc4461.per_message_profiles.v3";
const TYPE_FIELD: &str = "type";
const CONTENT_FIELD: &str = "content";
const PROFILES_FIELD: &str = "profiles";
const DEFAULT_FIELD: &str = "default_profile_id";
const TRIGGERS_FIELD: &str = "triggers";
const PREFIX_FIELD: &str = "prefix";
const SUFFIX_FIELD: &str = "suffix";
const KEEP_FIELD: &str = "keep_trigger";
const AVATAR_URL_FIELD: &str = "avatar_url";
const AVATAR_FILE_FIELD: &str = "avatar_file";

pub(super) struct MatrixProfiles {
    matrix: Arc<ClientHandle>,
}

impl MatrixProfiles {
    pub(super) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self { matrix }
    }
}

#[async_trait]
impl ProfilePort for MatrixProfiles {
    async fn follow_profiles(&self, book_tx: mpsc::Sender<ProfileBook>) -> Result<()> {
        let client = self.matrix.client().await?;
        let observed = client.observe_events::<Raw<AnyGlobalAccountDataEvent>, ()>();
        let mut events = observed.subscribe();
        if book_tx.send(stored_book(&client).await).await.is_err() {
            return Ok(());
        }
        while let Some((event, ())) = events.next().await {
            if event.get_field::<String>(TYPE_FIELD).ok().flatten().as_deref() != Some(PROFILES_TYPE)
            {
                continue;
            }
            let content = event.get_field::<Value>(CONTENT_FIELD).ok().flatten();
            if book_tx.send(book_of(content.as_ref())).await.is_err() {
                return Ok(());
            }
        }
        Ok(())
    }

    async fn save_profile(&self, write: &ProfileWrite) -> Result<()> {
        let client = self.matrix.client().await?;
        let own = own_user(&client)?;
        let mut content = fetched_content(&client, &own).await?;
        let profiles = profile_list(&mut content)?;
        let id = Value::from(write.id.as_str());
        let kept = profiles
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .find(|profile| profile.get(PROFILE_ID_FIELD) == Some(&id));
        if let Some(profile) = kept {
            written_into(profile, write);
        } else {
            let mut profile = Map::new();
            profile.insert(PROFILE_ID_FIELD.to_owned(), id.clone());
            written_into(&mut profile, write);
            profiles.push(Value::Object(profile));
        }
        if write.by_default {
            content.insert(DEFAULT_FIELD.to_owned(), id);
        } else if content.get(DEFAULT_FIELD) == Some(&id) {
            content.insert(DEFAULT_FIELD.to_owned(), Value::Null);
        }
        put_content(&client, &own, content).await
    }

    async fn remove_profile(&self, id: &str) -> Result<()> {
        let client = self.matrix.client().await?;
        let own = own_user(&client)?;
        let mut content = fetched_content(&client, &own).await?;
        let id = Value::from(id);
        profile_list(&mut content)?.retain(|profile| profile.get(PROFILE_ID_FIELD) != Some(&id));
        if content.get(DEFAULT_FIELD) == Some(&id) {
            content.insert(DEFAULT_FIELD.to_owned(), Value::Null);
        }
        put_content(&client, &own, content).await
    }

    async fn upload_avatar(&self, picked: &PickedAttachment) -> Result<String> {
        let client = self.matrix.client().await?;
        let mimetype: Mime = picked.mimetype.parse().map_err(AppError::other)?;
        let data = fs::read(&picked.path).await?;
        let uploaded = client
            .media()
            .upload(&mimetype, data, None)
            .await
            .map_err(AppError::other)?;
        Ok(uploaded.content_uri.to_string())
    }

    async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        self.matrix.fetch_avatars(mxcs).await
    }
}

async fn stored_book(client: &Client) -> ProfileBook {
    let stored = client
        .account()
        .account_data_raw(GlobalAccountDataEventType::from(PROFILES_TYPE))
        .await
        .ok()
        .flatten()
        .and_then(|raw| raw.deserialize_as_unchecked::<Value>().ok());
    book_of(stored.as_ref())
}

fn book_of(content: Option<&Value>) -> ProfileBook {
    let Some(content) = content else {
        return ProfileBook::default();
    };
    let mut seen = HashSet::new();
    ProfileBook {
        default: default_of(content.get(DEFAULT_FIELD)),
        profiles: content
            .get(PROFILES_FIELD)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .filter_map(saved_profile)
            .filter(|profile| seen.insert(profile.id.clone()))
            .collect(),
    }
}

fn default_of(field: Option<&Value>) -> DefaultProfile {
    match field.and_then(Value::as_str) {
        Some("") => DefaultProfile::Nobody,
        Some(id) => DefaultProfile::Profile(id.to_owned()),
        None => DefaultProfile::Inherit,
    }
}

fn saved_profile(object: &Map<String, Value>) -> Option<SavedProfile> {
    let profile = profile_of_object(object)?;
    Some(SavedProfile {
        id: profile.id,
        name: profile.name,
        avatar: profile.avatar,
        triggers: object
            .get(TRIGGERS_FIELD)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(trigger_of)
            .collect(),
    })
}

fn trigger_of(trigger: &Value) -> Option<Trigger> {
    let condition = |field| trigger.get(field).and_then(Value::as_str).unwrap_or_default();
    Trigger::new(
        condition(PREFIX_FIELD),
        condition(SUFFIX_FIELD),
        trigger.get(KEEP_FIELD) == Some(&Value::Bool(true)),
    )
}

fn written_into(profile: &mut Map<String, Value>, write: &ProfileWrite) {
    profile.insert(PROFILE_NAME_FIELD.to_owned(), Value::from(write.name.as_str()));
    match &write.avatar {
        AvatarWrite::Keep => {}
        AvatarWrite::Set(mxc) => {
            profile.remove(AVATAR_FILE_FIELD);
            profile.insert(AVATAR_URL_FIELD.to_owned(), Value::from(mxc.as_str()));
        }
        AvatarWrite::Remove => {
            profile.remove(AVATAR_FILE_FIELD);
            profile.remove(AVATAR_URL_FIELD);
        }
    }
    profile.insert(
        TRIGGERS_FIELD.to_owned(),
        write.triggers.iter().map(trigger_object).collect(),
    );
}

fn trigger_object(trigger: &Trigger) -> Value {
    let mut object = Map::new();
    if !trigger.prefix.is_empty() {
        object.insert(PREFIX_FIELD.to_owned(), Value::from(trigger.prefix.as_str()));
    }
    if !trigger.suffix.is_empty() {
        object.insert(SUFFIX_FIELD.to_owned(), Value::from(trigger.suffix.as_str()));
    }
    if trigger.keep {
        object.insert(KEEP_FIELD.to_owned(), Value::Bool(true));
    }
    Value::Object(object)
}

fn profile_list(content: &mut Map<String, Value>) -> Result<&mut Vec<Value>> {
    content
        .entry(PROFILES_FIELD)
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| AppError::Other(format!("{PROFILES_TYPE} holds no list of profiles")))
}

async fn fetched_content(client: &Client, own: &OwnedUserId) -> Result<Map<String, Value>> {
    let request = get_global_account_data::v3::Request::new(
        own.clone(),
        GlobalAccountDataEventType::from(PROFILES_TYPE),
    );
    let sent = client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await;
    let Some(response) = absent_as_none(sent)? else {
        return Ok(Map::new());
    };
    match serde_json::from_str(response.account_data.json().get()) {
        Ok(Value::Object(content)) => Ok(content),
        Ok(_) => Err(AppError::Other(format!("{PROFILES_TYPE} is not an object"))),
        Err(e) => Err(AppError::other(e)),
    }
}

async fn put_content(client: &Client, own: &OwnedUserId, content: Map<String, Value>) -> Result<()> {
    let data = Raw::new(&Value::Object(content))
        .map_err(AppError::other)?
        .cast_unchecked();
    let request = set_global_account_data::v3::Request::new_raw(
        own.clone(),
        GlobalAccountDataEventType::from(PROFILES_TYPE),
        data,
    );
    client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map(drop)
        .map_err(AppError::other)
}
