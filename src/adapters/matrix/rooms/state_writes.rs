use matrix_sdk::config::RequestConfig;
use matrix_sdk::ruma::api::client::state::send_state_event::v3::Request;
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::events::AnyStateEventContent;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::{HttpError, Room};
use serde::Serialize;

use crate::adapters::matrix::permissions::{may_change, written_as};
use crate::domain::room_edit::RoomSetting;
use crate::error::{AppError, Result};

pub(super) async fn refuse_unpermitted(room: &Room, setting: RoomSetting) -> Result<()> {
    if may_change(room, setting).await {
        Ok(())
    } else {
        Err(AppError::SendNotAllowed)
    }
}

pub(super) async fn write_setting(
    room: &Room,
    setting: RoomSetting,
    content: &(impl Serialize + Sync),
) -> Result<()> {
    let request = Request::new_raw(
        room.room_id().to_owned(),
        written_as(setting),
        String::new(),
        Raw::new(content)?.cast_unchecked::<AnyStateEventContent>(),
    );
    room.client()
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
