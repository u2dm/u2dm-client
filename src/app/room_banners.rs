use std::collections::HashMap;
use std::sync::Arc;

use super::event::{AppEvent, RoomBannerEvent};
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::view::{BannerShown, BannerView, RoomBannersView};
use crate::domain::room::RoomId;
use crate::domain::room_banner::RoomBanner;
use crate::ports::matrix::RoomBannerPort;
use crate::ports::output::AppOutputPort;

const BANNER_CHANNEL_CAP: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BannerFile {
    Fetching,
    Landed,
    Failed,
}

struct Watched {
    room_id: RoomId,
    watch: u64,
    banner: Option<RoomBanner>,
    file: BannerFile,
}

impl Watched {
    fn shown(&self) -> BannerShown {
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

    fn view(&self) -> BannerView {
        self.watched
            .as_ref()
            .map_or_else(BannerView::default, |watched| BannerView {
                room_id: Some(watched.room_id.clone()),
                shown: watched.shown(),
            })
    }

    fn current(&mut self, watch: u64) -> Option<&mut Watched> {
        self.watched
            .as_mut()
            .filter(|watched| watched.watch == watch)
    }
}

pub(super) struct RoomBanners {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    sheet: Track,
    watches: u64,
    known: HashMap<RoomId, Option<RoomBanner>>,
}

impl RoomBanners {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            sheet: Track::new("room-banner"),
            watches: 0,
            known: HashMap::new(),
        }
    }

    pub(super) fn follow(&mut self, port: Option<Arc<dyn RoomBannerPort>>, sheet: Option<&RoomId>) {
        let wanted = port.as_ref().and(sheet);
        if self.sheet.room_id() == wanted {
            return;
        }
        self.sheet.tasks.cancel_and_detach();
        self.sheet.watched = None;
        if let (Some(port), Some(room_id)) = (port, wanted) {
            self.watch(port, room_id.clone());
        }
        self.publish();
    }

    pub(super) fn followed(
        &mut self,
        port: Option<Arc<dyn RoomBannerPort>>,
        watch: u64,
        banner: Option<RoomBanner>,
    ) {
        let Some(watched) = self.sheet.current(watch) else {
            return;
        };
        self.known.insert(watched.room_id.clone(), banner.clone());
        if watched.banner == banner {
            return;
        }
        tracing::debug!(room = %watched.room_id, banner = ?banner, "showing the room's banner");
        watched.banner = banner;
        watched.file = BannerFile::Fetching;
        if let (Some(port), Some(banner)) = (port, watched.banner.clone()) {
            self.fetch(port, watch, banner);
        }
        self.publish();
    }

    pub(super) fn fetched(&mut self, watch: u64, banner: &RoomBanner, landed: bool) {
        let Some(watched) = self.sheet.current(watch) else {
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
        self.sheet.tasks.restart().await;
        self.sheet.watched = None;
        self.known.clear();
    }

    pub(super) async fn shutdown(&mut self) {
        self.sheet.tasks.shutdown().await;
    }

    fn watch(&mut self, port: Arc<dyn RoomBannerPort>, room_id: RoomId) {
        self.watches = self.watches.wrapping_add(1);
        let watch = self.watches;
        let banner = self.known.get(&room_id).cloned().flatten();
        tracing::debug!(room = %room_id, watch, "following the room's banner");
        self.sheet.watched = Some(Watched {
            room_id: room_id.clone(),
            watch,
            banner: banner.clone(),
            file: BannerFile::Fetching,
        });
        if let Some(banner) = banner {
            self.fetch(Arc::clone(&port), watch, banner);
        }
        self.sheet.tasks.spawn_follow(
            &self.events,
            BANNER_CHANNEL_CAP,
            move |banner_tx| async move {
                if let Err(e) = port.follow_banner(&room_id, banner_tx).await {
                    tracing::warn!(%room_id, "failed to follow the room's banner: {e}");
                }
            },
            move |banner| AppEvent::RoomBanner(RoomBannerEvent::Followed { watch, banner }),
        );
    }

    fn fetch(&mut self, port: Arc<dyn RoomBannerPort>, watch: u64, banner: RoomBanner) {
        self.sheet.tasks.spawn_reporting(&self.events, async move {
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
        };
        self.output
            .publish(Box::new(move |state| state.room_banners = view));
    }
}
