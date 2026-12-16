use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::RoomDto;

const ISOLATES: [char; 2] = ['\u{2068}', '\u{2069}'];

pub fn room<'a>(view: &'a ViewDto, room_id: &str) -> Option<&'a RoomDto> {
    view.directory.rooms.iter().find(|room| room.id == room_id)
}

pub fn listed(view: &ViewDto, room_id: &str) -> bool {
    room(view, room_id).is_some()
}

pub fn plain(name: &str) -> String {
    name.chars().filter(|c| !ISOLATES.contains(c)).collect()
}
