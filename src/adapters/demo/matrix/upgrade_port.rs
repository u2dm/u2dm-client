use std::sync::atomic::Ordering;

use async_trait::async_trait;
use tokio::sync::watch;

use super::{DemoAuthed, current_lists, unavailable, unavailable_if};
use crate::adapters::demo::{account, data, upgrades};
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessageBody, ServiceEvent};
use crate::domain::room::RoomId;
use crate::domain::room_edit::RoomSettings;
use crate::domain::room_upgrade::{UpgradeFailure, UpgradeResult, UpgradedRoom};
use crate::domain::user_info::UserId;
use crate::error::{AppError, Result};
use crate::ports::matrix::{InvitePeoplePort, UpgradePort};

#[async_trait]
impl UpgradePort for DemoAuthed {
    async fn join_successor(&self, room_id: &RoomId) -> Result<()> {
        self.join_linked(room_id, data::successor_of(room_id)).await
    }

    async fn join_predecessor(&self, room_id: &RoomId) -> Result<()> {
        self.join_linked(room_id, data::predecessor_of(room_id))
            .await
    }

    async fn default_version(&self) -> Result<String> {
        unavailable_if(
            upgrades::scenario().version_is_unknown,
            "reading the default room version",
        )?;
        Ok(account::DEFAULT_ROOM_VERSION.to_owned())
    }

    async fn upgrade(&self, room_id: &RoomId, version: &str, spaces: &[RoomId]) -> UpgradeResult {
        upgrades::pause().await;
        let scenario = upgrades::scenario();
        if scenario.upgrade_is_refused {
            return Err(UpgradeFailure::Refused);
        }
        if scenario.upgrade_fails {
            return Err(UpgradeFailure::Failed);
        }
        let serial = self.creations.fetch_add(1, Ordering::Relaxed) + 1;
        let replacement = RoomId::new(data::upgraded_room_id(serial));
        tracing::info!(%room_id, %replacement, version, ?spaces, "demo: the room is upgraded");
        let (not_added_to, added_to) = if scenario.spaces_fail {
            (spaces.to_vec(), Vec::new())
        } else {
            (Vec::new(), spaces.to_vec())
        };
        if !scenario.echo_lost {
            self.replace_room(room_id, &replacement, version, &added_to)
                .ok_or(UpgradeFailure::Failed)?;
            self.echo_join();
        }
        upgrades::pause_before_the_answer().await;
        Ok(UpgradedRoom {
            room_id: replacement,
            added_to,
            not_added_to,
        })
    }

    async fn invite(&self, room_id: &RoomId, user_id: &UserId) -> InviteResult {
        upgrades::pause_invite().await;
        if let Some(wait) = upgrades::limit_on_this_invite() {
            tracing::info!(%user_id, ?wait, "demo: the homeserver limits the invites");
            return Err(InviteFailure::RateLimited(Some(wait)));
        }
        if upgrades::blocks_this_invite(user_id) {
            return Err(InviteFailure::Blocked);
        }
        InvitePeoplePort::invite(self, room_id, user_id, None).await
    }
}

impl DemoAuthed {
    async fn join_linked(&self, room_id: &RoomId, linked: Option<RoomId>) -> Result<()> {
        upgrades::pause().await;
        if upgrades::scenario().join_fails {
            return Err(unavailable("joining across a room upgrade"));
        }
        let Some(linked) = linked else {
            return Err(AppError::Other(format!("no upgrade links {room_id}")));
        };
        tracing::debug!(%room_id, %linked, "demo: joining the other end of a room upgrade");
        if upgrades::scenario().echo_lost {
            return Ok(());
        }
        self.remember_join(&linked);
        self.echo_join();
        Ok(())
    }

    fn replace_room(
        &self,
        room_id: &RoomId,
        replacement: &RoomId,
        version: &str,
        spaces: &[RoomId],
    ) -> Option<()> {
        let rooms = current_lists(&self.lists).rooms();
        let old = rooms.iter().find(|room| room.id == *room_id)?;
        let settings = self.settings_board(room_id)?.borrow().clone();
        let replaced = data::Replacement::of(old, replacement, &settings.version, version);
        let settings = RoomSettings {
            version: data::room_version(version),
            ..settings
        };
        if let Ok(mut boards) = self.settings_boards.lock() {
            boards.insert(replacement.clone(), watch::channel(settings).0);
        }
        self.keep_banner(room_id, replacement);
        for (room, event) in [
            (room_id, ServiceEvent::RoomUpgraded),
            (replacement, ServiceEvent::UpgradedRoomCreated),
        ] {
            self.note_service(room, event);
        }
        self.change_lists(|lists| {
            for space in spaces {
                let children = lists.overrides.replaced_children.entry(space.to_string());
                children
                    .or_default()
                    .insert(room_id.to_string(), replacement.to_string());
            }
            lists.overrides.replacements.push(replaced);
        });
        Some(())
    }

    fn note_service(&self, room_id: &RoomId, event: ServiceEvent) {
        let you = NamedUser::new(data::own_user(), data::own_sender_name());
        let serial = self.sent.fetch_add(1, Ordering::Relaxed);
        let row = data::arrived_message(serial, &you, MessageBody::Service(event));
        if let Ok(mut arrived) = self.arrived.lock() {
            arrived.entry(room_id.clone()).or_default().push(row);
        }
    }
}
