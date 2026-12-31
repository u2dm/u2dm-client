use super::AppService;
use crate::app::event::RoomBannerEvent;

impl AppService {
    pub(super) fn follow_banners(&mut self) {
        let port = self.port(|a| &a.room_banners);
        let edited = self.room_edit.edited_room();
        self.room_banners.follow(
            port.as_ref(),
            self.room_info.shown_room(),
            self.selection.listed_space(),
            edited,
        );
        let shown = edited.and_then(|room_id| self.room_banners.shown_in(room_id));
        if let Some(shown) = shown {
            self.room_edit.follow_banner(shown);
        }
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
        }
    }
}
