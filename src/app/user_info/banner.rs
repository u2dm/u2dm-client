use std::sync::Arc;

use super::{OpenSheet, UserInfo};
use crate::app::event::{AppEvent, UserInfoEvent};
use crate::app::room_banners::upload_failure;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::BannerShown;
use crate::domain::banner::Banner;
use crate::domain::media::{AttachmentPick, PickedAttachment};
use crate::domain::user_info::{ProfileBanner, UserId, UserProfile};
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Permission {
    #[default]
    Unasked,
    Asking,
    Answered(bool),
}

enum BannerChange {
    Picking,
    Sending,
    Settling(Option<Banner>),
}

struct BannerWrite {
    request: u64,
    owner: UserId,
    change: BannerChange,
}

#[derive(Default)]
pub(super) struct OwnBanner {
    permission: Permission,
    write: Option<BannerWrite>,
    requests: u64,
    writes: u64,
}

impl OwnBanner {
    pub(super) fn may_change(&self) -> bool {
        self.permission == Permission::Answered(true)
    }

    pub(super) fn busy(&self) -> bool {
        self.write.is_some()
    }

    pub(super) fn writes(&self) -> u64 {
        self.writes
    }
}

fn write_settled(open: Option<&OpenSheet>, owner: &UserId, target: Option<&Banner>) -> bool {
    let Some(open) = open.filter(|open| open.user_id == *owner) else {
        return true;
    };
    let Some(profile) = open.profile() else {
        return false;
    };
    match &profile.banner {
        ProfileBanner::Unknown => false,
        ProfileBanner::Known(shown) if shown.as_ref() != target => true,
        ProfileBanner::Known(_) => target.is_none() || open.banner_file != BannerFile::Fetching,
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
        self.settle_banner_write();
        self.publish();
    }

    pub(in crate::app) fn banner_permission_read(&mut self, may_change: bool) {
        tracing::debug!(may_change, "read whether your banner can be changed");
        self.own_banner.permission = Permission::Answered(may_change);
        self.publish();
    }

    pub(in crate::app) fn choose_banner(&mut self, owner: UserId) {
        if !self.begin_banner_write(owner, BannerChange::Picking) {
            return;
        }
        let request = self.own_banner.requests;
        let files = Arc::clone(&self.files);
        self.actions.spawn_reporting(&self.events, async move {
            let picked = match files.pick_attachment(AttachmentPick::Image).await {
                Ok(picked) => picked.filter(PickedAttachment::is_image),
                Err(e) => {
                    tracing::warn!("no image was picked for your banner: {e}");
                    None
                }
            };
            AppEvent::UserInfo(UserInfoEvent::BannerPicked {
                request,
                picked: picked.map(Box::new),
            })
        });
    }

    pub(in crate::app) fn banner_picked(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        request: u64,
        picked: Option<Box<PickedAttachment>>,
    ) {
        let Some(write) = self
            .own_banner
            .write
            .as_mut()
            .filter(|write| write.request == request)
        else {
            return;
        };
        let Some(picked) = picked else {
            tracing::debug!("no banner was chosen");
            self.own_banner.write = None;
            self.publish();
            return;
        };
        write.change = BannerChange::Sending;
        self.actions.spawn_reporting(&self.events, async move {
            let written = port.set_own_banner(&picked).await.map_err(|e| {
                tracing::warn!("failed to change your banner: {e}");
                upload_failure(&e)
                    .unwrap_or_else(|| UserMessage::new(UserMessageKind::ProfileBannerChangeFailed))
            });
            AppEvent::UserInfo(UserInfoEvent::BannerWritten {
                request,
                written: written.map(Some),
            })
        });
    }

    pub(in crate::app) fn remove_banner(&mut self, port: Arc<dyn UserInfoPort>, owner: UserId) {
        if !self.begin_banner_write(owner, BannerChange::Sending) {
            return;
        }
        let request = self.own_banner.requests;
        self.actions.spawn_reporting(&self.events, async move {
            let written = port.remove_own_banner().await.map_err(|e| {
                tracing::warn!("failed to remove your banner: {e}");
                UserMessage::new(UserMessageKind::ProfileBannerRemoveFailed)
            });
            AppEvent::UserInfo(UserInfoEvent::BannerWritten {
                request,
                written: written.map(|()| None),
            })
        });
    }

    pub(in crate::app) fn banner_written(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        request: u64,
        written: Result<Option<Banner>, UserMessage>,
    ) {
        let Some(write) = self
            .own_banner
            .write
            .as_mut()
            .filter(|write| write.request == request)
        else {
            return;
        };
        let owner = write.owner.clone();
        match written {
            Ok(target) => {
                tracing::debug!(banner = ?target, "your banner was written");
                write.change = BannerChange::Settling(target.clone());
                self.own_banner.writes = self.own_banner.writes.wrapping_add(1);
                self.show_written(port, &owner, target);
                self.settle_banner_write();
            }
            Err(message) => {
                self.own_banner.write = None;
                self.report(&owner, message);
            }
        }
        self.publish();
    }

    pub(super) fn settle_banner_write(&mut self) {
        let Some(BannerWrite {
            owner,
            change: BannerChange::Settling(target),
            ..
        }) = &self.own_banner.write
        else {
            return;
        };
        if write_settled(self.open.as_ref(), owner, target.as_ref()) {
            tracing::debug!("your new banner is shown");
            self.own_banner.write = None;
        }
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

    pub(super) fn ask_banner_permission(&mut self, port: Arc<dyn UserInfoPort>) {
        if self.own_banner.permission != Permission::Unasked {
            return;
        }
        self.own_banner.permission = Permission::Asking;
        self.actions.spawn_reporting(&self.events, async move {
            let may_change = port.may_change_own_banner().await;
            AppEvent::UserInfo(UserInfoEvent::BannerPermission { may_change })
        });
    }

    fn begin_banner_write(&mut self, owner: UserId, change: BannerChange) -> bool {
        if !self.own_banner.may_change() {
            tracing::debug!("your banner cannot be changed on this homeserver");
            return false;
        }
        if self.own_banner.busy() {
            tracing::debug!("a change of your banner is already under way");
            return false;
        }
        self.own_banner.requests = self.own_banner.requests.wrapping_add(1);
        self.clear_error(&owner);
        self.own_banner.write = Some(BannerWrite {
            request: self.own_banner.requests,
            owner,
            change,
        });
        self.publish();
        true
    }

    fn show_written(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        owner: &UserId,
        target: Option<Banner>,
    ) {
        let Some(open) = self.open.as_mut().filter(|open| open.user_id == *owner) else {
            return;
        };
        let generation = open.generation;
        let written = ProfileBanner::Known(target.clone());
        let Some(profile) = open
            .loaded_mut()
            .filter(|profile| profile.banner != written)
        else {
            return;
        };
        profile.banner = written;
        open.banner_file = BannerFile::Fetching;
        if let Some(banner) = target {
            self.spawn_banner_fetch(port, banner, generation);
        }
    }
}
