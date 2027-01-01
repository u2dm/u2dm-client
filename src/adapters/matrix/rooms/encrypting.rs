use matrix_sdk::Room;
use matrix_sdk::ruma::events::room::encryption::{
    PossiblyRedactedRoomEncryptionEventContent, RoomEncryptionEventContent,
};
use matrix_sdk_base::RoomInfoNotableUpdateReasons;
use serde_json::Value;

use super::state_writes::{current_content, write_setting};
use crate::domain::room_edit::RoomSetting;
use crate::error::{AppError, Result};

const ALGORITHM_FIELD: &str = "algorithm";

async fn note_encrypted(room: &Room, content: Value) -> Result<()> {
    let content: PossiblyRedactedRoomEncryptionEventContent = serde_json::from_value(content)?;
    room.update_and_save_room_info(|mut info| {
        info.set_encryption_event(Some(content));
        info.mark_encryption_state_synced();
        info.mark_members_missing();
        (info, RoomInfoNotableUpdateReasons::empty())
    })
    .await
    .map_err(AppError::other)
}

pub(super) async fn turn_on_encryption(room: &Room) -> Result<()> {
    let present = current_content(room, RoomSetting::Encryption).await?;
    let content = if present.get(ALGORITHM_FIELD).is_some_and(Value::is_string) {
        tracing::debug!(room_id = %room.room_id(), "the room is already encrypted on the homeserver");
        Value::Object(present)
    } else {
        let content = RoomEncryptionEventContent::with_recommended_defaults();
        write_setting(room, RoomSetting::Encryption, &content).await?;
        serde_json::to_value(&content)?
    };
    note_encrypted(room, content).await
}
