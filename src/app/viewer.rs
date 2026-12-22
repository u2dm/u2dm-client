use std::path::PathBuf;
use std::sync::Arc;

use super::active_timeline::ActiveTimeline;
use super::event::AppEvent;
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{ViewerFile, ViewerView};
use crate::domain::media::MediaResult;
use crate::domain::room::RoomId;
use crate::domain::timeline::{MediaLookup, MediaPlace, ViewedKind};
use crate::ports::matrix::MediaPort;
use crate::ports::output::AppOutputPort;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Earlier,
    Later,
}

impl Step {
    fn lookup(self, from: String) -> MediaLookup {
        match self {
            Self::Earlier => MediaLookup::Before(from),
            Self::Later => MediaLookup::After(from),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Open,
    Step(Step),
    Follow,
}

struct Locating {
    request: u64,
    room_id: RoomId,
    purpose: Purpose,
}

struct Shown {
    request: u64,
    room_id: RoomId,
    place: MediaPlace,
    file: ViewerFile,
}

pub(super) struct ViewedTarget {
    pub(super) kind: ViewedKind,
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
        self.locate(
            timeline,
            MediaLookup::Event(event_id.clone()),
            Purpose::Open,
        );
        if self.locating.is_some() {
            self.output.publish(Box::new(|state| {
                state.viewer = ViewerView {
                    visible: true,
                    event_id,
                    ..ViewerView::default()
                };
            }));
        }
    }

    pub(super) fn step(&mut self, timeline: &ActiveTimeline, step: Step) {
        let Some(shown) = &self.shown else {
            tracing::debug!(?step, "nothing is viewed yet to step from");
            return;
        };
        let lookup = step.lookup(shown.place.media.event_id.clone());
        self.locate(timeline, lookup, Purpose::Step(step));
    }

    pub(super) fn timeline_changed(&mut self, timeline: &ActiveTimeline) {
        let answer_will_be_current = self
            .locating
            .as_ref()
            .is_some_and(|locating| locating.purpose != Purpose::Follow);
        if answer_will_be_current {
            return;
        }
        if let Some(shown) = &self.shown {
            let lookup = MediaLookup::Event(shown.place.media.event_id.clone());
            self.locate(timeline, lookup, Purpose::Follow);
        }
    }

    fn locate(&mut self, timeline: &ActiveTimeline, lookup: MediaLookup, purpose: Purpose) {
        self.issued = self.issued.saturating_add(1);
        let request = self.issued;
        self.locating = timeline
            .locate_media(request, lookup)
            .map(|room_id| Locating {
                request,
                room_id,
                purpose,
            });
        if self.locating.is_none() {
            tracing::debug!(request, "no open timeline to find the viewed message in");
        }
    }

    pub(super) fn located(
        &mut self,
        media_port: Arc<dyn MediaPort>,
        request: u64,
        place: Option<MediaPlace>,
    ) {
        let Some(Locating {
            room_id, purpose, ..
        }) = self
            .locating
            .take_if(|locating| locating.request == request)
        else {
            tracing::debug!(request, "dropping a superseded media lookup");
            return;
        };
        match (purpose, place) {
            (Purpose::Open | Purpose::Step(_), Some(place)) => {
                self.show(media_port, request, room_id, place);
            }
            (Purpose::Open, None) => {
                tracing::debug!(
                    request,
                    "the viewed message is no photo or video in the timeline"
                );
                self.hide();
            }
            (Purpose::Step(step), None) => self.end_at(step),
            (Purpose::Follow, Some(place)) => self.follow(place),
            (Purpose::Follow, None) => {}
        }
    }

    fn show(
        &mut self,
        media_port: Arc<dyn MediaPort>,
        request: u64,
        room_id: RoomId,
        place: MediaPlace,
    ) {
        self.tasks.cancel_and_detach();
        let kind = place.media.kind;
        let event_id = place.media.event_id.clone();
        let plays_here = kind == ViewedKind::Photo || cfg!(feature = "video");
        self.shown = Some(Shown {
            request,
            room_id: room_id.clone(),
            place,
            file: if plays_here {
                ViewerFile::Fetching
            } else {
                ViewerFile::PlaysElsewhere
            },
        });
        self.publish();
        if !plays_here {
            return;
        }
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = match kind {
                ViewedKind::Photo => media_port.materialize_picture(&room_id, &event_id).await,
                ViewedKind::Video => media_port.materialize_video(&room_id, &event_id).await,
            };
            if let Err(reason) = &outcome {
                tracing::warn!(?kind, ?reason, "failed to fetch the viewed file");
            }
            AppEvent::ViewerFetched { request, outcome }
        });
    }

    fn end_at(&mut self, step: Step) {
        tracing::debug!(?step, "nothing further to step to");
        let Some(shown) = &mut self.shown else {
            return;
        };
        match step {
            Step::Earlier => shown.place.earlier = false,
            Step::Later => shown.place.later = false,
        }
        self.publish();
    }

    fn follow(&mut self, place: MediaPlace) {
        let Some(shown) = self.shown.as_mut().filter(|shown| shown.place != place) else {
            return;
        };
        shown.place = place;
        self.publish();
    }

    pub(super) fn fetched(&mut self, request: u64, outcome: MediaResult<PathBuf>) {
        let Some(shown) = self
            .shown
            .as_mut()
            .filter(|shown| shown.request == request && shown.file == ViewerFile::Fetching)
        else {
            tracing::debug!(request, "dropping a superseded download of a viewed file");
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
            ViewerFile::Fetching | ViewerFile::PlaysElsewhere | ViewerFile::Failed(_) => None,
        }
    }

    pub(super) fn target(&self) -> Option<ViewedTarget> {
        let shown = self.shown.as_ref()?;
        let media = &shown.place.media;
        Some(ViewedTarget {
            kind: media.kind,
            room_id: shown.room_id.clone(),
            event_id: media.event_id.clone(),
            filename: media.filename.clone().unwrap_or_default(),
            mimetype: media.mimetype.clone(),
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
            event_id: shown.place.media.event_id.clone(),
            place: Some(shown.place.clone()),
            file: shown.file.clone(),
        };
        self.output
            .publish(Box::new(move |state| state.viewer = view));
    }
}
