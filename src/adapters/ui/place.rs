use super::props::{BoolProp, IntProp, StringProp, UiProps};
use super::reduce::{is_adopted, is_latest_adoption};
use super::session::{active_generation, with_session};
use crate::domain::room::RoomId;
use crate::domain::thread::Conversation;
use crate::domain::timeline::{RoomPlace, TimelinePatch};

pub struct KeptPlace {
    room_id: RoomId,
    place: RoomPlace,
    offset: i32,
}

#[derive(Default)]
pub struct RoomPlaces {
    last_left: Option<KeptPlace>,
    back: bool,
}

impl RoomPlaces {
    pub fn back_at(&self) -> Option<&str> {
        self.place_back_at()
            .map(|kept| kept.place.event_id.as_str())
    }

    fn place_back_at(&self) -> Option<&KeptPlace> {
        self.last_left.as_ref().filter(|_| self.back)
    }
}

pub fn leave_for(w: &impl UiProps, next: &Conversation, back_at: Option<&str>) {
    let leaves_a_room =
        is_adopted(active_generation()) && w.get_string(StringProp::ThreadRoot).is_empty();
    let left = leaves_a_room.then(|| place_on_screen(w, &next.room_id));
    with_session(|session| {
        let places = &mut session.places;
        if let Some(left) = left {
            places.last_left = left;
        }
        places.back = places
            .last_left
            .as_ref()
            .is_some_and(|kept| back_at == Some(kept.place.event_id.as_str()));
    });
}

pub fn left_in(room_id: &RoomId) -> Option<RoomPlace> {
    with_session(|session| {
        session
            .places
            .last_left
            .as_ref()
            .filter(|kept| kept.room_id == *room_id)
            .map(|kept| kept.place.clone())
    })
}

pub fn row_back_at(patch: &TimelinePatch) -> Option<(usize, i32)> {
    with_session(|session| {
        let kept = session.places.place_back_at()?;
        let row = patch.row_of(&kept.place.event_id)?;
        Some((row, kept.offset))
    })
}

fn place_on_screen(w: &impl UiProps, room_id: &RoomId) -> Option<KeptPlace> {
    let live = !w.get_bool(BoolProp::TimelineDetached);
    let follows_the_end = live && w.get_bool(BoolProp::PlaceAtEnd);
    let seen_token = w.get_int(IntProp::PlaceTimelineToken);
    let event_id = w.get_string(StringProp::PlaceEventId).to_string();
    let holds = w.get_string(StringProp::SelectedRoomId).as_str() == room_id.as_ref()
        && is_latest_adoption(active_generation(), seen_token)
        && !event_id.is_empty();
    (holds && !follows_the_end).then(|| KeptPlace {
        room_id: room_id.clone(),
        place: RoomPlace { event_id, live },
        offset: w.get_int(IntProp::PlaceOffset),
    })
}
