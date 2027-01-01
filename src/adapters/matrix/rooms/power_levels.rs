use std::fmt::Display;

use matrix_sdk::Room;
use matrix_sdk::ruma::UserId;
use matrix_sdk::ruma::events::MessageLikeEventType;
use matrix_sdk::ruma::events::room::power_levels::{RoomPowerLevels, RoomPowerLevelsSource};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::state_writes::present_content;
use crate::adapters::matrix::permissions::{MESSAGE_TYPES, state_types};
use crate::domain::room_edit::RoomSetting;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::error::{AppError, Result};

const USERS: &str = "users";
const USERS_DEFAULT: &str = "users_default";
const EVENTS: &str = "events";
const EVENTS_DEFAULT: &str = "events_default";
const NOTIFICATIONS: &str = "notifications";
const ROOM_NOTIFICATION: &str = "room";
const REDACT: &str = "redact";
const INVITE: &str = "invite";
const KICK: &str = "kick";
const BAN: &str = "ban";
const LEVEL_BY_DEFAULT: i64 = 0;
const KEPT_WHEN_MESSAGES_ARE_RESTRICTED: [MessageLikeEventType; 2] = [
    MessageLikeEventType::Reaction,
    MessageLikeEventType::RoomRedaction,
];

fn unparsable() -> AppError {
    AppError::Other("the room's power levels do not parse".to_owned())
}

fn parsed(level: &Value) -> Result<i64> {
    level
        .as_i64()
        .or_else(|| level.as_str()?.trim().parse().ok())
        .ok_or_else(unparsable)
}

fn levels_without_an_event(room: &Room) -> Map<String, Value> {
    let rules = room.clone_info().room_version_rules_or_default();
    let levels = RoomPowerLevels::new(
        RoomPowerLevelsSource::None,
        &rules.authorization,
        room.creators().into_iter().flatten(),
    );
    Map::from_iter([(USERS.to_owned(), json!(levels.users))])
}

enum Place {
    Field(&'static str),
    Entry(&'static str, String),
}

impl Place {
    fn of_event(kind: &impl Display) -> Self {
        Self::Entry(EVENTS, kind.to_string())
    }
}

#[derive(Serialize)]
#[serde(transparent)]
pub(super) struct PowerLevelsContent(Map<String, Value>);

impl PowerLevelsContent {
    pub(super) async fn of(room: &Room) -> Result<Self> {
        let present = present_content(room, RoomSetting::Roles).await?;
        Ok(Self(
            present.unwrap_or_else(|| levels_without_an_event(room)),
        ))
    }

    pub(super) fn give(&mut self, user: &UserId, role: GivenRole) -> Result<()> {
        let unlisted_people_are_members =
            self.default_level(USERS_DEFAULT)? == GivenRole::Member.level();
        let users = self.entries(USERS)?;
        if role == GivenRole::Member && unlisted_people_are_members {
            users.remove(user.as_str());
        } else {
            users.insert(user.to_string(), Value::from(role.level()));
        }
        Ok(())
    }

    pub(super) fn require(&mut self, permission: Permission, level: i64) -> Result<()> {
        if permission == Permission::SendMessages {
            self.keep_what_follows_messages(level)?;
        }
        for place in self.places_of(permission, level)? {
            self.set(place, level)?;
        }
        Ok(())
    }

    fn keep_what_follows_messages(&mut self, level: i64) -> Result<()> {
        let present = self.default_level(EVENTS_DEFAULT)?;
        if level <= present {
            return Ok(());
        }
        let events = self.entries(EVENTS)?;
        for kind in KEPT_WHEN_MESSAGES_ARE_RESTRICTED {
            events
                .entry(kind.to_string())
                .or_insert_with(|| Value::from(present));
        }
        Ok(())
    }

    fn places_of(&self, permission: Permission, level: i64) -> Result<Vec<Place>> {
        let places = match permission {
            Permission::SendMessages => MESSAGE_TYPES
                .iter()
                .filter(|kind| self.event_level(kind).is_some())
                .map(Place::of_event)
                .chain([Place::Field(EVENTS_DEFAULT)])
                .collect(),
            Permission::React => vec![Place::of_event(&MessageLikeEventType::Reaction)],
            Permission::DeleteMessages => {
                let redaction = MessageLikeEventType::RoomRedaction;
                let to_redact = match self.event_level(&redaction) {
                    Some(named) => parsed(named)?,
                    None => self.default_level(EVENTS_DEFAULT)?,
                };
                let out_of_reach = (to_redact > level).then(|| Place::of_event(&redaction));
                out_of_reach
                    .into_iter()
                    .chain([Place::Field(REDACT)])
                    .collect()
            }
            Permission::NotifyEveryone => {
                vec![Place::Entry(NOTIFICATIONS, ROOM_NOTIFICATION.to_owned())]
            }
            Permission::Invite => vec![Place::Field(INVITE)],
            Permission::Remove => vec![Place::Field(KICK)],
            Permission::Ban => vec![Place::Field(BAN)],
            Permission::PinMessages
            | Permission::JoinCalls
            | Permission::AddRooms
            | Permission::ChangeDetails
            | Permission::ChangeAddresses
            | Permission::ChangeAccess
            | Permission::ChangeHistory
            | Permission::TurnOnEncryption
            | Permission::ChangeRoles
            | Permission::Upgrade => state_types(permission)
                .iter()
                .map(Place::of_event)
                .collect(),
        };
        Ok(places)
    }

    fn set(&mut self, place: Place, level: i64) -> Result<()> {
        match place {
            Place::Field(field) => self.0.insert(field.to_owned(), Value::from(level)),
            Place::Entry(field, key) => self.entries(field)?.insert(key, Value::from(level)),
        };
        Ok(())
    }

    fn default_level(&self, field: &str) -> Result<i64> {
        self.0.get(field).map_or(Ok(LEVEL_BY_DEFAULT), parsed)
    }

    fn event_level(&self, kind: &impl Display) -> Option<&Value> {
        self.0.get(EVENTS)?.get(kind.to_string())
    }

    fn entries(&mut self, field: &str) -> Result<&mut Map<String, Value>> {
        self.0
            .entry(field)
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(unparsable)
    }
}
