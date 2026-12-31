use super::AppService;
use crate::app::event::RoomBannerEvent;
use crate::app::show_toast;
use crate::commands::view::Toast;
use crate::domain::room::RoomId;

impl AppService {
    pub(super) fn follow_banners(&mut self) {
        let port = self.port(|a| &a.room_banners);
        self.room_banners.follow(
            port.as_ref(),
            self.room_info.shown_room(),
            self.selection.listed_space(),
        );
        let edited = self
            .room_edit
            .edited_room()
            .and_then(|room_id| self.room_banners.shown_in(room_id));
        self.room_edit.follow_banner(edited);
    }

    pub(super) fn choose_space_banner(&mut self, space_id: &RoomId) {
        if self.port(|a| &a.room_banners).is_none() {
            return;
        }
        if let Some(name) = self.banner_space_name(space_id) {
            self.room_banners.choose(space_id.clone(), name);
        }
    }

    pub(super) fn remove_space_banner(&mut self, space_id: &RoomId) {
        let Some(port) = self.port(|a| &a.room_banners) else {
            return;
        };
        if let Some(name) = self.banner_space_name(space_id) {
            self.room_banners.remove(port, space_id.clone(), name);
        }
    }

    fn banner_space_name(&self, space_id: &RoomId) -> Option<String> {
        let space = self
            .room_directory
            .space(space_id)
            .filter(|space| space.powers.change_banner);
        if space.is_none() {
            tracing::debug!(%space_id, "the space is not listed or its banner is not yours to change");
        }
        space.map(|space| space.name.clone())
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
                    show_toast(self.output.as_ref(), Toast::Error(failure));
                }
            }
        }
    }
}
