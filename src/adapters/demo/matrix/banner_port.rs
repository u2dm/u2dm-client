use async_trait::async_trait;
use tokio::sync::{mpsc, watch};

use super::{DemoAuthed, unavailable_if};
use crate::adapters::demo::pace::sleep;
use crate::adapters::demo::uploads::{UploadedAs, upload};
use crate::adapters::demo::{attachments, data, media, room_banners};
use crate::domain::banner::Banner;
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::error::{AppError, Result};
use crate::ports::matrix::RoomBannerPort;

#[async_trait]
impl RoomBannerPort for DemoAuthed {
    async fn follow_banner(
        &self,
        room_id: &RoomId,
        banner_tx: mpsc::Sender<Option<Banner>>,
    ) -> Result<()> {
        room_banners::pause().await;
        let Some(mut board) = self.banner_board(room_id).map(|board| board.subscribe()) else {
            return Ok(());
        };
        loop {
            let banner = board.borrow_and_update().clone();
            tracing::debug!(%room_id, ?banner, "demo: the room's banner");
            if banner_tx.send(banner).await.is_err() || board.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn fetch_banner(&self, banner: &Banner) -> bool {
        if room_banners::was_fetched(&banner.mxc) {
            return true;
        }
        room_banners::pause().await;
        if room_banners::scenario().fetch_fails || media::banner_asset(&banner.mxc).is_none() {
            tracing::debug!(mxc = banner.mxc, "demo: the banner does not download");
            return false;
        }
        room_banners::remember_fetched(&banner.mxc);
        true
    }

    async fn set_banner(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<Banner> {
        room_banners::pause().await;
        if attachments::scenario().refuses_size {
            return Err(AppError::AttachmentTooLarge {
                limit: attachments::PRETEND_UPLOAD_LIMIT,
            });
        }
        unavailable_if(
            room_banners::scenario().change_fails,
            "changing a room's banner",
        )?;
        let banner = Banner {
            mxc: upload(UploadedAs::Banner, picked.path.clone()),
        };
        tracing::info!(%room_id, mxc = banner.mxc, "demo: the room's banner is changed");
        self.echo_banner(room_id, Some(banner.clone()));
        Ok(banner)
    }

    async fn remove_banner(&self, room_id: &RoomId) -> Result<()> {
        room_banners::pause().await;
        unavailable_if(
            room_banners::scenario().remove_fails,
            "removing a room's banner",
        )?;
        tracing::info!(%room_id, "demo: the room's banner is removed");
        self.echo_banner(room_id, None);
        Ok(())
    }
}

impl DemoAuthed {
    fn banner_board(&self, room_id: &RoomId) -> Option<watch::Sender<Option<Banner>>> {
        let mut boards = self.banner_boards.lock().ok()?;
        let board = boards
            .entry(room_id.clone())
            .or_insert_with(|| watch::channel(data::fixture_banner(room_id)).0);
        Some(board.clone())
    }

    pub(super) fn keep_banner(&self, room_id: &RoomId, replacement: &RoomId) {
        let banner = self
            .banner_board(room_id)
            .and_then(|board| board.borrow().clone());
        if let Ok(mut boards) = self.banner_boards.lock() {
            boards.insert(replacement.clone(), watch::channel(banner).0);
        }
    }

    fn echo_banner(&self, room_id: &RoomId, banner: Option<Banner>) {
        let Some(board) = self.banner_board(room_id) else {
            return;
        };
        tokio::spawn(async move {
            sleep(room_banners::ECHO_LAG).await;
            board.send_replace(banner);
        });
    }
}
