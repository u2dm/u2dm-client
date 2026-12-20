use async_trait::async_trait;
use tokio::sync::{mpsc, watch};

use super::DemoAuthed;
use crate::adapters::demo::{data, media, room_banners};
use crate::domain::room::RoomId;
use crate::domain::room_banner::RoomBanner;
use crate::error::Result;
use crate::ports::matrix::RoomBannerPort;

#[async_trait]
impl RoomBannerPort for DemoAuthed {
    async fn follow_banner(
        &self,
        room_id: &RoomId,
        banner_tx: mpsc::Sender<Option<RoomBanner>>,
    ) -> Result<()> {
        room_banners::pause().await;
        let Some(mut board) = self.banner_board(room_id) else {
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

    async fn fetch_banner(&self, banner: &RoomBanner) -> bool {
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
}

impl DemoAuthed {
    fn banner_board(&self, room_id: &RoomId) -> Option<watch::Receiver<Option<RoomBanner>>> {
        let mut boards = self.banner_boards.lock().ok()?;
        let board = boards
            .entry(room_id.clone())
            .or_insert_with(|| watch::channel(data::fixture_banner(room_id)).0);
        Some(board.subscribe())
    }
}
