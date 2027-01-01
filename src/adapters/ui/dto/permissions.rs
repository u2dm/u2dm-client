use slint::SharedString;

use crate::commands::view::{PermissionRow, RoleStanding};
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::{Permission, RequiredRole};

pub struct PermissionDto {
    pub permission: Permission,
    pub role: MemberRole,
    pub mixed: bool,
    pub custom: SharedString,
    pub standing: RoleStanding,
}

pub fn permission_to_dto(row: &PermissionRow) -> PermissionDto {
    let PermissionRow {
        permission,
        required,
        standing,
    } = *row;
    let (role, custom) = match required {
        RequiredRole::Role(role) => (role, SharedString::default()),
        RequiredRole::Mixed => (MemberRole::Member, SharedString::default()),
        RequiredRole::Custom(level) => (MemberRole::Owner, SharedString::from(level.to_string())),
    };
    PermissionDto {
        permission,
        role,
        mixed: required == RequiredRole::Mixed,
        custom,
        standing,
    }
}
