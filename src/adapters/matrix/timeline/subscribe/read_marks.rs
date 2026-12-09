use std::cmp::Reverse;

use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::{SyncOrStrippedState, TimelineEvent};
use matrix_sdk::ruma::events::fully_read::FullyReadEventContent;
use matrix_sdk::ruma::events::receipt::{ReceiptThread, ReceiptType};
use matrix_sdk::ruma::events::room::member::{
    MembershipChange, RoomMemberEventContent, SyncRoomMemberEvent,
};
use matrix_sdk::ruma::events::{
    AnySyncMessageLikeEvent, AnySyncStateEvent, AnySyncTimelineEvent, SyncStateEvent,
};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{OwnedEventId, OwnedUserId, UserId};
use matrix_sdk::serde_helpers::extract_relation;

pub(super) struct ReadMarks {
    own_user_id: OwnedUserId,
    newest_first: Vec<OwnedEventId>,
}

impl ReadMarks {
    pub(super) async fn of(room: &Room) -> Self {
        let own_user_id = room.own_user_id().to_owned();
        let receipts = read_receipts(room, &own_user_id).await;
        let mut newest_first: Vec<OwnedEventId> = Vec::new();
        for mark in receipts.into_iter().chain(fully_read_marker(room).await) {
            if !newest_first.contains(&mark) {
                newest_first.push(mark);
            }
        }
        if newest_first.is_empty() {
            newest_first.extend(own_join(room, &own_user_id).await);
        }
        Self {
            own_user_id,
            newest_first,
        }
    }

    pub(super) fn newest_first(&self) -> &[OwnedEventId] {
        &self.newest_first
    }

    pub(super) fn cover(&self, event: &TimelineEvent) -> bool {
        self.is_marked(event) || (self.is_own(event) && is_message_or_join(event.raw()))
    }

    fn is_marked(&self, event: &TimelineEvent) -> bool {
        event
            .event_id()
            .is_some_and(|event_id| self.newest_first.iter().any(|mark| mark == event_id))
    }

    fn is_own(&self, event: &TimelineEvent) -> bool {
        event
            .sender()
            .is_some_and(|sender| sender == self.own_user_id)
    }
}

async fn read_receipts(room: &Room, own_user_id: &UserId) -> Vec<OwnedEventId> {
    let mut receipts = Vec::new();
    for kind in [ReceiptType::Read, ReceiptType::ReadPrivate] {
        for thread in [ReceiptThread::Unthreaded, ReceiptThread::Main] {
            match room
                .load_user_receipt(kind.clone(), &thread, own_user_id)
                .await
            {
                Ok(receipt) => receipts.extend(receipt),
                Err(e) => tracing::debug!(?kind, "your read receipt could not be read: {e}"),
            }
        }
    }
    receipts.sort_by_key(|(_, receipt)| Reverse(receipt.ts));
    receipts.into_iter().map(|(event_id, _)| event_id).collect()
}

async fn fully_read_marker(room: &Room) -> Option<OwnedEventId> {
    match room.account_data_static::<FullyReadEventContent>().await {
        Ok(Some(raw)) => raw.deserialize().ok().map(|event| event.content.event_id),
        Ok(None) => None,
        Err(e) => {
            tracing::debug!("the fully-read marker could not be read: {e}");
            None
        }
    }
}

async fn own_join(room: &Room, own_user_id: &UserId) -> Option<OwnedEventId> {
    let membership = room
        .get_state_event_static_for_key::<RoomMemberEventContent, _>(own_user_id)
        .await;
    match membership {
        Ok(Some(raw)) => match raw.deserialize().ok()? {
            SyncOrStrippedState::Sync(event) => joins(&event).then(|| event.event_id().to_owned()),
            SyncOrStrippedState::Stripped(_) => None,
        },
        Ok(None) => None,
        Err(e) => {
            tracing::debug!("your membership could not be read: {e}");
            None
        }
    }
}

fn is_message_or_join(raw: &Raw<AnySyncTimelineEvent>) -> bool {
    match &raw.deserialize() {
        Ok(AnySyncTimelineEvent::State(AnySyncStateEvent::RoomMember(member))) => joins(member),
        Ok(
            AnySyncTimelineEvent::State(_)
            | AnySyncTimelineEvent::MessageLike(
                AnySyncMessageLikeEvent::Reaction(_) | AnySyncMessageLikeEvent::RoomRedaction(_),
            ),
        ) => false,
        Ok(AnySyncTimelineEvent::MessageLike(_)) | Err(_) => extract_relation(raw).is_none(),
    }
}

fn joins(member: &SyncRoomMemberEvent) -> bool {
    let SyncStateEvent::Original(event) = member else {
        return false;
    };
    matches!(
        event.membership_change(),
        MembershipChange::Joined | MembershipChange::InvitationAccepted
    )
}
