use std::collections::HashMap;
use std::sync::Arc;

use super::event::{AppEvent, RoomBannerEvent};
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{BannerShown, BannerView, RoomBannersView};
use crate::domain::banner::Banner;
use crate::domain::room::RoomId;
use crate::ports::matrix::RoomBannerPort;
use crate::ports::output::AppOutputPort;

const BANNER_CHANNEL_CAP: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Sheet,
    Space,
    Form,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BannerFile {
    Fetching,
    Landed,
    Failed,
}

struct Watched {
    room_id: RoomId,
    watch: u64,
    known: bool,
    banner: Option<Banner>,
    file: BannerFile,
}

impl Watched {
    fn shown(&self) -> BannerShown {
        if !self.known {
            return BannerShown::Unknown;
        }
        let Some(banner) = self.banner.clone() else {
            return BannerShown::None;
        };
        match self.file {
            BannerFile::Fetching => BannerShown::Loading(banner),
            BannerFile::Landed => BannerShown::Ready(banner),
            BannerFile::Failed => BannerShown::Failed(banner),
        }
    }
}

struct Track {
    watched: Option<Watched>,
    tasks: TaskGroup,
}

impl Track {
    fn new(name: &'static str) -> Self {
        Self {
            watched: None,
            tasks: TaskGroup::new(name),
        }
    }

    fn room_id(&self) -> Option<&RoomId> {
        self.watched.as_ref().map(|watched| &watched.room_id)
    }

    fn banner_of(&self, room_id: &RoomId) -> Option<&Banner> {
        self.watched
            .as_ref()
            .filter(|watched| watched.room_id == *room_id)?
            .banner
            .as_ref()
    }

    fn view(&self) -> BannerView {
        self.watched
            .as_ref()
            .map_or_else(BannerView::default, |watched| BannerView {
                room_id: Some(watched.room_id.clone()),
                shown: watched.shown(),
            })
    }

    fn holds(&self, watch: u64) -> bool {
        self.watched
            .as_ref()
            .is_some_and(|watched| watched.watch == watch)
    }
}

pub(super) struct RoomBanners {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    sheet: Track,
    space: Track,
    form: Track,
    watches: u64,
    known: HashMap<RoomId, Option<Banner>>,
}

impl RoomBanners {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            sheet: Track::new("room-banner"),
            space: Track::new("space-banner"),
            form: Track::new("edited-banner"),
            watches: 0,
            known: HashMap::new(),
        }
    }

    pub(super) fn follow(
        &mut self,
        port: Option<&Arc<dyn RoomBannerPort>>,
        sheet: Option<&RoomId>,
        space: Option<&RoomId>,
        edited: Option<&RoomId>,
    ) {
        let edited_elsewhere = edited.filter(|room_id| ![sheet, space].contains(&Some(*room_id)));
        let sheet_moved = self.retarget(Place::Sheet, port, sheet);
        let space_moved = self.retarget(Place::Space, port, space);
        self.retarget(Place::Form, port, edited_elsewhere);
        if sheet_moved || space_moved {
            self.publish();
        }
    }

    pub(super) fn shown_in(&self, room_id: &RoomId) -> Option<BannerShown> {
        [&self.sheet, &self.space, &self.form]
            .into_iter()
            .filter_map(|track| track.watched.as_ref())
            .find(|watched| watched.room_id == *room_id)
            .map(Watched::shown)
    }

    pub(super) fn note_written(&mut self, room_id: RoomId, banner: Option<Banner>) {
        self.known.insert(room_id, banner);
    }

    pub(super) fn sheet_banner(&self, room_id: &RoomId) -> Option<&Banner> {
        self.sheet.banner_of(room_id)
    }

    pub(super) fn space_banner(&self) -> Option<(&RoomId, &Banner)> {
        let space_id = self.space.room_id()?;
        Some((space_id, self.space.banner_of(space_id)?))
    }

    pub(super) fn followed(
        &mut self,
        port: Option<Arc<dyn RoomBannerPort>>,
        watch: u64,
        banner: Option<Banner>,
    ) {
        let Some(place) = self.place_of(watch) else {
            return;
        };
        let Some(watched) = self.track_mut(place).watched.as_mut() else {
            return;
        };
        let room_id = watched.room_id.clone();
        let newly_known = !watched.known;
        watched.known = true;
        let changed = watched.banner != banner;
        if changed {
            watched.banner.clone_from(&banner);
            watched.file = BannerFile::Fetching;
        }
        self.known.insert(room_id.clone(), banner.clone());
        if !changed && !newly_known {
            return;
        }
        if changed {
            tracing::debug!(room = %room_id, banner = ?banner, "showing the room's banner");
            if let (Some(port), Some(banner)) = (port, banner) {
                self.fetch(place, port, watch, banner);
            }
        }
        self.publish();
    }

    pub(super) fn fetched(&mut self, watch: u64, banner: &Banner, landed: bool) {
        let Some(place) = self.place_of(watch) else {
            return;
        };
        let Some(watched) = self.track_mut(place).watched.as_mut() else {
            return;
        };
        if watched.banner.as_ref() != Some(banner) {
            return;
        }
        watched.file = if landed {
            BannerFile::Landed
        } else {
            tracing::debug!(room = %watched.room_id, mxc = banner.mxc, "the room's banner did not download");
            BannerFile::Failed
        };
        self.publish();
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(
            self.sheet.tasks.restart(),
            self.space.tasks.restart(),
            self.form.tasks.restart()
        );
        for track in [&mut self.sheet, &mut self.space, &mut self.form] {
            track.watched = None;
        }
        self.known.clear();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.sheet.tasks.shutdown(),
            self.space.tasks.shutdown(),
            self.form.tasks.shutdown()
        );
    }

    fn track_mut(&mut self, place: Place) -> &mut Track {
        match place {
            Place::Sheet => &mut self.sheet,
            Place::Space => &mut self.space,
            Place::Form => &mut self.form,
        }
    }

    fn tasks(&mut self, place: Place) -> (&mut TaskGroup, &EventSender) {
        let tasks = match place {
            Place::Sheet => &mut self.sheet.tasks,
            Place::Space => &mut self.space.tasks,
            Place::Form => &mut self.form.tasks,
        };
        (tasks, &self.events)
    }

    fn place_of(&self, watch: u64) -> Option<Place> {
        [
            (Place::Sheet, &self.sheet),
            (Place::Space, &self.space),
            (Place::Form, &self.form),
        ]
        .into_iter()
        .find_map(|(place, track)| track.holds(watch).then_some(place))
    }

    fn retarget(
        &mut self,
        place: Place,
        port: Option<&Arc<dyn RoomBannerPort>>,
        room: Option<&RoomId>,
    ) -> bool {
        let wanted = port.and(room);
        let track = self.track_mut(place);
        if track.room_id() == wanted {
            return false;
        }
        track.tasks.cancel_and_detach();
        track.watched = None;
        if let (Some(port), Some(room_id)) = (port, wanted) {
            self.watch(place, Arc::clone(port), room_id.clone());
        }
        true
    }

    fn watch(&mut self, place: Place, port: Arc<dyn RoomBannerPort>, room_id: RoomId) {
        self.watches = self.watches.wrapping_add(1);
        let watch = self.watches;
        let remembered = self.known.get(&room_id).cloned();
        tracing::debug!(room = %room_id, watch, "following the room's banner");
        let known = remembered.is_some();
        let banner = remembered.flatten();
        self.track_mut(place).watched = Some(Watched {
            room_id: room_id.clone(),
            watch,
            known,
            banner: banner.clone(),
            file: BannerFile::Fetching,
        });
        if let Some(banner) = banner {
            self.fetch(place, Arc::clone(&port), watch, banner);
        }
        let (tasks, events) = self.tasks(place);
        tasks.spawn_follow(
            events,
            BANNER_CHANNEL_CAP,
            move |banner_tx| async move {
                if let Err(e) = port.follow_banner(&room_id, banner_tx).await {
                    tracing::warn!(%room_id, "failed to follow the room's banner: {e}");
                }
            },
            move |banner| AppEvent::RoomBanner(RoomBannerEvent::Followed { watch, banner }),
        );
    }

    fn fetch(&mut self, place: Place, port: Arc<dyn RoomBannerPort>, watch: u64, banner: Banner) {
        let (tasks, events) = self.tasks(place);
        tasks.spawn_reporting(events, async move {
            let landed = port.fetch_banner(&banner).await;
            AppEvent::RoomBanner(RoomBannerEvent::Fetched {
                watch,
                banner,
                landed,
            })
        });
    }

    fn publish(&self) {
        let view = RoomBannersView {
            sheet: self.sheet.view(),
            space: self.space.view(),
        };
        self.output
            .publish(Box::new(move |state| state.room_banners = view));
    }
}
