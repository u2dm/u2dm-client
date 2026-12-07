use tokio::sync::mpsc;

use super::sends::send_update;
use crate::adapters::demo::matrix::DemoAuthed;
use crate::adapters::demo::shields;
use crate::domain::timeline::{TimelinePatch, TimelineUpdate};

impl DemoAuthed {
    pub(super) async fn show_refused(
        &self,
        event_id: &str,
        timeline_tx: &mpsc::Sender<TimelineUpdate>,
    ) {
        let Some(update) = self.reveal(event_id) else {
            tracing::debug!(event_id, "demo: no refused message to show in that row");
            return;
        };
        send_update(timeline_tx, update).await;
    }

    fn reveal(&self, event_id: &str) -> Option<TimelineUpdate> {
        let mut guard = self.active.lock().ok()?;
        let active = guard.as_mut()?;
        let offset = active.messages.iter().position(|message| {
            message.event_id.as_deref() == Some(event_id) && message.body.is_refused()
        })?;
        let Some(message) = shields::revealed(active.messages.get(offset)?, &active.messages)
        else {
            return Some(TimelineUpdate::ShowRefusedFailed);
        };
        active.messages.get_mut(offset)?.clone_from(&message);
        Some(TimelineUpdate::patch(TimelinePatch::Set {
            index: active.prepended.saturating_add(offset),
            message,
        }))
    }
}
