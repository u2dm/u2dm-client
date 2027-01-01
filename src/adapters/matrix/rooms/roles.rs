use matrix_sdk::Room;
use matrix_sdk::ruma::OwnedUserId;
use matrix_sdk::ruma::events::room::power_levels::{RoomPowerLevels, RoomPowerLevelsSource};
use serde_json::{Map, Value, json};

use super::state_writes::{present_content, write_setting};
use crate::adapters::matrix::permissions::may_give_role;
use crate::domain::room_edit::RoomSetting;
use crate::domain::room_roles::GivenRole;
use crate::error::{AppError, Result};

const USERS_FIELD: &str = "users";
const USERS_DEFAULT_FIELD: &str = "users_default";

fn level_in(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn unlisted_people_are_members(content: &Map<String, Value>) -> bool {
    content
        .get(USERS_DEFAULT_FIELD)
        .is_none_or(|level| level_in(level) == Some(GivenRole::Member.level()))
}

fn levels_without_an_event(room: &Room) -> Map<String, Value> {
    let rules = room.clone_info().room_version_rules_or_default();
    let levels = RoomPowerLevels::new(
        RoomPowerLevelsSource::None,
        &rules.authorization,
        room.creators().into_iter().flatten(),
    );
    Map::from_iter([(USERS_FIELD.to_owned(), json!(levels.users))])
}

fn with_role(
    mut content: Map<String, Value>,
    user: &OwnedUserId,
    role: GivenRole,
) -> Result<Map<String, Value>> {
    let unlisted = role == GivenRole::Member && unlisted_people_are_members(&content);
    let users = content
        .entry(USERS_FIELD)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| AppError::Other("the room's power levels do not parse".to_owned()))?;
    if unlisted {
        users.remove(user.as_str());
    } else {
        users.insert(user.to_string(), Value::from(role.level()));
    }
    Ok(content)
}

pub(super) async fn give_role(room: &Room, user: &OwnedUserId, role: GivenRole) -> Result<()> {
    if !may_give_role(room, user, role).await {
        return Err(AppError::SendNotAllowed);
    }
    let present = present_content(room, RoomSetting::Roles)
        .await?
        .unwrap_or_else(|| levels_without_an_event(room));
    let content = with_role(present, user, role)?;
    write_setting(room, RoomSetting::Roles, &content).await
}
