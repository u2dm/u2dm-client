use std::collections::HashMap;
use std::sync::Arc;

use super::event::{AppEvent, RoomBannerEvent};
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{BannerShown, BannerView, RoomBannersView};
use crate::domain::banner::Banner;
use crate::domain::media::{AttachmentPick, PickedAttachment};
use crate::domain::room::RoomId;
use crate::error::AppError;
use crate::ports::matrix::RoomBannerPort;
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;
use crate::util::format_bytes;

const BANNER_CHANNEL_CAP: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Sheet,
    Space,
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

    fn shows(&self, target: Option<&Banner>) -> bool {
        self.known
            && self.banner.as_ref() == target
            && (target.is_none() || self.file != BannerFile::Fetching)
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

    fn view(&self, writes: &HashMap<RoomId, BannerWrite>) -> BannerView {
        self.watched
            .as_ref()
            .map_or_else(BannerView::default, |watched| BannerView {
                room_id: Some(watched.room_id.clone()),
                shown: watched.shown(),
                busy: writes.contains_key(&watched.room_id),
            })
    }

    fn holds(&self, watch: u64) -> bool {
        self.watched
            .as_ref()
            .is_some_and(|watched| watched.watch == watch)
    }
}

enum BannerChange {
    Picking,
    Sending,
    AwaitingEcho(Option<Banner>),
}

struct BannerWrite {
    request: u64,
    name: String,
    change: BannerChange,
}

pub(super) fn upload_failure(error: &AppError) -> Option<UserMessage> {
    match error {
        AppError::AttachmentTooLarge { limit } => Some(UserMessage::about(
            UserMessageKind::AttachmentTooLarge,
            &format_bytes(*limit),
        )),
        AppError::Io(_) => Some(UserMessage::new(UserMessageKind::AttachmentUnreadable)),
        _ => None,
    }
}

fn change_failure(error: &AppError, name: &str) -> UserMessage {
    upload_failure(error)
        .unwrap_or_else(|| UserMessage::about(UserMessageKind::BannerChangeFailed, &name))
}

pub(super) struct RoomBanners {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    files: Arc<dyn MediaFilePort>,
    sheet: Track,
    space: Track,
    watches: u64,
    known: HashMap<RoomId, Option<Banner>>,
    writes: HashMap<RoomId, BannerWrite>,
    writing: TaskGroup,
    requests: u64,
}

impl RoomBanners {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        files: Arc<dyn MediaFilePort>,
    ) -> Self {
        Self {
            output,
            events,
            files,
            sheet: Track::new("room-banner"),
            space: Track::new("space-banner"),
            watches: 0,
            known: HashMap::new(),
            writes: HashMap::new(),
            writing: TaskGroup::new("room-banner-writes"),
            requests: 0,
        }
    }

    pub(super) fn follow(
        &mut self,
        port: Option<&Arc<dyn RoomBannerPort>>,
        sheet: Option<&RoomId>,
        space: Option<&RoomId>,
    ) {
        let sheet_moved = self.retarget(Place::Sheet, port, sheet);
        let space_moved = self.retarget(Place::Space, port, space);
        if sheet_moved || space_moved {
            self.settle_unwatched();
            self.publish();
        }
    }

    pub(super) fn shown_in(&self, room_id: &RoomId) -> Option<BannerShown> {
        self.watching(room_id).map(Watched::shown)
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
        self.settle(&room_id);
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
        let room_id = watched.room_id.clone();
        self.settle(&room_id);
        self.publish();
    }

    pub(super) fn choose(&mut self, room_id: RoomId, name: String) {
        if !self.begin_write(&room_id, name, BannerChange::Picking) {
            return;
        }
        let request = self.requests;
        let files = Arc::clone(&self.files);
        self.writing.spawn_reporting(&self.events, async move {
            let picked = match files.pick_attachment(AttachmentPick::Image).await {
                Ok(picked) => picked.filter(PickedAttachment::is_image),
                Err(e) => {
                    tracing::warn!("no image was picked for the room's banner: {e}");
                    None
                }
            };
            AppEvent::RoomBanner(RoomBannerEvent::Picked {
                request,
                room_id,
                picked: picked.map(Box::new),
            })
        });
    }

    pub(super) fn picked(
        &mut self,
        port: Option<Arc<dyn RoomBannerPort>>,
        request: u64,
        room_id: RoomId,
        picked: Option<Box<PickedAttachment>>,
    ) {
        let Some(write) = self
            .writes
            .get_mut(&room_id)
            .filter(|write| write.request == request)
        else {
            return;
        };
        let (Some(port), Some(picked)) = (port, picked) else {
            tracing::debug!(room = %room_id, "no banner was chosen");
            self.writes.remove(&room_id);
            self.publish();
            return;
        };
        write.change = BannerChange::Sending;
        let name = write.name.clone();
        self.writing.spawn_reporting(&self.events, async move {
            let written = port.set_banner(&room_id, &picked).await.map_err(|e| {
                tracing::warn!(%room_id, "failed to change the room's banner: {e}");
                change_failure(&e, &name)
            });
            AppEvent::RoomBanner(RoomBannerEvent::Written {
                request,
                room_id,
                written: written.map(Some),
            })
        });
    }

    pub(super) fn remove(&mut self, port: Arc<dyn RoomBannerPort>, room_id: RoomId, name: String) {
        if !self.begin_write(&room_id, name.clone(), BannerChange::Sending) {
            return;
        }
        let request = self.requests;
        self.writing.spawn_reporting(&self.events, async move {
            let written = port.remove_banner(&room_id).await.map_err(|e| {
                tracing::warn!(%room_id, "failed to remove the room's banner: {e}");
                UserMessage::about(UserMessageKind::BannerRemoveFailed, &name)
            });
            AppEvent::RoomBanner(RoomBannerEvent::Written {
                request,
                room_id,
                written: written.map(|()| None),
            })
        });
    }

    pub(super) fn written(
        &mut self,
        request: u64,
        room_id: &RoomId,
        written: Result<Option<Banner>, UserMessage>,
    ) -> Option<UserMessage> {
        let write = self
            .writes
            .get_mut(room_id)
            .filter(|write| write.request == request)?;
        let failure = match written {
            Ok(target) => {
                tracing::debug!(room = %room_id, banner = ?target, "the room's banner was written");
                self.known.insert(room_id.clone(), target.clone());
                write.change = BannerChange::AwaitingEcho(target);
                self.settle(room_id);
                None
            }
            Err(message) => {
                self.writes.remove(room_id);
                Some(message)
            }
        };
        self.publish();
        failure
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(
            self.sheet.tasks.restart(),
            self.space.tasks.restart(),
            self.writing.restart()
        );
        self.sheet.watched = None;
        self.space.watched = None;
        self.known.clear();
        self.writes.clear();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.sheet.tasks.shutdown(),
            self.space.tasks.shutdown(),
            self.writing.shutdown()
        );
    }

    fn track_mut(&mut self, place: Place) -> &mut Track {
        match place {
            Place::Sheet => &mut self.sheet,
            Place::Space => &mut self.space,
        }
    }

    fn tasks(&mut self, place: Place) -> (&mut TaskGroup, &EventSender) {
        let tasks = match place {
            Place::Sheet => &mut self.sheet.tasks,
            Place::Space => &mut self.space.tasks,
        };
        (tasks, &self.events)
    }

    fn place_of(&self, watch: u64) -> Option<Place> {
        if self.sheet.holds(watch) {
            Some(Place::Sheet)
        } else if self.space.holds(watch) {
            Some(Place::Space)
        } else {
            None
        }
    }

    fn watching(&self, room_id: &RoomId) -> Option<&Watched> {
        [&self.sheet, &self.space]
            .into_iter()
            .filter_map(|track| track.watched.as_ref())
            .find(|watched| watched.room_id == *room_id)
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

    fn begin_write(&mut self, room_id: &RoomId, name: String, change: BannerChange) -> bool {
        if self.writes.contains_key(room_id) {
            tracing::debug!(room = %room_id, "a change of the room's banner is already under way");
            return false;
        }
        self.requests = self.requests.wrapping_add(1);
        self.writes.insert(
            room_id.clone(),
            BannerWrite {
                request: self.requests,
                name,
                change,
            },
        );
        self.publish();
        true
    }

    fn settle(&mut self, room_id: &RoomId) {
        let Some(BannerWrite {
            change: BannerChange::AwaitingEcho(target),
            ..
        }) = self.writes.get(room_id)
        else {
            return;
        };
        if self
            .watching(room_id)
            .is_none_or(|watched| watched.shows(target.as_ref()))
        {
            tracing::debug!(room = %room_id, "the room shows its new banner");
            self.writes.remove(room_id);
        }
    }

    fn settle_unwatched(&mut self) {
        let sheet = self.sheet.room_id().cloned();
        let space = self.space.room_id().cloned();
        self.writes.retain(|room_id, write| {
            !matches!(write.change, BannerChange::AwaitingEcho(_))
                || sheet.as_ref() == Some(room_id)
                || space.as_ref() == Some(room_id)
        });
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
            sheet: self.sheet.view(&self.writes),
            space: self.space.view(&self.writes),
        };
        self.output
            .publish(Box::new(move |state| state.room_banners = view));
    }
}
