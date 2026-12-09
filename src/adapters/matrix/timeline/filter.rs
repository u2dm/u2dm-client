use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::timeline::{EventItemOrigin, EventTimelineItem, TimelineItem};

use super::TimelineContext;
use super::convert::{convert_timeline_item, renders};
use super::diff::with_current_pronouns;
use super::merge::changes_between;
use super::subscribe::{enrich_message, enrich_messages};
use crate::domain::message::{ReadScan, TimelineMessage};
use crate::domain::settings::RowFilter;
use crate::domain::timeline::{Arrivals, JumpTarget, MessageReaders, TimelinePatch};

pub(super) struct TimelineItems {
    items: Vec<Arc<TimelineItem>>,
    messages: Vec<Option<TimelineMessage>>,
    rows: RowFilter,
}

impl TimelineItems {
    pub(super) fn load(
        values: Vec<Arc<TimelineItem>>,
        rows: RowFilter,
        ctx: &TimelineContext<'_>,
    ) -> (Self, Vec<TimelineMessage>) {
        let mut items = Self {
            items: Vec::new(),
            messages: Vec::new(),
            rows,
        };
        let messages = items.reset(values, ctx);
        (items, messages)
    }

    pub(super) fn convert(
        &self,
        item: &TimelineItem,
        ctx: &TimelineContext<'_>,
    ) -> Option<TimelineMessage> {
        convert_timeline_item(item, self.rows, ctx)
    }

    pub(super) fn reclassify(
        &mut self,
        rows: RowFilter,
        ctx: &TimelineContext<'_>,
    ) -> Vec<TimelinePatch> {
        self.rows = rows;
        let mut patches = Vec::new();
        let mut row = 0_usize;
        for (item, slot) in self.items.iter().zip(self.messages.iter_mut()) {
            match (slot.is_some(), renders(item, rows)) {
                (true, true) => row = row.saturating_add(1),
                (true, false) => {
                    if let Some(hidden) = slot.take() {
                        ctx.enrich.invalidate(&hidden.unique_id);
                    }
                    patches.push(TimelinePatch::Remove { index: row });
                }
                (false, true) => {
                    *slot = convert_timeline_item(item, rows, ctx);
                    if let Some(shown) = slot {
                        enrich_message(item, shown, ctx);
                        patches.push(TimelinePatch::Insert {
                            index: row,
                            message: shown.clone(),
                        });
                        row = row.saturating_add(1);
                    }
                }
                (false, false) => {}
            }
        }
        patches
    }

    pub(super) fn items(&self) -> &[Arc<TimelineItem>] {
        &self.items
    }

    pub(super) fn message_at(&self, raw_index: usize) -> Option<&TimelineMessage> {
        self.messages.get(raw_index)?.as_ref()
    }

    pub(super) fn messages_from(&self, raw_index: usize) -> impl Iterator<Item = &TimelineMessage> {
        self.messages
            .get(raw_index..)
            .into_iter()
            .flatten()
            .flatten()
    }

    pub(super) fn rendered_from(
        &self,
        raw_index: usize,
    ) -> impl Iterator<Item = (&TimelineItem, &TimelineMessage)> {
        let items = self.items.get(raw_index..).unwrap_or_default();
        let messages = self.messages.get(raw_index..).unwrap_or_default();
        items
            .iter()
            .zip(messages)
            .filter_map(|(item, message)| Some((item.as_ref(), message.as_ref()?)))
    }

    pub(super) fn msg_index_at(&self, raw_index: usize) -> usize {
        self.messages
            .get(..raw_index)
            .unwrap_or(&self.messages)
            .iter()
            .filter(|message| message.is_some())
            .count()
    }

    pub(super) fn arrivals_since(&self, earlier: &[Arc<TimelineItem>]) -> Arrivals {
        let held: HashSet<&EventId> = earlier
            .iter()
            .filter_map(|item| remote_event_id(item))
            .collect();
        let after_newest_held = earlier
            .iter()
            .rev()
            .find_map(|item| remote_event_id(item))
            .and_then(|newest| {
                self.items
                    .iter()
                    .rposition(|item| remote_event_id(item) == Some(newest))
            })
            .map_or(0, |raw_index| raw_index.saturating_add(1));
        Arrivals::of(
            self.rendered_from(after_newest_held)
                .filter(|(item, _)| arrived(item, &held))
                .map(|(_, message)| message),
        )
    }

    pub(super) fn position_of_event(&self, event_id: &EventId) -> Option<usize> {
        self.items.iter().position(|item| {
            item.as_event().and_then(EventTimelineItem::event_id) == Some(event_id)
        })
    }

    pub(super) fn message_of_event(&self, event_id: &EventId) -> Option<&TimelineMessage> {
        self.message_at(self.position_of_event(event_id)?)
    }

    pub(super) fn readers_of(
        &self,
        event_id: &EventId,
        own_user_id: Option<&str>,
    ) -> Option<MessageReaders> {
        let raw_index = self.position_of_event(event_id)?;
        let message = self.message_at(raw_index)?.clone();
        let mut scan = ReadScan::excluding(own_user_id);
        let at_or_after = self.items.get(raw_index..).unwrap_or_default();
        for event in at_or_after.iter().filter_map(|item| item.as_event()) {
            scan.observe(event.read_receipts().keys().map(|user_id| user_id.as_str()));
        }
        Some(MessageReaders {
            readers: scan.readers(&message.sender),
            message,
        })
    }

    pub(super) fn row_of_event(&self, event_id: &EventId) -> JumpTarget {
        let Some(raw) = self.position_of_event(event_id) else {
            return JumpTarget::NotLoaded;
        };
        if self.message_at(raw).is_some() {
            JumpTarget::Row(self.msg_index_at(raw))
        } else {
            JumpTarget::NotRenderable
        }
    }

    pub(super) fn append(
        &mut self,
        values: Vec<Arc<TimelineItem>>,
        ctx: &TimelineContext<'_>,
    ) -> Vec<TimelineMessage> {
        let first = self.messages.len();
        self.store(values, ctx);
        self.messages_from(first).cloned().collect()
    }

    pub(super) fn reset(
        &mut self,
        values: Vec<Arc<TimelineItem>>,
        ctx: &TimelineContext<'_>,
    ) -> Vec<TimelineMessage> {
        self.clear();
        self.store(values, ctx);
        self.check_editable_polls(ctx, |_, _| {});
        self.stamp_read_by(ctx, |_, _| {});
        self.messages_from(0).cloned().collect()
    }

    pub(super) fn remote_events(&self) -> HashSet<OwnedEventId> {
        self.items
            .iter()
            .filter_map(|item| remote_event_id(item))
            .map(ToOwned::to_owned)
            .collect()
    }

    pub(super) fn replace(
        &mut self,
        values: Vec<Arc<TimelineItem>>,
        ctx: &TimelineContext<'_>,
    ) -> Vec<TimelinePatch> {
        let shown: Vec<TimelineMessage> = mem::take(&mut self.messages)
            .into_iter()
            .flatten()
            .map(|message| with_current_pronouns(message, ctx))
            .collect();
        self.items.clear();
        self.store(values, ctx);
        let mut gone: HashMap<&str, &TimelineMessage> = shown
            .iter()
            .map(|message| (message.unique_id.as_str(), message))
            .collect();
        for message in self.messages.iter_mut().flatten() {
            if let Some(earlier) = gone.remove(message.unique_id.as_str()) {
                message.read_by.clone_from(&earlier.read_by);
            }
        }
        for unique_id in gone.into_keys() {
            ctx.enrich.invalidate(unique_id);
        }
        enrich_messages(self.rendered_from(0), ctx);
        let now: Vec<&TimelineMessage> = self.messages_from(0).collect();
        changes_between(shown, &now)
    }

    pub(super) fn check_editable_polls(
        &mut self,
        ctx: &TimelineContext<'_>,
        mut on_change: impl FnMut(usize, TimelineMessage),
    ) {
        for poll in ctx.undecrypted.refresh(&self.items) {
            let Some(raw_index) = self.position_of_event(&poll) else {
                continue;
            };
            let previous = self.message_at(raw_index).cloned();
            if let Some(message) = self.reconvert(raw_index, ctx)
                && previous.as_ref() != Some(&message)
            {
                on_change(self.msg_index_at(raw_index), message);
            }
        }
    }

    pub(super) fn restamp_read_by(
        &mut self,
        ctx: &TimelineContext<'_>,
    ) -> Vec<(usize, TimelineMessage)> {
        let mut changed = Vec::new();
        self.stamp_read_by(ctx, |row, message| {
            changed.push((row, message.clone()));
        });
        changed
    }

    fn stamp_read_by(
        &mut self,
        ctx: &TimelineContext<'_>,
        mut on_change: impl FnMut(usize, &TimelineMessage),
    ) {
        let Self {
            items, messages, ..
        } = self;
        let mut scan = ReadScan::excluding(ctx.own_user_id);
        let mut row = messages.iter().flatten().count();
        for (item, slot) in items.iter().zip(messages.iter_mut()).rev() {
            if let Some(event) = item.as_event() {
                scan.observe(event.read_receipts().keys().map(|user_id| user_id.as_str()));
            }
            let Some(message) = slot else {
                continue;
            };
            row = row.saturating_sub(1);
            if !message.tracks_readers() {
                continue;
            }
            let moved = !scan.describes(&message.read_by, &message.sender);
            if moved {
                message.read_by = scan.read_by(&message.sender);
            }
            let renamed = ctx.members.names.name_all(&mut message.read_by.named);
            if moved || renamed {
                on_change(row, message);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.items.clear();
        self.messages.clear();
    }

    pub(super) fn push_front(
        &mut self,
        value: Arc<TimelineItem>,
        message: Option<TimelineMessage>,
    ) {
        self.insert(0, value, message);
    }

    pub(super) fn push_back(&mut self, value: Arc<TimelineItem>, message: Option<TimelineMessage>) {
        self.items.push(value);
        self.messages.push(message);
    }

    pub(super) fn pop_front(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        self.items.remove(0);
        self.messages.remove(0).is_some()
    }

    pub(super) fn pop_back(&mut self) -> bool {
        self.items.pop();
        self.messages.pop().flatten().is_some()
    }

    pub(super) fn insert(
        &mut self,
        index: usize,
        value: Arc<TimelineItem>,
        message: Option<TimelineMessage>,
    ) {
        self.items.insert(index, value);
        self.messages.insert(index, message);
    }

    pub(super) fn set(
        &mut self,
        index: usize,
        value: &Arc<TimelineItem>,
        message: Option<TimelineMessage>,
    ) -> Option<TimelineMessage> {
        if let Some(slot) = self.items.get_mut(index) {
            *slot = Arc::clone(value);
        }
        self.messages.get_mut(index).and_then(|slot| {
            let message = message.map(|message| carrying_read_by(message, slot.as_ref()));
            mem::replace(slot, message)
        })
    }

    pub(super) fn reconvert(
        &mut self,
        raw_index: usize,
        ctx: &TimelineContext<'_>,
    ) -> Option<TimelineMessage> {
        let message = convert_timeline_item(self.items.get(raw_index)?, self.rows, ctx)?;
        let Some(slot) = self.messages.get_mut(raw_index) else {
            return Some(message);
        };
        let message = carrying_read_by(message, slot.as_ref());
        *slot = Some(message.clone());
        Some(message)
    }

    pub(super) fn remove(&mut self, index: usize) -> bool {
        self.items.remove(index);
        self.messages.remove(index).is_some()
    }

    pub(super) fn truncate(&mut self, length: usize) {
        self.items.truncate(length);
        self.messages.truncate(length);
    }

    fn store(&mut self, values: Vec<Arc<TimelineItem>>, ctx: &TimelineContext<'_>) {
        self.messages.extend(
            values
                .iter()
                .map(|item| convert_timeline_item(item, self.rows, ctx)),
        );
        self.items.extend(values);
    }
}

pub(super) fn remote_event_id(item: &TimelineItem) -> Option<&EventId> {
    item.as_event()
        .filter(|event| event.is_remote_event())
        .and_then(EventTimelineItem::event_id)
}

fn arrived(item: &TimelineItem, held: &HashSet<&EventId>) -> bool {
    let paginated = matches!(
        item.as_event().and_then(EventTimelineItem::origin),
        Some(EventItemOrigin::Pagination)
    );
    !paginated && remote_event_id(item).is_some_and(|event_id| !held.contains(event_id))
}

fn carrying_read_by(
    message: TimelineMessage,
    previous: Option<&TimelineMessage>,
) -> TimelineMessage {
    match previous {
        Some(previous) if previous.unique_id == message.unique_id => TimelineMessage {
            read_by: previous.read_by.clone(),
            ..message
        },
        _ => message,
    }
}
