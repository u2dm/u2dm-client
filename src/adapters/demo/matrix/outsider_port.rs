use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{DemoAuthed, unavailable};
use crate::adapters::demo::pace::sleep;
use crate::adapters::demo::{media, outsiders, room_info};
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind};
use crate::domain::room::RoomId;
use crate::domain::user_info::{RoomMembership, UserId};
use crate::error::Result;
use crate::ports::matrix::OutsiderPort;

const fn leaves(decision: Decision) -> RoomMembership {
    match decision {
        Decision::Accept => RoomMembership::Invited,
        Decision::Decline | Decision::Unban => RoomMembership::Left,
    }
}

#[async_trait]
impl OutsiderPort for DemoAuthed {
    async fn follow_outsiders(
        &self,
        room_id: &RoomId,
        kind: OutsiderKind,
        listed_tx: mpsc::Sender<Result<Vec<Outsider>>>,
    ) -> Result<()> {
        outsiders::pause().await;
        let mut revisions = outsiders::subscribe();
        let mut sent = None;
        loop {
            revisions.borrow_and_update();
            let listed = if outsiders::listing_fails_now(room_id, kind) {
                Err(unavailable("listing the people outside a room"))
            } else {
                Ok(outsiders::listed(room_id, kind))
            };
            let people = listed.as_ref().ok().cloned();
            if people.is_none() || people != sent {
                sent = people;
                if listed_tx.send(listed).await.is_err() {
                    return Ok(());
                }
            }
            if revisions.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn decide(&self, room_id: &RoomId, user_id: &UserId, decision: Decision) -> InviteResult {
        outsiders::pause().await;
        outsiders::answer(decision)?;
        let kind = decision.about();
        let is_listed = outsiders::listed(room_id, kind)
            .iter()
            .any(|person| person.user_id == *user_id);
        if !is_listed || !self.roles_in(room_id).may_decide(user_id, decision) {
            return Err(InviteFailure::Refused);
        }
        tracing::info!(%room_id, %user_id, ?decision, "demo: decided about someone outside the room");
        if let Ok(mut memberships) = self.memberships.lock() {
            memberships.insert((room_id.clone(), user_id.to_string()), leaves(decision));
        }
        if !outsiders::scenario().echo_lost {
            let (room_id, user_id) = (room_id.clone(), user_id.clone());
            tokio::spawn(async move {
                sleep(room_info::ECHO_LAG).await;
                outsiders::strike_off(&room_id, &user_id, kind);
            });
        }
        Ok(())
    }

    async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        room_info::pause_avatars().await;
        media::fetch_member_avatars(mxcs)
    }
}
