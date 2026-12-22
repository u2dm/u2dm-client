use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use super::active_timeline::ActiveTimeline;
use super::event::AppEvent;
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{ViewedItem, ViewedPicture, ViewerFile, ViewerView};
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

enum ShownItem {
    Message { room_id: RoomId, place: MediaPlace },
    Picture(ViewedPicture),
}

impl ShownItem {
    const fn place(&self) -> Option<&MediaPlace> {
        match self {
            Self::Message { place, .. } => Some(place),
            Self::Picture(_) => None,
        }
    }

    const fn place_mut(&mut self) -> Option<&mut MediaPlace> {
        match self {
            Self::Message { place, .. } => Some(place),
            Self::Picture(_) => None,
        }
    }

    fn view(&self) -> ViewedItem {
        match self {
            Self::Message { place, .. } => ViewedItem::Message(place.clone()),
            Self::Picture(picture) => ViewedItem::Picture(picture.clone()),
        }
    }
}

struct Shown {
    request: u64,
    item: ShownItem,
    file: ViewerFile,
}

pub(super) struct ViewedMessage {
    pub(super) kind: ViewedKind,
    pub(super) room_id: RoomId,
    pub(super) event_id: String,
    pub(super) filename: String,
    pub(super) mimetype: Option<String>,
    pub(super) path: Option<PathBuf>,
}

pub(super) enum ViewedTarget {
    Message(ViewedMessage),
    Picture(ViewedPicture),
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
            self.publish(ViewerView {
                item: ViewedItem::Locating { event_id },
                file: ViewerFile::Fetching,
            });
        }
    }

    pub(super) fn open_picture(&mut self, media_port: Arc<dyn MediaPort>, picture: ViewedPicture) {
        self.locating = None;
        let request = self.next_request();
        let mxc = picture.mxc.clone();
        self.show(request, ShownItem::Picture(picture), ViewerFile::Fetching);
        self.fetch(request, async move {
            media_port.materialize_mxc_picture(&mxc).await
        });
    }

    pub(super) fn step(&mut self, timeline: &ActiveTimeline, step: Step) {
        let Some(from) = self.shown_event() else {
            tracing::debug!(?step, "no message is viewed to step from");
            return;
        };
        self.locate(timeline, step.lookup(from), Purpose::Step(step));
    }

    pub(super) fn timeline_changed(&mut self, timeline: &ActiveTimeline) {
        let answer_will_be_current = self
            .locating
            .as_ref()
            .is_some_and(|locating| locating.purpose != Purpose::Follow);
        if answer_will_be_current {
            return;
        }
        if let Some(event_id) = self.shown_event() {
            self.locate(timeline, MediaLookup::Event(event_id), Purpose::Follow);
        }
    }

    fn shown_event(&self) -> Option<String> {
        let place = self.shown.as_ref()?.item.place()?;
        Some(place.media.event_id.clone())
    }

    const fn next_request(&mut self) -> u64 {
        self.issued = self.issued.saturating_add(1);
        self.issued
    }

    fn locate(&mut self, timeline: &ActiveTimeline, lookup: MediaLookup, purpose: Purpose) {
        let request = self.next_request();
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
                self.show_message(media_port, request, room_id, place);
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

    fn show_message(
        &mut self,
        media_port: Arc<dyn MediaPort>,
        request: u64,
        room_id: RoomId,
        place: MediaPlace,
    ) {
        let kind = place.media.kind;
        let event_id = place.media.event_id.clone();
        let item = ShownItem::Message {
            room_id: room_id.clone(),
            place,
        };
        let plays_here = kind == ViewedKind::Photo || cfg!(feature = "video");
        if !plays_here {
            self.show(request, item, ViewerFile::PlaysElsewhere);
            return;
        }
        self.show(request, item, ViewerFile::Fetching);
        self.fetch(request, async move {
            match kind {
                ViewedKind::Photo => media_port.materialize_picture(&room_id, &event_id).await,
                ViewedKind::Video => media_port.materialize_video(&room_id, &event_id).await,
            }
        });
    }

    fn show(&mut self, request: u64, item: ShownItem, file: ViewerFile) {
        self.tasks.cancel_and_detach();
        self.shown = Some(Shown {
            request,
            item,
            file,
        });
        self.publish_shown();
    }

    fn fetch<Fut>(&mut self, request: u64, download: Fut)
    where
        Fut: Future<Output = MediaResult<PathBuf>> + Send + 'static,
    {
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = download.await;
            if let Err(reason) = &outcome {
                tracing::warn!(?reason, "failed to fetch the viewed file");
            }
            AppEvent::ViewerFetched { request, outcome }
        });
    }

    fn end_at(&mut self, step: Step) {
        tracing::debug!(?step, "nothing further to step to");
        let Some(place) = self.shown.as_mut().and_then(|shown| shown.item.place_mut()) else {
            return;
        };
        match step {
            Step::Earlier => place.earlier = false,
            Step::Later => place.later = false,
        }
        self.publish_shown();
    }

    fn follow(&mut self, place: MediaPlace) {
        let Some(shown) = self
            .shown
            .as_mut()
            .and_then(|shown| shown.item.place_mut())
            .filter(|shown| **shown != place)
        else {
            return;
        };
        *shown = place;
        self.publish_shown();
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
        self.publish_shown();
    }

    pub(super) fn viewed_file(&self) -> Option<PathBuf> {
        match &self.shown.as_ref()?.file {
            ViewerFile::Ready(path) => Some(path.clone()),
            ViewerFile::Fetching | ViewerFile::PlaysElsewhere | ViewerFile::Failed(_) => None,
        }
    }

    pub(super) fn target(&self) -> Option<ViewedTarget> {
        let target = match &self.shown.as_ref()?.item {
            ShownItem::Message { room_id, place } => ViewedTarget::Message(ViewedMessage {
                kind: place.media.kind,
                room_id: room_id.clone(),
                event_id: place.media.event_id.clone(),
                filename: place.media.filename.clone().unwrap_or_default(),
                mimetype: place.media.mimetype.clone(),
                path: self.viewed_file(),
            }),
            ShownItem::Picture(picture) => ViewedTarget::Picture(picture.clone()),
        };
        Some(target)
    }

    pub(super) fn close(&mut self) {
        self.tasks.cancel_and_detach();
        let was_open = self.locating.take().is_some() | self.shown.take().is_some();
        if was_open {
            self.hide();
        }
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.locating = None;
        self.shown = None;
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }

    fn publish_shown(&self) {
        if let Some(shown) = &self.shown {
            self.publish(ViewerView {
                item: shown.item.view(),
                file: shown.file.clone(),
            });
        }
    }

    fn publish(&self, view: ViewerView) {
        self.output
            .publish(Box::new(move |state| state.viewer = Some(view)));
    }

    fn hide(&self) {
        self.output.publish(Box::new(|state| state.viewer = None));
    }
}
