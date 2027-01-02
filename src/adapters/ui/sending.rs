use std::ptr;

use super::rows::NO_ROW;
use super::session::with_session;
use crate::adapters::draft_size::RoomFacts;
use crate::adapters::markdown::RoomMentions;
use crate::commands::view::SendingProfilesView;
use crate::domain::event_size::{Encryption, EventIds};
use crate::domain::message::MessagePermissions;
use crate::domain::profile_book::{Choice, ProfileShelf};
use crate::domain::thread::Conversation;
use crate::util::saturating_i32;

pub struct SendingRoom {
    conversation: Conversation,
    encryption: Encryption,
    event_ids: EventIds,
    room_mentions: RoomMentions,
}

pub fn follow_conversation(
    conversation: Conversation,
    encrypted: bool,
    event_ids: EventIds,
    messages: MessagePermissions,
) {
    with_session(|session| {
        session.sending = Some(SendingRoom {
            conversation,
            encryption: Encryption::when(encrypted),
            event_ids,
            room_mentions: RoomMentions::when(messages.notify_room),
        });
    });
}

pub struct SendingContext {
    conversation: Option<Conversation>,
    sender: String,
    device_id: String,
    encryption: Encryption,
    event_ids: EventIds,
    room_mentions: RoomMentions,
    alert_raised: bool,
    shelf: Option<ProfileShelf>,
}

impl SendingContext {
    pub fn of(conversation: &Conversation) -> Self {
        Self::matching(Some(conversation))
    }

    pub fn selected() -> Self {
        Self::matching(None)
    }

    fn matching(conversation: Option<&Conversation>) -> Self {
        with_session(|session| {
            let lifecycle = session.snapshot.as_ref().map(|view| &view.lifecycle);
            let alert_raised = session
                .snapshot
                .as_ref()
                .is_some_and(|view| view.identity_alert.alert.is_some());
            let room = session
                .sending
                .as_ref()
                .filter(|room| conversation.is_none_or(|sought| *sought == room.conversation));
            let shelf = session
                .snapshot
                .as_ref()
                .map(|view| &view.sending_profiles)
                .filter(|sending| {
                    conversation.is_none_or(|sought| shelves_room(sending, &sought.room_id))
                })
                .and_then(|sending| sending.shelf.clone());
            Self {
                conversation: conversation
                    .or_else(|| room.map(|room| &room.conversation))
                    .cloned(),
                sender: lifecycle
                    .map(|view| view.user_id.clone())
                    .unwrap_or_default(),
                device_id: lifecycle
                    .map(|view| view.device_id.clone())
                    .unwrap_or_default(),
                encryption: room.map_or(Encryption::Megolm, |room| room.encryption),
                event_ids: room.map_or(EventIds::WithDomain, |room| room.event_ids),
                room_mentions: room.map_or(RoomMentions::Allowed, |room| room.room_mentions),
                alert_raised,
                shelf,
            }
        })
    }

    pub fn choice<'a>(&'a self, typed: &'a str) -> Choice<'a> {
        match &self.shelf {
            Some(shelved) => shelved.choose(typed),
            None => Choice {
                profile: None,
                text: typed,
            },
        }
    }

    pub fn held_by_alert(&self) -> bool {
        self.alert_raised && self.encryption == Encryption::Megolm
    }

    pub fn facts(&self) -> RoomFacts<'_> {
        let conversation = self.conversation.as_ref();
        RoomFacts {
            room_id: conversation.map_or("", |conversation| conversation.room_id.as_ref()),
            thread: conversation.and_then(|conversation| conversation.thread.as_deref()),
            sender: &self.sender,
            device_id: &self.device_id,
            encryption: self.encryption,
            event_ids: self.event_ids,
            room_mentions: self.room_mentions,
        }
    }
}

pub fn sending_as(room_id: &str, typed: &str) -> i32 {
    with_session(|session| {
        let sending = &session.snapshot.as_ref()?.sending_profiles;
        let shelf = sending
            .shelf
            .as_ref()
            .filter(|_| shelves_room(sending, room_id))?;
        let chosen = shelf.choose(typed).profile?;
        shelf
            .profiles()
            .position(|profile| ptr::eq(profile, chosen))
    })
    .map_or(NO_ROW, saturating_i32)
}

fn shelves_room(sending: &SendingProfilesView, room_id: &str) -> bool {
    sending
        .room_id
        .as_ref()
        .is_some_and(|shelved| shelved.as_ref() == room_id)
}
