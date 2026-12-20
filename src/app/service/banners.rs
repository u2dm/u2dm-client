use super::AppService;
use crate::app::event::RoomBannerEvent;

impl AppService {
    pub(super) fn follow_banners(&mut self) {
        let port = self.port(|a| &a.room_banners);
        self.room_banners.follow(port, self.room_info.shown_room());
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
