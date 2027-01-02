use std::sync::Arc;

use tokio::sync::mpsc;

use super::event::AppEvent;
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::ThreadsView;
use crate::domain::room::RoomId;
use crate::domain::thread::ThreadSummaries;
use crate::ports::matrix::ThreadsPort;
use crate::ports::output::AppOutputPort;

const THREADS_CHANNEL_CAP: usize = 8;

pub(super) struct Threads {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    tasks: TaskGroup,
    watch: u64,
    room_id: Option<RoomId>,
    summaries: Arc<ThreadSummaries>,
}

impl Threads {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            tasks: TaskGroup::new("threads"),
            watch: 0,
            room_id: None,
            summaries: Arc::default(),
        }
    }

    pub(super) fn follow(&mut self, port: Arc<dyn ThreadsPort>, room_id: RoomId) {
        self.tasks.cancel_and_detach();
        self.watch = self.watch.wrapping_add(1);
        if self.room_id.as_ref() != Some(&room_id) {
            self.summaries = Arc::default();
            self.room_id = Some(room_id.clone());
            self.publish();
        }
        tracing::debug!(%room_id, watch = self.watch, "following the threads");

        let watch = self.watch;
        self.tasks.spawn_follow(
            &self.events,
            THREADS_CHANNEL_CAP,
            move |threads_tx| async move { follow(port.as_ref(), &room_id, threads_tx).await },
            move |summaries| AppEvent::ThreadsChanged { watch, summaries },
        );
    }

    pub(super) fn changed(&mut self, watch: u64, summaries: ThreadSummaries) {
        if watch != self.watch {
            tracing::debug!(watch, "dropping threads from a superseded follow");
            return;
        }
        tracing::debug!(threads = summaries.len(), "the threads changed");
        self.summaries = Arc::new(summaries);
        self.publish();
    }

    pub(super) fn clear(&mut self) {
        self.tasks.cancel_and_detach();
        self.forget();
        self.publish();
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.forget();
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }

    fn forget(&mut self) {
        self.watch = self.watch.wrapping_add(1);
        self.room_id = None;
        self.summaries = Arc::default();
    }

    fn publish(&self) {
        let view = ThreadsView {
            room_id: self.room_id.clone(),
            summaries: Arc::clone(&self.summaries),
        };
        self.output
            .publish(Box::new(move |state| state.threads = view));
    }
}

async fn follow(
    port: &dyn ThreadsPort,
    room_id: &RoomId,
    threads_tx: mpsc::Sender<ThreadSummaries>,
) {
    if let Err(e) = port.follow_threads(room_id, threads_tx).await {
        tracing::warn!(%room_id, "failed to follow the threads: {e}");
    }
}
