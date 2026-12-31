use std::sync::Arc;

use async_trait::async_trait;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::ruma::api::client::alias::{create_alias, delete_alias, get_alias};
use matrix_sdk::ruma::api::client::directory::{get_room_visibility, set_room_visibility};
use matrix_sdk::ruma::api::client::room::{Visibility, aliases};
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::exports::http::StatusCode;
use matrix_sdk::ruma::{OwnedRoomAliasId, RoomAliasId};
use matrix_sdk::{HttpError, Room};
use serde_json::{Map, Value};

use super::state_writes::{current_content, refuse_unpermitted, write_setting};
use crate::adapters::matrix::requests::absent_as_none;
use crate::adapters::matrix::session::ClientHandle;
use crate::domain::room::RoomId;
use crate::domain::room_addresses::{
    AddressChange, AddressFailure, AddressResult, ListingFailure, ListingResult, RoomAddresses,
    ServerAddresses,
};
use crate::domain::room_edit::RoomSetting;
use crate::error::{AppError, Result};
use crate::ports::matrix::RoomAddressPort;

const MAIN_FIELD: &str = "alias";
const OTHERS_FIELD: &str = "alt_aliases";

fn published_in(content: &Map<String, Value>) -> RoomAddresses {
    let alias = |value: &Value| {
        value
            .as_str()
            .filter(|alias| !alias.is_empty())
            .map(str::to_owned)
    };
    let others = content
        .get(OTHERS_FIELD)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(alias);
    RoomAddresses::new(content.get(MAIN_FIELD).and_then(alias), others)
}

fn publishing(mut content: Map<String, Value>, addresses: &RoomAddresses) -> Map<String, Value> {
    content.remove(MAIN_FIELD);
    content.remove(OTHERS_FIELD);
    if let Some(main) = addresses.main() {
        content.insert(MAIN_FIELD.to_owned(), Value::from(main));
    }
    if !addresses.others().is_empty() {
        content.insert(OTHERS_FIELD.to_owned(), Value::from(addresses.others()));
    }
    content
}

fn answered_with(error: &HttpError, status: StatusCode) -> bool {
    error
        .as_client_api_error()
        .is_some_and(|answer| answer.status_code == status)
}

fn address_failure(error: &HttpError) -> AddressFailure {
    if answered_with(error, StatusCode::FORBIDDEN) {
        return AddressFailure::Refused;
    }
    match error.client_api_error_kind() {
        Some(ErrorKind::Exclusive) => AddressFailure::Refused,
        Some(ErrorKind::InvalidParam) => AddressFailure::Unusable,
        _ => AddressFailure::Failed,
    }
}

fn listing_failure(error: &HttpError) -> ListingFailure {
    if answered_with(error, StatusCode::FORBIDDEN) {
        ListingFailure::Refused
    } else {
        ListingFailure::Failed
    }
}

async fn confirm_leads_to(room: &Room, alias: OwnedRoomAliasId) -> AddressResult {
    let request = get_alias::v3::Request::new(alias.clone());
    let found = room
        .client()
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map_err(|e| {
            tracing::warn!(%alias, "could not look up an address already in use: {e}");
            AddressFailure::Failed
        })?;
    if found.room_id == room.room_id() {
        tracing::debug!(%alias, "the address already leads to the room");
        Ok(())
    } else {
        tracing::debug!(%alias, "the address leads to another room");
        Err(AddressFailure::Taken)
    }
}

async fn local_aliases(room: &Room) -> Result<Vec<String>> {
    let request = aliases::v3::Request::new(room.room_id().to_owned());
    room.client()
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map(|response| response.aliases.iter().map(ToString::to_string).collect())
        .map_err(AppError::other)
}

async fn is_listed(room: &Room) -> Result<bool> {
    let request = get_room_visibility::v3::Request::new(room.room_id().to_owned());
    room.client()
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map(|response| response.visibility == Visibility::Public)
        .map_err(AppError::other)
}

pub(in crate::adapters::matrix) struct MatrixRoomAddresses {
    matrix: Arc<ClientHandle>,
}

impl MatrixRoomAddresses {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self { matrix }
    }
}

#[async_trait]
impl RoomAddressPort for MatrixRoomAddresses {
    async fn server_addresses(&self, room_id: &RoomId) -> Result<ServerAddresses> {
        let room = self.matrix.room(room_id).await?;
        let (local, listed) = tokio::join!(local_aliases(&room), is_listed(&room));
        Ok(ServerAddresses {
            local: local?,
            listed: listed?,
        })
    }

    async fn create_address(&self, room_id: &RoomId, alias: &str) -> AddressResult {
        let room = self
            .matrix
            .room(room_id)
            .await
            .map_err(|_| AddressFailure::Failed)?;
        let alias = RoomAliasId::parse(alias).map_err(|e| {
            tracing::warn!(alias, "not a room address: {e}");
            AddressFailure::Unusable
        })?;
        let request = create_alias::v3::Request::new(alias.clone(), room.room_id().to_owned());
        let created = room
            .client()
            .send(request)
            .with_request_config(RequestConfig::short_retry())
            .await;
        match created {
            Ok(_) => {
                tracing::info!(%room_id, %alias, "created an address of the room");
                Ok(())
            }
            Err(e) if answered_with(&e, StatusCode::CONFLICT) => {
                confirm_leads_to(&room, alias).await
            }
            Err(e) => {
                tracing::warn!(%room_id, %alias, "the homeserver did not create the address: {e}");
                Err(address_failure(&e))
            }
        }
    }

    async fn delete_address(&self, alias: &str) -> Result<()> {
        let client = self.matrix.client().await?;
        let alias = RoomAliasId::parse(alias).map_err(AppError::other)?;
        let sent = client
            .send(delete_alias::v3::Request::new(alias.clone()))
            .with_request_config(RequestConfig::short_retry())
            .await;
        let deleted = absent_as_none(sent)?.is_some();
        tracing::info!(%alias, deleted, "the address leads to no room any more");
        Ok(())
    }

    async fn publish_address(
        &self,
        room_id: &RoomId,
        change: &AddressChange,
    ) -> Result<RoomAddresses> {
        let room = self.matrix.room(room_id).await?;
        refuse_unpermitted(&room, RoomSetting::Addresses).await?;
        let content = current_content(&room, RoomSetting::Addresses).await?;
        let published = published_in(&content);
        let wanted = published.after(change);
        if wanted == published {
            tracing::debug!(%room_id, ?change, "the room's addresses already say so");
            return Ok(published);
        }
        write_setting(&room, RoomSetting::Addresses, &publishing(content, &wanted)).await?;
        tracing::info!(%room_id, ?change, "changed the addresses the room publishes");
        Ok(wanted)
    }

    async fn set_listed(&self, room_id: &RoomId, listed: bool) -> ListingResult {
        let room = self
            .matrix
            .room(room_id)
            .await
            .map_err(|_| ListingFailure::Failed)?;
        let visibility = if listed {
            Visibility::Public
        } else {
            Visibility::Private
        };
        let request = set_room_visibility::v3::Request::new(room.room_id().to_owned(), visibility);
        let sent = room
            .client()
            .send(request)
            .with_request_config(RequestConfig::short_retry())
            .await;
        match sent {
            Ok(_) => {
                tracing::info!(%room_id, listed, "changed whether the directory lists the room");
                Ok(())
            }
            Err(e) => {
                tracing::warn!(%room_id, listed, "failed to change whether the directory lists the room: {e}");
                Err(listing_failure(&e))
            }
        }
    }
}
