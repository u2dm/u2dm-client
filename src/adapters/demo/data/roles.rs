use std::collections::{HashMap, HashSet};

use super::lists::RoomOverrides;
use super::{data, own_user};
use crate::adapters::demo::dto::{RoleDto, SpaceDto};
use crate::adapters::demo::{room_edit, user_info};
use crate::domain::room_info::{ADMIN_LEVEL, MODERATOR_LEVEL};
use crate::domain::room_roles::{GivenRole, PowerLevel, RoomRoles};
use crate::domain::user_info::UserId;

fn in_fixture(room_id: &str) -> Option<&'static HashMap<String, RoleDto>> {
    let data = data();
    let room = data
        .rooms
        .iter()
        .find(|room| room.id == room_id)
        .map(|room| &room.roles);
    room.or_else(|| {
        data.spaces
            .iter()
            .find(|space| space.id() == room_id)
            .map(SpaceDto::roles)
    })
}

fn raise_to_admin(roles: &mut RoomRoles) {
    let own = roles.own.clone();
    if roles.level_of(&own) < PowerLevel::from(GivenRole::Admin) {
        roles.levels.insert(own, ADMIN_LEVEL);
    }
}

pub fn roles_at_first(room_id: &str) -> RoomRoles {
    let mut roles = RoomRoles {
        own: UserId::new(own_user()),
        owners: HashSet::new(),
        levels: HashMap::new(),
        everyone_else: GivenRole::Member.level(),
        change_roles: room_edit::level_to_change_roles(),
        kick: MODERATOR_LEVEL,
        ban: MODERATOR_LEVEL,
    };
    for (user_id, role) in in_fixture(room_id).into_iter().flatten() {
        let user_id = UserId::new(user_id);
        match role.to_level() {
            PowerLevel::Unlimited => drop(roles.owners.insert(user_id)),
            PowerLevel::Number(level) => drop(roles.levels.insert(user_id, level)),
        }
    }
    if user_info::scenario().admin {
        raise_to_admin(&mut roles);
    }
    roles
}

pub fn roles_in(room_id: &str, overrides: &RoomOverrides) -> RoomRoles {
    let mut roles = roles_at_first(room_id);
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
    roles
}
