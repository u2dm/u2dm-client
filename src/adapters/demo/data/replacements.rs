use std::collections::HashSet;
use std::sync::Arc;

use super::own_user;
use super::spaces::DEMO_VIA;
use crate::domain::message::{MessagePreviewKind, RichText, ServiceEvent};
use crate::domain::room::{Room, RoomId, UnreadMentions};
use crate::domain::room_access::RoomVersion;
use crate::domain::room_roles::RoomRoles;
use crate::domain::room_upgrade::VersionUpgrade;
use crate::domain::user_info::UserId;
use crate::util::unix_now_ms;

#[derive(Clone)]
pub struct Replacement {
    pub room: Room,
}

impl Replacement {
    pub fn of(old: &Room, room_id: &RoomId, present: &RoomVersion, version: &str) -> Self {
        let upgrade = VersionUpgrade::between(&present.id, version);
        let mut roles = RoomRoles::clone(&old.roles);
        if upgrade.is_some_and(|upgrade| upgrade.makes_you_the_only_owner) {
            let you = UserId::new(own_user());
            roles.levels.remove(&you);
            roles.owners = HashSet::from([you]);
        }
        Self {
            room: Room {
                id: room_id.clone(),
                roles: Arc::new(roles),
                call: None,
                member_count: 1,
                notifies_besides_mentions: false,
                mentions: UnreadMentions::default(),
                has_activity: false,
                last_activity_ts: unix_now_ms(),
                last_message_sender: None,
                last_message_profile: None,
                last_message_kind: MessagePreviewKind::None,
                last_message_body: RichText::default(),
                last_message_service: Some(ServiceEvent::UpgradedRoomCreated),
                last_message_is_own: true,
                last_message_edited: false,
                successor: None,
                predecessor: Some(old.id.clone()),
                ..old.clone()
            },
        }
    }

    pub fn replaces(&self, room_id: &str) -> bool {
        self.room
            .predecessor
            .as_ref()
            .is_some_and(|old| old.as_ref() == room_id)
    }
}

pub fn upgraded_room_id(serial: u64) -> String {
    format!("!upgraded-{serial}:{DEMO_VIA}")
}

pub fn room_version(version: &str) -> RoomVersion {
    RoomVersion {
        id: version.to_owned(),
        admits_spaces: true,
        admits_requests: true,
        admits_requests_beside_spaces: true,
    }
}
