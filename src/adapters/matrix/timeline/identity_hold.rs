use matrix_sdk::Room;
use matrix_sdk::ruma::OwnedUserId;
use tokio::time::timeout;

use super::{PRE_QUEUE_LOOKUP_WAIT, latest_encryption};
use crate::adapters::matrix::identity_alerts::violated_members;
use crate::domain::event_size::Encryption;
use crate::error::{AppError, Result};

enum Hold {
    OwnIdentity,
    Members(Vec<OwnedUserId>),
}

impl Hold {
    fn log(&self, room: &Room) {
        let room_id = room.room_id();
        match self {
            Self::OwnIdentity => tracing::info!(
                %room_id,
                "holding an encrypted send: this session does not trust the account's identity"
            ),
            Self::Members(users) => tracing::info!(
                %room_id,
                ?users,
                "holding an encrypted send: members' identities changed and nobody answered yet"
            ),
        }
    }
}

pub(in crate::adapters::matrix) async fn refuse_held(room: &Room) -> Result<()> {
    if matches!(latest_encryption(room).await, Encryption::Plain) {
        return Ok(());
    }
    match timeout(PRE_QUEUE_LOOKUP_WAIT, hold_of(room)).await {
        Ok(None) => Ok(()),
        Ok(Some(hold)) => {
            hold.log(room);
            Err(AppError::SendHeld)
        }
        Err(_) => {
            tracing::warn!(
                room_id = %room.room_id(),
                waited = ?PRE_QUEUE_LOOKUP_WAIT,
                "holding an encrypted send, since the room's identities did not load in time"
            );
            Err(AppError::SendHeld)
        }
    }
}

async fn hold_of(room: &Room) -> Option<Hold> {
    let trusts_own_identity = room
        .client()
        .encryption()
        .get_user_identity(room.own_user_id())
        .await
        .ok()
        .flatten()
        .is_some_and(|identity| identity.is_verified());
    if !trusts_own_identity {
        return Some(Hold::OwnIdentity);
    }
    let members = violated_members(room).await;
    (!members.is_empty()).then_some(Hold::Members(members))
}
