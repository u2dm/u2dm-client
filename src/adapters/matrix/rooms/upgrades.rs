use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::deserialized_responses::SyncOrStrippedState;
use matrix_sdk::ruma::api::client::discovery::get_capabilities::v3::Request as CapabilitiesRequest;
use matrix_sdk::ruma::events::SyncStateEvent;
use matrix_sdk::ruma::events::room::member::MembershipState;
use matrix_sdk::ruma::events::room::tombstone::RoomTombstoneEventContent;
use matrix_sdk::ruma::{OwnedRoomId, OwnedUserId, RoomId as MatrixRoomId, RoomOrAliasId};
use matrix_sdk::{Client, Room, RoomState};

use super::invite_people::invite;
use super::leave::membership_of;
use super::replacing::replace;
use crate::adapters::matrix::session::ClientHandle;
use crate::adapters::matrix::user_info::parse_user;
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::room::RoomId;
use crate::domain::room_upgrade::{UpgradeFailure, UpgradeResult};
use crate::domain::user_info::UserId;
use crate::error::{AppError, Result};
use crate::ports::matrix::UpgradePort;

const INVITE_WAIT: Duration = Duration::from_mins(1);

pub(in crate::adapters::matrix) struct MatrixUpgrades {
    matrix: Arc<ClientHandle>,
}

impl MatrixUpgrades {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self { matrix }
    }
}

pub(super) struct LinkedRoom {
    pub(super) room_id: OwnedRoomId,
    pub(super) named_by: OwnedUserId,
}

#[async_trait]
impl UpgradePort for MatrixUpgrades {
    async fn join_successor(&self, room_id: &RoomId) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        let successor = successor(&room).await?;
        join(&room.client(), &successor).await
    }

    async fn join_predecessor(&self, room_id: &RoomId) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        let predecessor = predecessor(&room)?;
        join(&room.client(), &predecessor).await
    }

    async fn default_version(&self) -> Result<String> {
        let client = self.matrix.client().await?;
        let response = client
            .send(CapabilitiesRequest::new())
            .with_request_config(RequestConfig::short_retry())
            .await
            .map_err(AppError::other)?;
        Ok(response.capabilities.room_versions.default.to_string())
    }

    async fn upgrade(&self, room_id: &RoomId, version: &str, spaces: &[RoomId]) -> UpgradeResult {
        let room = self
            .matrix
            .room(room_id)
            .await
            .map_err(|_| UpgradeFailure::Failed)?;
        replace(&room, version, spaces).await
    }

    async fn invite(&self, room_id: &RoomId, user_id: &UserId) -> InviteResult {
        let room = self
            .matrix
            .room(room_id)
            .await
            .map_err(|_| InviteFailure::Failed)?;
        let user = parse_user(user_id).map_err(|_| InviteFailure::Failed)?;
        if matches!(room.get_member_no_sync(&user).await, Ok(Some(member)) if is_in(member.membership()))
        {
            return Ok(());
        }
        let once = RequestConfig::new().disable_retry().timeout(INVITE_WAIT);
        match invite(&room, user.clone(), None, once).await {
            Err(InviteFailure::Refused) if matches!(membership_of(&room, &user).await, Ok(Some(now)) if is_in(&now)) =>
            {
                tracing::debug!(%room_id, %user, "they are in the room or invited already");
                Ok(())
            }
            outcome => outcome,
        }
    }
}

fn is_in(membership: &MembershipState) -> bool {
    matches!(membership, MembershipState::Join | MembershipState::Invite)
}

pub(super) async fn successor(room: &Room) -> Result<LinkedRoom> {
    let raw = room
        .get_state_event_static::<RoomTombstoneEventContent>()
        .await
        .map_err(AppError::other)?
        .ok_or_else(|| AppError::Other("The room has no tombstone".into()))?;
    let tombstone = raw.deserialize().map_err(AppError::other)?;
    match tombstone {
        SyncOrStrippedState::Sync(SyncStateEvent::Original(tombstone)) => Ok(LinkedRoom {
            room_id: tombstone.content.replacement_room,
            named_by: tombstone.sender,
        }),
        SyncOrStrippedState::Sync(SyncStateEvent::Redacted(_))
        | SyncOrStrippedState::Stripped(_) => Err(AppError::Other(
            "The room's tombstone names no replacement room".into(),
        )),
    }
}

fn predecessor(room: &Room) -> Result<LinkedRoom> {
    let create = room
        .create_content()
        .ok_or_else(|| AppError::Other("The room's creation event is not known".into()))?;
    let predecessor = create
        .predecessor
        .ok_or_else(|| AppError::Other("The room replaces no other room".into()))?;
    Ok(LinkedRoom {
        room_id: predecessor.room_id,
        named_by: create.creator,
    })
}

async fn join(client: &Client, linked: &LinkedRoom) -> Result<()> {
    let server = linked.named_by.server_name();
    tracing::info!(
        room_id = %linked.room_id,
        via = %server,
        "joining the other end of a room upgrade"
    );
    match client
        .join_room_by_id_or_alias(
            <&RoomOrAliasId>::from(&*linked.room_id),
            &[server.to_owned()],
        )
        .await
    {
        Ok(_) => Ok(()),
        Err(e) if is_joined(client, &linked.room_id) => {
            tracing::warn!(
                room_id = %linked.room_id,
                "joined the room, but finishing the join failed: {e}"
            );
            Ok(())
        }
        Err(e) => Err(AppError::other(e)),
    }
}

pub(super) fn is_joined(client: &Client, room_id: &MatrixRoomId) -> bool {
    client
        .get_room(room_id)
        .is_some_and(|room| room.state() == RoomState::Joined)
}
