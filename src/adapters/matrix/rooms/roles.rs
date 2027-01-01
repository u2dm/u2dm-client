use matrix_sdk::Room;
use matrix_sdk::ruma::UserId;

use super::power_levels::PowerLevelsContent;
use super::state_writes::write_setting;
use crate::adapters::matrix::permissions::{level_to_require, may_give_role};
use crate::domain::room_edit::RoomSetting;
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::error::{AppError, Result};

pub(super) async fn give_role(room: &Room, user: &UserId, role: GivenRole) -> Result<()> {
    if !may_give_role(room, user, role).await {
        return Err(AppError::SendNotAllowed);
    }
    let mut levels = PowerLevelsContent::of(room).await?;
    levels.give(user, role)?;
    write_setting(room, RoomSetting::Roles, &levels).await
}

pub(super) async fn require_role(
    room: &Room,
    permission: Permission,
    role: MemberRole,
) -> Result<()> {
    let Some(level) = level_to_require(room, permission, role).await else {
        return Err(AppError::SendNotAllowed);
    };
    let mut levels = PowerLevelsContent::of(room).await?;
    levels.require(permission, level)?;
    write_setting(room, RoomSetting::Roles, &levels).await
}
