use async_trait::async_trait;
use tokio::sync::{mpsc, watch};

use super::{DemoAuthed, ListKind, announce_lists, current_lists, unavailable_if};
use crate::adapters::demo::uploads::{UploadedAs, upload};
use crate::adapters::demo::{attachments, room_edit};
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::domain::room_edit::RoomSettings;
use crate::error::{AppError, Result};
use crate::ports::matrix::RoomEditPort;

#[async_trait]
impl RoomEditPort for DemoAuthed {
    async fn follow_room(
        &self,
        room_id: &RoomId,
        settings_tx: mpsc::Sender<RoomSettings>,
    ) -> Result<()> {
        let Some(mut board) = self.settings_board(room_id).map(|board| board.subscribe()) else {
            return Ok(());
        };
        loop {
            let settings = board.borrow_and_update().clone();
            tracing::debug!(%room_id, ?settings, "demo: the room's settings");
            if settings_tx.send(settings).await.is_err() || board.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn set_name(&self, room_id: &RoomId, name: &str) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(room_edit::scenario().name_fails, "changing a room's name")?;
        tracing::info!(%room_id, name, "demo: the room's name is changed");
        let name = name.to_owned();
        self.echo_setting(room_id, move |settings| settings.name = name);
        Ok(())
    }

    async fn set_topic(&self, room_id: &RoomId, topic: &str) -> Result<()> {
        room_edit::pause().await;
        if room_edit::scenario().topic_is_too_long {
            return Err(AppError::EventRefusedAsTooLarge);
        }
        unavailable_if(room_edit::scenario().topic_fails, "changing a room's topic")?;
        tracing::info!(%room_id, topic, "demo: the room's topic is changed");
        let topic = topic.to_owned();
        self.echo_setting(room_id, move |settings| settings.topic = topic);
        Ok(())
    }

    async fn set_avatar(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<String> {
        room_edit::pause().await;
        if attachments::scenario().refuses_size {
            return Err(AppError::AttachmentTooLarge {
                limit: attachments::PRETEND_UPLOAD_LIMIT,
            });
        }
        unavailable_if(
            room_edit::scenario().avatar_fails,
            "changing a room's picture",
        )?;
        let mxc = upload(UploadedAs::RoomAvatar, picked.path.clone());
        tracing::info!(%room_id, mxc, "demo: the room's picture is changed");
        let shown = mxc.clone();
        self.echo_setting(room_id, move |settings| settings.avatar_mxc = Some(shown));
        Ok(mxc)
    }

    async fn remove_avatar(&self, room_id: &RoomId) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().avatar_fails,
            "removing a room's picture",
        )?;
        tracing::info!(%room_id, "demo: the room's picture is removed");
        self.echo_setting(room_id, |settings| settings.avatar_mxc = None);
        Ok(())
    }
}

impl DemoAuthed {
    fn settings_board(&self, room_id: &RoomId) -> Option<watch::Sender<RoomSettings>> {
        let mut boards = self.settings_boards.lock().ok()?;
        let board = boards
            .entry(room_id.clone())
            .or_insert_with(|| watch::channel(self.settings_at_first(room_id)).0);
        Some(board.clone())
    }

    fn settings_at_first(&self, room_id: &RoomId) -> RoomSettings {
        let unset = RoomSettings {
            powers: room_edit::powers(),
            ..RoomSettings::default()
        };
        let lists = current_lists(&self.lists);
        let spaces = lists.spaces();
        if let Some(space) = spaces.iter().find(|space| space.id == room_id.as_ref()) {
            return RoomSettings {
                name: space.name.clone(),
                topic: self
                    .about_at_first(room_id)
                    .and_then(|about| about.topic)
                    .map(|topic| topic.plain)
                    .unwrap_or_default(),
                avatar_mxc: space.avatar_mxc.clone(),
                ..unset
            };
        }
        let rooms = lists.rooms();
        let Some(room) = rooms.iter().find(|room| room.id == *room_id) else {
            return unset;
        };
        let topic = room.topic.clone().unwrap_or_default();
        if room.is_direct {
            return RoomSettings { topic, ..unset };
        }
        RoomSettings {
            name: room.display_name.clone(),
            topic,
            avatar_mxc: room.avatar_mxc.clone(),
            ..unset
        }
    }

    fn echo_setting(
        &self,
        room_id: &RoomId,
        change: impl FnOnce(&mut RoomSettings) + Send + 'static,
    ) {
        if room_edit::scenario().echo_is_lost {
            return;
        }
        let Some(board) = self.settings_board(room_id) else {
            return;
        };
        let room_id = room_id.to_string();
        let changed = self.list_of(&room_id);
        self.after_lag(room_edit::ECHO_LAG, move |sink, lists| {
            if let Ok(mut lists) = lists.lock() {
                board.send_modify(change);
                let settings = board.borrow().clone();
                lists.overrides.edited.insert(room_id, settings);
            }
            announce_lists(sink, lists, &[changed]);
        });
    }

    fn list_of(&self, room_id: &str) -> ListKind {
        let spaces = current_lists(&self.lists).spaces();
        if spaces.iter().any(|space| space.id == room_id) {
            ListKind::Spaces
        } else {
            ListKind::Rooms
        }
    }
}
