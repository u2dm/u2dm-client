use std::collections::HashSet;
use std::sync::Arc;

use matrix_sdk_ui::eyeball_im::{Vector, VectorDiff};
use matrix_sdk_ui::timeline::{EventTimelineItem, Timeline, TimelineItem, TimelineUniqueId};

use super::opening::{OpenedTimeline, open_again_with};
use crate::adapters::matrix::timeline::filter::TimelineItems;
use crate::domain::timeline::TimelineFocus;
use crate::error::{AppError, Result};

pub(super) fn drops_every_row(
    shown: &[Arc<TimelineItem>],
    diffs: &[VectorDiff<Arc<TimelineItem>>],
) -> bool {
    if !diffs.iter().any(takes_rows_away) {
        return false;
    }
    let received: HashSet<&TimelineUniqueId> = shown
        .iter()
        .filter(|item| {
            item.as_event()
                .is_some_and(EventTimelineItem::is_remote_event)
        })
        .map(|item| item.unique_id())
        .collect();
    let mut left: Vector<Arc<TimelineItem>> = shown.iter().cloned().collect();
    for diff in diffs.iter().cloned() {
        diff.apply(&mut left);
    }
    !received.is_empty() && !left.iter().any(|item| received.contains(item.unique_id()))
}

fn takes_rows_away(diff: &VectorDiff<Arc<TimelineItem>>) -> bool {
    matches!(
        diff,
        VectorDiff::Clear
            | VectorDiff::Reset { .. }
            | VectorDiff::Remove { .. }
            | VectorDiff::Truncate { .. }
            | VectorDiff::PopFront
            | VectorDiff::PopBack
    )
}

pub(super) struct Rejoins {
    focus: TimelineFocus,
    made: usize,
}

impl Rejoins {
    pub(super) fn of(focus: &TimelineFocus) -> Self {
        Self {
            focus: focus.clone(),
            made: 0,
        }
    }

    pub(super) fn next_prefix(&mut self) -> String {
        self.made += 1;
        format!("{}-", self.made)
    }

    pub(super) async fn load_rows_again(
        &mut self,
        timeline: &Timeline,
        items: &TimelineItems,
    ) -> Result<OpenedTimeline> {
        let rows = items.remote_events();
        tracing::info!(
            rows = rows.len(),
            "the open room's rows were dropped, loading them again"
        );
        let row_id_prefix = self.next_prefix();
        open_again_with(rows, timeline.room(), &self.focus, &row_id_prefix)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("the open room's rows could not be loaded again: {e}");
                None
            })
            .ok_or_else(|| AppError::ReopenTimeline(self.focus.to_open_anew()))
    }
}
