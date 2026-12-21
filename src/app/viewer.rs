use std::path::PathBuf;
use std::sync::Arc;

use super::active_timeline::ActiveTimeline;
use super::event::AppEvent;
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{ViewerFile, ViewerView};
use crate::domain::media::MediaResult;
use crate::domain::room::RoomId;
use crate::domain::timeline::{MediaLookup, ViewedMedia};
use crate::ports::matrix::MediaPort;
use crate::ports::output::AppOutputPort;

struct Locating {
    request: u64,
    room_id: RoomId,
}

struct Shown {
    request: u64,
    room_id: RoomId,
    media: ViewedMedia,
    file: ViewerFile,
}

pub(super) struct ViewedTarget {
    pub(super) room_id: RoomId,
    pub(super) event_id: String,
    pub(super) filename: String,
    pub(super) mimetype: Option<String>,
    pub(super) path: Option<PathBuf>,
}

pub(super) struct ViewerController {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    tasks: TaskGroup,
    issued: u64,
    locating: Option<Locating>,
    shown: Option<Shown>,
}

impl ViewerController {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            tasks: TaskGroup::new("viewer"),
            issued: 0,
            locating: None,
            shown: None,
        }
    }

    pub(super) fn open(&mut self, timeline: &ActiveTimeline, event_id: String) {
        self.close();
        self.issued = self.issued.saturating_add(1);
        let request = self.issued;
        let lookup = MediaLookup::Event(event_id.clone());
        let Some(room_id) = timeline.locate_media(request, lookup) else {
            tracing::debug!("no open timeline to find the viewed message in");
            return;
        };
        self.locating = Some(Locating { request, room_id });
        self.output.publish(Box::new(|state| {
            state.viewer = ViewerView {
                visible: true,
                event_id,
                ..ViewerView::default()
            };
        }));
    }

    pub(super) fn located(
        &mut self,
        media_port: Arc<dyn MediaPort>,
        request: u64,
        media: Option<ViewedMedia>,
    ) {
        let Some(Locating { room_id, .. }) = self
            .locating
            .take_if(|locating| locating.request == request)
        else {
            tracing::debug!(request, "dropping a superseded media lookup");
            return;
        };
        let Some(media) = media else {
            tracing::debug!(request, "the viewed message is no photo in the timeline");
            self.tasks.cancel_and_detach();
            self.hide();
            return;
        };
        let event_id = media.event_id.clone();
        let fetched_from = room_id.clone();
        self.shown = Some(Shown {
            request,
            room_id,
            media,
            file: ViewerFile::Fetching,
        });
        self.publish();
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = media_port
                .materialize_picture(&fetched_from, &event_id)
                .await;
            if let Err(reason) = &outcome {
                tracing::warn!(?reason, "failed to fetch the viewed picture");
            }
            AppEvent::ViewerFetched { request, outcome }
        });
    }

    pub(super) fn fetched(&mut self, request: u64, outcome: MediaResult<PathBuf>) {
        let Some(shown) = self
            .shown
            .as_mut()
            .filter(|shown| shown.request == request && shown.file == ViewerFile::Fetching)
        else {
            tracing::debug!(request, "dropping a superseded picture download");
            return;
        };
        shown.file = match outcome {
            Ok(path) => ViewerFile::Ready(path),
            Err(reason) => ViewerFile::Failed(reason),
        };
        self.publish();
    }

    pub(super) fn viewed_file(&self) -> Option<PathBuf> {
        match &self.shown.as_ref()?.file {
            ViewerFile::Ready(path) => Some(path.clone()),
            ViewerFile::Fetching | ViewerFile::Failed(_) => None,
        }
    }

    pub(super) fn target(&self) -> Option<ViewedTarget> {
        let shown = self.shown.as_ref()?;
        Some(ViewedTarget {
            room_id: shown.room_id.clone(),
            event_id: shown.media.event_id.clone(),
            filename: shown.media.filename.clone().unwrap_or_default(),
            mimetype: shown.media.mimetype.clone(),
            path: self.viewed_file(),
        })
    }

    pub(super) fn close(&mut self) {
        self.tasks.cancel_and_detach();
        let was_open = self.locating.take().is_some() | self.shown.take().is_some();
        if was_open {
            self.hide();
        }
    }

    fn hide(&self) {
        self.output
            .publish(Box::new(|state| state.viewer = ViewerView::default()));
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.locating = None;
        self.shown = None;
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }

    fn publish(&self) {
        let Some(shown) = &self.shown else {
            return;
        };
        let view = ViewerView {
            visible: true,
            event_id: shown.media.event_id.clone(),
            media: Some(shown.media.clone()),
            file: shown.file.clone(),
        };
        self.output
            .publish(Box::new(move |state| state.viewer = view));
    }
}
