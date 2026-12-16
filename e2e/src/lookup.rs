use u2dm_probe::journal::Record;
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::timeline::row::TimelineRowDump;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::RoomDto;

const ISOLATES: [char; 2] = ['\u{2068}', '\u{2069}'];
const TIMELINE_EFFECT: &str = "timeline";

pub fn room<'a>(view: &'a ViewDto, room_id: &str) -> Option<&'a RoomDto> {
    view.directory.rooms.iter().find(|room| room.id == room_id)
}

pub fn listed(view: &ViewDto, room_id: &str) -> bool {
    room(view, room_id).is_some()
}

pub fn row<'a>(timeline: &'a TimelineDump, event_id: &str) -> Option<&'a TimelineRowDump> {
    timeline.rows.iter().find(|row| row.event_id == event_id)
}

pub fn first_unread(timeline: &TimelineDump) -> Vec<usize> {
    timeline
        .rows
        .iter()
        .filter(|row| row.first_unread)
        .map(|row| row.row)
        .collect()
}

pub fn anchor_row(timeline: &TimelineDump) -> Option<usize> {
    usize::try_from(timeline.anchor_index).ok()
}

pub fn timeline_effects(records: &[Record], diff: &str) -> usize {
    records
        .iter()
        .filter(|record| record.kind == TIMELINE_EFFECT && record.detail.as_deref() == Some(diff))
        .count()
}

pub fn recorded(records: &[Record], kind: &str, detail: &str) -> bool {
    records
        .iter()
        .any(|record| record.kind == kind && record.detail.as_deref() == Some(detail))
}

pub fn since<'a>(records: &'a [Record], kind: &str, detail: &str) -> &'a [Record] {
    records
        .iter()
        .rposition(|record| record.kind == kind && record.detail.as_deref() == Some(detail))
        .and_then(|found| records.get(found..))
        .unwrap_or_default()
}

pub fn plain(name: &str) -> String {
    name.chars().filter(|c| !ISOLATES.contains(c)).collect()
}
