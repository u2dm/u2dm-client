use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use crate::commands::view::UnseenMentionsView;
use crate::domain::message::Highlight;
use crate::domain::room::RoomId;
use crate::ports::output::AppOutputPort;

#[derive(Default)]
struct RoomMentions {
    unseen_in_timeline_order: Vec<String>,
    seen: HashSet<String>,
}

impl RoomMentions {
    fn learn(&mut self, highlights_in_timeline_order: Vec<Highlight>) -> usize {
        let mut place = self.unseen_in_timeline_order.len();
        let mut learnt = 0_usize;
        for highlight in highlights_in_timeline_order.into_iter().rev() {
            if self.seen.contains(&highlight.event_id) {
                continue;
            }
            if let Some(held) = self.position_of(&highlight.event_id) {
                place = held;
                continue;
            }
            self.unseen_in_timeline_order
                .insert(place, highlight.event_id);
            learnt += 1;
        }
        learnt
    }

    fn position_of(&self, event_id: &str) -> Option<usize> {
        self.unseen_in_timeline_order
            .iter()
            .position(|unseen| unseen == event_id)
    }

    fn holds(&self, event_id: &str) -> bool {
        self.position_of(event_id).is_some()
    }

    fn let_go(&mut self, event_id: &str) -> bool {
        let Some(at) = self.position_of(event_id) else {
            return false;
        };
        let seen = self.unseen_in_timeline_order.remove(at);
        self.seen.insert(seen);
        true
    }

    fn let_go_of_all(&mut self) -> bool {
        if self.unseen_in_timeline_order.is_empty() {
            return false;
        }
        self.seen
            .extend(mem::take(&mut self.unseen_in_timeline_order));
        true
    }

    fn unseen(&self) -> usize {
        self.unseen_in_timeline_order.len()
    }

    fn event_ids(&self) -> BTreeSet<String> {
        self.unseen_in_timeline_order.iter().cloned().collect()
    }
}

pub(super) struct UnseenMentions {
    output: Arc<dyn AppOutputPort>,
    rooms: HashMap<RoomId, RoomMentions>,
    shown: Option<RoomId>,
}

impl UnseenMentions {
    pub(super) fn new(output: Arc<dyn AppOutputPort>) -> Self {
        Self {
            output,
            rooms: HashMap::new(),
            shown: None,
        }
    }

    pub(super) fn show(&mut self, room_id: Option<&RoomId>) {
        if self.shown.as_ref() == room_id {
            return;
        }
        self.shown = room_id.cloned();
        self.publish();
    }

    pub(super) fn learn(&mut self, room_id: &RoomId, highlights: Vec<Highlight>) {
        if highlights.is_empty() {
            return;
        }
        let room = self.rooms.entry(room_id.clone()).or_default();
        let learnt = room.learn(highlights);
        if learnt == 0 {
            return;
        }
        tracing::debug!(
            %room_id,
            learnt,
            unseen = room.unseen(),
            "learnt mentions of you not seen yet"
        );
        self.publish_if_shown(room_id);
    }

    pub(super) fn saw(&mut self, event_id: &str) {
        let Some((room_id, room)) = self.rooms.iter_mut().find(|(_, room)| room.holds(event_id))
        else {
            return;
        };
        room.let_go(event_id);
        tracing::debug!(%room_id, event_id, unseen = room.unseen(), "a mention of you was seen");
        let room_id = room_id.clone();
        self.publish_if_shown(&room_id);
    }

    pub(super) fn forget(&mut self, room_id: &RoomId, event_id: &str) {
        let Some(room) = self.rooms.get_mut(room_id) else {
            return;
        };
        if room.let_go(event_id) {
            tracing::info!(%room_id, event_id, "a mention of you cannot be shown; no longer offering it");
            self.publish_if_shown(room_id);
        }
    }

    pub(super) fn dismiss(&mut self, room_id: &RoomId) {
        let Some(room) = self.rooms.get_mut(room_id) else {
            return;
        };
        if room.let_go_of_all() {
            tracing::debug!(%room_id, "the room was marked read; its mentions count as seen");
            self.publish_if_shown(room_id);
        }
    }

    pub(super) fn oldest(&self, room_id: &RoomId) -> Option<String> {
        let room = self.rooms.get(room_id)?;
        room.unseen_in_timeline_order.first().cloned()
    }

    pub(super) fn unseen_in(&self, room_id: &RoomId) -> u64 {
        self.rooms
            .get(room_id)
            .map_or(0, |room| u64::try_from(room.unseen()).unwrap_or(u64::MAX))
    }

    pub(super) fn reset(&mut self) {
        self.rooms.clear();
        self.shown = None;
        self.publish();
    }

    fn publish_if_shown(&self, room_id: &RoomId) {
        if self.shown.as_ref() == Some(room_id) {
            self.publish();
        }
    }

    fn publish(&self) {
        let view = UnseenMentionsView {
            room_id: self.shown.clone(),
            event_ids: Arc::new(
                self.shown
                    .as_ref()
                    .and_then(|room_id| self.rooms.get(room_id))
                    .map(RoomMentions::event_ids)
                    .unwrap_or_default(),
            ),
        };
        self.output
            .publish(Box::new(move |state| state.unseen_mentions = view));
    }
}
