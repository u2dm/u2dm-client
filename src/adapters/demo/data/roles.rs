use std::collections::{HashMap, HashSet};

use super::lists::RoomOverrides;
use super::{data, own_user};
use crate::adapters::demo::dto::{PermissionsDto, RoleDto, SpaceDto};
use crate::adapters::demo::{room_edit, user_info};
use crate::domain::room_info::{ADMIN_LEVEL, MODERATOR_LEVEL, MemberRole};
use crate::domain::room_permissions::{Permission, PermissionLevel, Permissions};
use crate::domain::room_roles::{GivenRole, OWNERS_ONLY_LEVEL, PowerLevel, RoomRoles};
use crate::domain::user_info::UserId;

#[derive(Default, Clone, Copy)]
struct Fixture {
    roles: Option<&'static HashMap<String, RoleDto>>,
    permissions: Option<&'static PermissionsDto>,
}

fn fixture_of(room_id: &str) -> Fixture {
    let data = data();
    let room = data
        .rooms
        .iter()
        .find(|room| room.id == room_id)
        .map(|room| (&room.roles, &room.permissions));
    let space = || {
        data.spaces
            .iter()
            .find(|space| space.id() == room_id)
            .map(|space| (SpaceDto::roles(space), &space.permissions))
    };
    let (roles, permissions) = room.or_else(space).unzip();
    Fixture { roles, permissions }
}

fn raise_to_admin(roles: &mut RoomRoles) {
    let own = roles.own.clone();
    if roles.level_of(&own) < PowerLevel::from(GivenRole::Admin) {
        roles.levels.insert(own, ADMIN_LEVEL);
    }
}

fn usual_level(permission: Permission, has_owners: bool) -> i64 {
    match permission {
        Permission::SendMessages
        | Permission::React
        | Permission::JoinCalls
        | Permission::Invite => GivenRole::Member.level(),
        Permission::NotifyEveryone
        | Permission::DeleteMessages
        | Permission::PinMessages
        | Permission::Remove
        | Permission::Ban
        | Permission::AddRooms
        | Permission::ChangeDetails
        | Permission::ChangeAddresses
        | Permission::ChangeAccess => MODERATOR_LEVEL,
        Permission::ChangeRoles => room_edit::level_to_change_roles(),
        Permission::Upgrade if has_owners => OWNERS_ONLY_LEVEL,
        Permission::ChangeHistory | Permission::TurnOnEncryption | Permission::Upgrade => {
            ADMIN_LEVEL
        }
    }
}

pub fn roles_at_first(room_id: &str) -> RoomRoles {
    let fixture = fixture_of(room_id);
    let mut owners = HashSet::new();
    let mut levels = HashMap::new();
    for (user_id, role) in fixture.roles.into_iter().flatten() {
        let user_id = UserId::new(user_id);
        match role.to_level() {
            PowerLevel::Unlimited => drop(owners.insert(user_id)),
            PowerLevel::Number(level) => drop(levels.insert(user_id, level)),
        }
    }
    let permissions = Permissions::of(|permission| {
        fixture
            .permissions
            .and_then(|named| named.level(permission))
            .unwrap_or_else(|| PermissionLevel::at(usual_level(permission, !owners.is_empty())))
    });
    let mut roles = RoomRoles {
        own: UserId::new(own_user()),
        owners,
        levels,
        everyone_else: GivenRole::Member.level(),
        permissions,
    };
    if user_info::scenario().admin {
        raise_to_admin(&mut roles);
    }
    roles
}

fn permissions_with(roles: &RoomRoles, required: &HashMap<Permission, MemberRole>) -> Permissions {
    Permissions::of(|permission| {
        required.get(&permission).map_or_else(
            || roles.permissions.level(permission),
            |role| PermissionLevel::at(roles.level_requiring(*role)),
        )
    })
}

pub fn roles_in(room_id: &str, overrides: &RoomOverrides) -> RoomRoles {
    let replacement = overrides
        .replacements
        .iter()
        .find(|new| new.room.id.as_ref() == room_id);
    let mut roles = replacement.map_or_else(
        || roles_at_first(room_id),
        |new| RoomRoles::clone(&new.room.roles),
    );
    if overrides
        .created
        .iter()
        .any(|created| created.id == room_id)
    {
        raise_to_admin(&mut roles);
    }
    for (user_id, role) in overrides.roles.get(room_id).into_iter().flatten() {
        roles.levels.insert(UserId::new(user_id), role.level());
    }
    if let Some(required) = overrides.required_roles.get(room_id) {
        roles.permissions = permissions_with(&roles, required);
    }
    roles
}
