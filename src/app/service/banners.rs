use super::AppService;
use crate::app::event::RoomBannerEvent;
use crate::domain::room::RoomId;

impl AppService {
    pub(super) fn follow_banners(&mut self) {
        let port = self.port(|a| &a.room_banners);
        self.room_banners.follow(
            port.as_ref(),
            self.room_info.shown_room(),
            self.selection.listed_space(),
        );
    }

    pub(super) fn choose_room_banner(&mut self, room_id: &RoomId) {
        if self.port(|a| &a.room_banners).is_none() {
            return;
        }
        let Some(name) = self.banner_room_name(room_id) else {
            return;
        };
        self.room_info.forget_error(room_id);
        self.room_banners.choose(room_id.clone(), name);
    }

    pub(super) fn remove_room_banner(&mut self, room_id: &RoomId) {
        let Some(port) = self.port(|a| &a.room_banners) else {
            return;
        };
        let Some(name) = self.banner_room_name(room_id) else {
            return;
        };
        self.room_info.forget_error(room_id);
        self.room_banners.remove(port, room_id.clone(), name);
    }

    fn banner_room_name(&self, room_id: &RoomId) -> Option<String> {
        let room = self
            .room_directory
            .room(room_id)
            .filter(|room| room.may_change_banner)
            .map(|room| room.display_name.clone());
        let space = || {
            self.room_directory
                .space(room_id)
                .filter(|space| space.powers.change_banner)
                .map(|space| space.name.clone())
        };
        let name = room.or_else(space);
        if name.is_none() {
            tracing::debug!(%room_id, "the room is not listed or its banner is not yours to change");
        }
        name
    }

    pub(super) fn handle_room_banner(&mut self, event: RoomBannerEvent) {
        match event {
            RoomBannerEvent::Followed { watch, banner } => {
                let port = self.port(|a| &a.room_banners);
                self.room_banners.followed(port, watch, banner);
            }
            RoomBannerEvent::Fetched {
                watch,
                banner,
                landed,
            } => self.room_banners.fetched(watch, &banner, landed),
            RoomBannerEvent::Picked {
                request,
                room_id,
                picked,
            } => {
                let port = self.port(|a| &a.room_banners);
                self.room_banners.picked(port, request, room_id, picked);
            }
            RoomBannerEvent::Written {
                request,
                room_id,
                written,
            } => {
                if let Some(failure) = self.room_banners.written(request, &room_id, written) {
                    self.room_info.report_failure(&room_id, failure);
                }
            }
        }
    }
}
