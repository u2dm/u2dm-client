use std::sync::Arc;

use super::UserInfo;
use crate::app::event::{AppEvent, UserInfoEvent};
use crate::commands::view::BannerShown;
use crate::domain::banner::Banner;
use crate::domain::user_info::{ProfileBanner, UserProfile};
use crate::ports::matrix::UserInfoPort;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BannerFile {
    Fetching,
    Landed,
    Failed,
}

pub(super) fn shown(banner: &ProfileBanner, file: BannerFile) -> BannerShown {
    let ProfileBanner::Known(known) = banner else {
        return BannerShown::Unknown;
    };
    let Some(banner) = known.clone() else {
        return BannerShown::None;
    };
    match file {
        BannerFile::Fetching => BannerShown::Loading(banner),
        BannerFile::Landed => BannerShown::Ready(banner),
        BannerFile::Failed => BannerShown::Failed(banner),
    }
}

impl UserInfo {
    pub(in crate::app) fn banner_fetched(
        &mut self,
        generation: u64,
        banner: &Banner,
        landed: bool,
    ) {
        let Some(open) = self.current(generation) else {
            return;
        };
        if open.profile().and_then(UserProfile::banner) != Some(banner) {
            return;
        }
        open.banner_file = if landed {
            BannerFile::Landed
        } else {
            tracing::debug!(user = %open.user_id, mxc = banner.mxc, "the person's banner did not download");
            BannerFile::Failed
        };
        self.publish();
    }

    pub(super) fn spawn_banner_fetch(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        banner: Banner,
        generation: u64,
    ) {
        self.tasks.spawn_reporting(&self.events, async move {
            let landed = port.fetch_banner(&banner).await;
            AppEvent::UserInfo(UserInfoEvent::BannerFetched {
                generation,
                banner,
                landed,
            })
        });
    }
}
