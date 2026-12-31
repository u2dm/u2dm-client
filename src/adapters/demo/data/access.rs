use super::{data, own_user};
use crate::adapters::demo::dto::AccessDto;
use crate::domain::room::RoomId;
use crate::domain::room_access::{JoinRule, RoomVersion};
use crate::domain::room_addresses::{RoomAddresses, ServerAddresses};
use crate::domain::user_info::server_part;

pub struct AccessAtFirst {
    pub join_rule: JoinRule,
    pub version: RoomVersion,
    pub addresses: RoomAddresses,
    pub on_server: ServerAddresses,
}

impl AccessAtFirst {
    fn of(access: &AccessDto, alias: Option<&str>) -> Self {
        let addresses = access.addresses(alias);
        let own_server = server_part(own_user());
        let local = addresses
            .all()
            .filter(|alias| server_part(alias) == own_server)
            .map(str::to_owned)
            .chain(access.unpublished_aliases.iter().cloned())
            .collect();
        Self {
            join_rule: access.rule(),
            version: access.version(),
            on_server: ServerAddresses {
                local,
                listed: access.listed,
            },
            addresses,
        }
    }
}

pub fn access_at_first(room_id: &RoomId) -> AccessAtFirst {
    let data = data();
    let room = data
        .rooms
        .iter()
        .find(|room| room.id == room_id.as_ref())
        .map(|room| AccessAtFirst::of(&room.access, room.alias.as_deref()));
    let space = || {
        data.spaces
            .iter()
            .find(|space| space.id() == room_id.as_ref())
            .map(|space| AccessAtFirst::of(&space.access, None))
    };
    room.or_else(space)
        .unwrap_or_else(|| AccessAtFirst::of(&AccessDto::default(), None))
}
