use std::collections::HashMap;
use std::sync::Mutex as StdMutex;

use matrix_sdk_ui::timeline::{EventTimelineItem, TimelineItem};

#[derive(Default)]
pub(in crate::adapters::matrix) struct RowIds {
    by_any_name: StdMutex<HashMap<String, String>>,
}

impl RowIds {
    pub(super) fn first_given_to(&self, item: &TimelineItem, event: &EventTimelineItem) -> String {
        let offered = &item.unique_id().0;
        let names = [
            event.event_id().map(ToString::to_string),
            event.transaction_id().map(ToString::to_string),
            Some(offered.clone()),
        ];
        let Ok(mut by_any_name) = self.by_any_name.lock() else {
            return offered.clone();
        };
        let id = names
            .iter()
            .flatten()
            .find_map(|name| by_any_name.get(name))
            .unwrap_or(offered)
            .clone();
        for name in names.into_iter().flatten() {
            by_any_name.entry(name).or_insert_with(|| id.clone());
        }
        id
    }
}
