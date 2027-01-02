use super::{data, minutes_before, own_user};
use crate::adapters::demo::dto::OutsidersDto;
use crate::adapters::demo::outsiders;
use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::outsiders::{Outsider, OutsiderKind};
use crate::domain::room::RoomId;
use crate::util::unix_now_ms;

fn outsiders_of(room_id: &str) -> Option<&'static OutsidersDto> {
    let data = data();
    data.rooms
        .iter()
        .find(|room| room.id == room_id)
        .map(|room| &room.outsiders)
        .or_else(|| {
            data.spaces
                .iter()
                .find(|space| space.id() == room_id)
                .map(|space| &space.outsiders)
        })
}

pub(super) fn is_outside(room_id: &str, user_id: &str) -> bool {
    outsiders_of(room_id).is_some_and(|outsiders| {
        outsiders
            .asking
            .iter()
            .chain(&outsiders.banned)
            .any(|person| person.user_id == user_id)
    })
}

pub(super) fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    let data = data();
    let rooms = data.rooms.iter().map(|room| &room.outsiders);
    let spaces = data.spaces.iter().map(|space| &space.outsiders);
    rooms
        .chain(spaces)
        .flat_map(|outsiders| outsiders.asking.iter().chain(&outsiders.banned))
        .filter_map(|person| Some((person.user_id.as_str(), person.name.as_deref()?)))
}

pub fn outsiders_at_first(room_id: &RoomId, kind: OutsiderKind) -> Vec<Outsider> {
    let Some(fixture) = outsiders_of(room_id) else {
        return Vec::new();
    };
    let people = match kind {
        OutsiderKind::Asking => &fixture.asking,
        OutsiderKind::Banned => &fixture.banned,
    };
    let now = unix_now_ms();
    people
        .iter()
        .map(|person| {
            let by = person.by.as_deref().unwrap_or_else(|| match kind {
                OutsiderKind::Asking => &person.user_id,
                OutsiderKind::Banned => own_user(),
            });
            let by_name = super::person_name(by);
            outsiders::outsider(
                &person.user_id,
                person.event.clone(),
                minutes_before(now, person.minutes()),
                NamedUser::new(by, MemberName::new(by_name.as_deref(), false)),
                person.reason.clone(),
            )
        })
        .collect()
}
