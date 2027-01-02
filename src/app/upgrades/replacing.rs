use std::sync::Arc;
use std::time::Duration;

use tokio::time::timeout;

use super::RoomUpgrades;
use crate::app::event::{AppEvent, UpgradeEvent};
use crate::app::room_directory::Membership;
use crate::app::show_toast;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::Toast;
use crate::domain::member_name::NamedUser;
use crate::domain::room::RoomId;
use crate::domain::room_upgrade::{UpgradeFailure, UpgradedRoom};
use crate::ports::matrix::{RoomInfoPort, UpgradePort};

const MEMBERS_WAIT: Duration = Duration::from_mins(1);

pub(in crate::app) struct Order {
    pub(in crate::app) room_id: RoomId,
    pub(in crate::app) name: String,
    pub(in crate::app) version: String,
    pub(in crate::app) spaces: Vec<RoomId>,
    pub(in crate::app) own: String,
    pub(in crate::app) invites_members: bool,
}

pub(in crate::app) struct Replaced {
    pub(in crate::app) room_id: RoomId,
    pub(in crate::app) outcome: Result<(UpgradedRoom, Vec<NamedUser>), UserMessage>,
}

pub(in crate::app) struct Replacement {
    pub(in crate::app) from: RoomId,
    pub(in crate::app) to: RoomId,
    pub(in crate::app) people: Vec<NamedUser>,
}

pub(super) enum Replacing {
    Asking,
    AwaitingList(Awaited),
}

pub(super) struct Awaited {
    room_id: RoomId,
    listed_in: Vec<RoomId>,
    people: Vec<NamedUser>,
}

impl Awaited {
    fn is_listed(&self, membership: &Membership<'_>) -> bool {
        membership.has_room(&self.room_id)
            && self
                .listed_in
                .iter()
                .filter(|space| membership.has_space(space))
                .all(|space| membership.lists_child(space, &self.room_id))
    }
}

async fn members_of(port: &dyn RoomInfoPort, order: &Order) -> Result<Vec<NamedUser>, UserMessage> {
    if !order.invites_members {
        return Ok(Vec::new());
    }
    let unread = |reason: &str| {
        tracing::warn!(room_id = %order.room_id, "the room is not upgraded, its members are not known: {reason}");
        UserMessage::about(UserMessageKind::RoomUpgradeMembersUnknown, &order.name)
    };
    let members = timeout(MEMBERS_WAIT, port.roster(&order.room_id))
        .await
        .map_err(|_| unread("reading them took too long"))?
        .map_err(|e| unread(&e.to_string()))?;
    Ok(members
        .into_iter()
        .filter(|member| member.user_id != order.own)
        .map(|member| NamedUser::new(member.user_id, member.name))
        .collect())
}

fn refusal(failure: UpgradeFailure, name: &str) -> UserMessage {
    match failure {
        UpgradeFailure::Refused => UserMessage::about(UserMessageKind::RoomUpgradeRefused, &name),
        UpgradeFailure::RateLimited => UserMessage::new(UserMessageKind::RateLimited),
        UpgradeFailure::Failed => UserMessage::about(UserMessageKind::RoomUpgradeFailed, &name),
    }
}

impl RoomUpgrades {
    pub(in crate::app) fn is_replacing(&self, room_id: &RoomId) -> bool {
        self.replacing.contains_key(room_id)
    }

    pub(in crate::app) fn replace(
        &mut self,
        upgrades: Arc<dyn UpgradePort>,
        members: Arc<dyn RoomInfoPort>,
        order: Order,
    ) {
        let room_id = order.room_id.clone();
        if self.is_replacing(&room_id) {
            tracing::debug!(%room_id, "the room is already being upgraded");
            return;
        }
        self.replacing.insert(room_id.clone(), Replacing::Asking);
        self.joins.spawn_reporting(&self.events, async move {
            let replaced = async {
                let people = members_of(members.as_ref(), &order).await?;
                let replacement = upgrades
                    .upgrade(&order.room_id, &order.version, &order.spaces)
                    .await
                    .map_err(|failure| refusal(failure, &order.name))?;
                Ok((replacement, people))
            };
            let outcome = replaced.await;
            AppEvent::Upgrade(UpgradeEvent::Replaced(Box::new(Replaced {
                room_id,
                outcome,
            })))
        });
    }

    pub(in crate::app) fn replaced(
        &mut self,
        replaced: Replaced,
        name_of: impl Fn(&RoomId) -> String,
    ) -> Option<UserMessage> {
        let Replaced { room_id, outcome } = replaced;
        let Some(Replacing::Asking) = self.replacing.remove(&room_id) else {
            tracing::debug!(%room_id, "dropping an upgrade nobody is waiting for");
            return None;
        };
        let (upgraded, people) = match outcome {
            Ok(done) => done,
            Err(refusal) => return Some(refusal),
        };
        let UpgradedRoom {
            room_id: new_room,
            added_to,
            not_added_to,
        } = upgraded;
        if !not_added_to.is_empty() {
            let spaces: Vec<String> = not_added_to.iter().map(name_of).collect();
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::about(
                    UserMessageKind::UpgradedRoomNotAdded,
                    &spaces.join(", "),
                )),
            );
        }
        tracing::debug!(%room_id, %new_room, "upgraded the room, waiting for sync to list the new one");
        let awaited = Awaited {
            room_id: new_room,
            listed_in: added_to,
            people,
        };
        self.replacing
            .insert(room_id, Replacing::AwaitingList(awaited));
        None
    }

    pub(in crate::app) fn replacement(
        &mut self,
        membership: &Membership<'_>,
    ) -> Option<Replacement> {
        let from = self
            .replacing
            .iter()
            .find(|(_, stage)| {
                matches!(stage, Replacing::AwaitingList(awaited) if awaited.is_listed(membership))
            })
            .map(|(room_id, _)| room_id.clone())?;
        let Some(Replacing::AwaitingList(awaited)) = self.replacing.remove(&from) else {
            return None;
        };
        Some(Replacement {
            from,
            to: awaited.room_id,
            people: awaited.people,
        })
    }
}
