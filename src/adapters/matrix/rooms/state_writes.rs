use matrix_sdk::config::RequestConfig;
use matrix_sdk::ruma::RoomId;
use matrix_sdk::ruma::api::client::state::get_state_event_for_key::v3::Request as StateRequest;
use matrix_sdk::ruma::api::client::state::send_state_event::v3::Request;
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::events::{AnyStateEventContent, StateEventType};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::{Client, HttpError, Room};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::adapters::matrix::permissions::{may_change, written_as};
use crate::adapters::matrix::requests::absent_as_none;
use crate::domain::room_edit::RoomSetting;
use crate::error::{AppError, Result};

const OF_THE_ROOM: &str = "";

pub(super) async fn refuse_unpermitted(room: &Room, setting: RoomSetting) -> Result<()> {
    if may_change(room, setting).await {
        Ok(())
    } else {
        Err(AppError::SendNotAllowed)
    }
}

pub(super) async fn state_content(
    room: &Room,
    kind: StateEventType,
    state_key: &str,
) -> Result<Option<Map<String, Value>>> {
    let request = StateRequest::new(room.room_id().to_owned(), kind, state_key.to_owned());
    let sent = room
        .client()
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await;
    match absent_as_none(sent)? {
        Some(response) => Ok(Some(serde_json::from_str(response.event_or_content.get())?)),
        None => Ok(None),
    }
}

pub(super) async fn present_content(
    room: &Room,
    setting: RoomSetting,
) -> Result<Option<Map<String, Value>>> {
    state_content(room, written_as(setting), OF_THE_ROOM).await
}

pub(super) async fn current_content(
    room: &Room,
    setting: RoomSetting,
) -> Result<Map<String, Value>> {
    Ok(present_content(room, setting).await?.unwrap_or_default())
}

pub(super) async fn write_setting(
    room: &Room,
    setting: RoomSetting,
    content: &(impl Serialize + Sync),
) -> Result<()> {
    send_state(
        &room.client(),
        room.room_id(),
        written_as(setting),
        OF_THE_ROOM,
        content,
    )
    .await
}

pub(super) async fn send_state(
    client: &Client,
    room_id: &RoomId,
    kind: StateEventType,
    state_key: &str,
    content: &(impl Serialize + Sync),
) -> Result<()> {
    let request = Request::new_raw(
        room_id.to_owned(),
        kind,
        state_key.to_owned(),
        Raw::new(content)?.cast_unchecked::<AnyStateEventContent>(),
    );
    client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map(drop)
        .map_err(|e| refused(&e))
}

fn refused(error: &HttpError) -> AppError {
    match error.client_api_error_kind() {
        Some(ErrorKind::TooLarge) => AppError::EventRefusedAsTooLarge,
        _ => AppError::other(error),
    }
}
