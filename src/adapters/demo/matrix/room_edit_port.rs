use async_trait::async_trait;
use tokio::sync::{mpsc, watch};

use super::{DemoAuthed, ListKind, announce_lists, current_lists, unavailable_if};
use crate::adapters::demo::data::{self, AccessAtFirst, RoomOverrides};
use crate::adapters::demo::uploads::{UploadedAs, upload};
use crate::adapters::demo::{attachments, room_edit};
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::domain::room_access::{HistoryReaders, JoinRule};
use crate::domain::room_addresses::{RoomAddresses, ServerAddresses};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::RoomSettings;
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::{GivenRole, RoomRoles};
use crate::domain::user_info::UserId;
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

    async fn set_join_rule(&self, room_id: &RoomId, rule: &JoinRule) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().access_fails,
            "changing who can join a room",
        )?;
        tracing::info!(%room_id, ?rule, "demo: who can join the room is changed");
        let rule = rule.clone();
        self.echo_setting(room_id, move |settings| settings.join_rule = rule);
        Ok(())
    }

    async fn set_history_readers(&self, room_id: &RoomId, readers: HistoryReaders) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().history_fails,
            "changing who can read a room's history",
        )?;
        tracing::info!(%room_id, ?readers, "demo: who can read the room's history is changed");
        self.echo_setting(room_id, move |settings| settings.history = readers);
        Ok(())
    }

    async fn turn_on_encryption(&self, room_id: &RoomId) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().encryption_fails,
            "turning on a room's encryption",
        )?;
        tracing::info!(%room_id, "demo: the room's encryption is turned on");
        self.echo_setting(room_id, |settings| settings.encrypted = true);
        Ok(())
    }

    async fn give_role(&self, room_id: &RoomId, user_id: &UserId, role: GivenRole) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(room_edit::scenario().role_fails, "changing roles")?;
        if !self.roles_in(room_id).offers(user_id, role) {
            return Err(AppError::SendNotAllowed);
        }
        tracing::info!(%room_id, %user_id, ?role, "demo: someone's role is changed");
        let user_id = user_id.to_string();
        self.echo_roles(room_id.to_string(), move |overrides, room_id| {
            let given = overrides.roles.entry(room_id).or_default();
            given.insert(user_id, role);
        });
        Ok(())
    }

    async fn require_role(
        &self,
        room_id: &RoomId,
        permission: Permission,
        role: MemberRole,
    ) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().permission_fails,
            "changing permissions",
        )?;
        if !self.roles_in(room_id).may_require(permission, role) {
            return Err(AppError::SendNotAllowed);
        }
        tracing::info!(%room_id, ?permission, ?role, "demo: what each role may do is changed");
        self.echo_roles(room_id.to_string(), move |overrides, room_id| {
            let required = overrides.required_roles.entry(room_id).or_default();
            required.insert(permission, role);
        });
        Ok(())
    }
}

impl DemoAuthed {
    pub(super) fn roles_in(&self, room_id: &str) -> RoomRoles {
        data::roles_in(room_id, &current_lists(&self.lists).overrides)
    }

    fn echo_roles(
        &self,
        room_id: String,
        change: impl FnOnce(&mut RoomOverrides, String) + Send + 'static,
    ) {
        if room_edit::scenario().echo_is_lost {
            return;
        }
        let board = self.settings_board(&RoomId::new(&room_id));
        let changed = self.list_of(&room_id);
        self.after_lag(room_edit::ECHO_LAG, move |sink, lists| {
            if let Ok(mut lists) = lists.lock() {
                change(&mut lists.overrides, room_id.clone());
                let roles = data::roles_in(&room_id, &lists.overrides);
                if let Some(board) = board {
                    board.send_modify(|settings| {
                        settings.powers =
                            room_edit::powers(changed.edited_kind(), roles.may_change_roles());
                    });
                }
            }
            announce_lists(sink, lists, &[changed]);
        });
    }

    pub(super) fn settings_board(&self, room_id: &RoomId) -> Option<watch::Sender<RoomSettings>> {
        let mut boards = self.settings_boards.lock().ok()?;
        let board = boards
            .entry(room_id.clone())
            .or_insert_with(|| watch::channel(self.settings_at_first(room_id)).0);
        Some(board.clone())
    }

    pub(super) fn access_at_first(&self, room_id: &RoomId) -> AccessAtFirst {
        let fixture = data::access_at_first(room_id);
        let Some(created) = self.created(room_id) else {
            return fixture;
        };
        AccessAtFirst {
            on_server: ServerAddresses {
                local: created.alias.iter().cloned().collect(),
                listed: false,
            },
            addresses: RoomAddresses::new(created.alias, []),
            join_rule: created.join_rule,
            ..fixture
        }
    }

    fn settings_at_first(&self, room_id: &RoomId) -> RoomSettings {
        let AccessAtFirst {
            join_rule,
            version,
            addresses,
            on_server: _,
        } = self.access_at_first(room_id);
        let may_change_roles = self.roles_in(room_id).may_change_roles();
        let unset = RoomSettings {
            join_rule,
            version,
            addresses,
            powers: room_edit::powers(RoomKind::Room, may_change_roles),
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
                powers: room_edit::powers(RoomKind::Space, may_change_roles),
                ..unset
            };
        }
        let rooms = lists.rooms();
        let Some(room) = rooms.iter().find(|room| room.id == *room_id) else {
            return unset;
        };
        let (name, avatar_mxc) = if room.is_direct {
            (String::new(), None)
        } else {
            (room.display_name.clone(), room.avatar_mxc.clone())
        };
        RoomSettings {
            name,
            topic: room.topic.clone().unwrap_or_default(),
            avatar_mxc,
            history: HistoryReaders::from(room.history_visibility),
            encrypted: room.is_encrypted,
            ..unset
        }
    }

    pub(super) fn echo_setting(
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
