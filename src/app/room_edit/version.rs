use std::sync::Arc;

use super::{Form, ListedRoom, RoomEdit};
use crate::app::event::{AppEvent, RoomEditEvent};
use crate::commands::messages::UserMessage;
use crate::commands::view::{RoomUpgrade, VersionForm};
use crate::domain::room::{Room, RoomId};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::RoomSettings;
use crate::domain::room_upgrade::VersionUpgrade;
use crate::ports::matrix::UpgradePort;

#[derive(PartialEq, Eq)]
pub(super) enum DefaultVersion {
    Unread,
    Unreadable,
    Read(String),
}

impl DefaultVersion {
    fn read(&self) -> Option<&str> {
        match self {
            Self::Read(version) => Some(version),
            Self::Unread | Self::Unreadable => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Replacement {
    None,
    Underway,
    Known,
}

impl Replacement {
    pub(super) const fn of(room: &Room) -> Self {
        if room.successor.is_some() {
            Self::Known
        } else {
            Self::None
        }
    }
}

impl ListedRoom {
    pub(in crate::app) fn or_upgrading(self, upgrading: bool) -> Self {
        Self {
            replacement: if upgrading {
                Replacement::Underway
            } else {
                self.replacement
            },
            ..self
        }
    }
}

impl Form {
    pub(super) fn version(&self, settings: &RoomSettings, default: &DefaultVersion) -> VersionForm {
        let upgrade = match self.listed.replacement {
            Replacement::Underway => RoomUpgrade::Upgrading,
            Replacement::Known => RoomUpgrade::Replaced,
            Replacement::None => self.upgrade_to(&settings.version.id, default),
        };
        VersionForm {
            default: default.read().map(str::to_owned),
            upgrade,
        }
    }

    fn upgrade_to(&self, present: &str, default: &DefaultVersion) -> RoomUpgrade {
        if *default == DefaultVersion::Unreadable {
            return RoomUpgrade::Unchecked;
        }
        let newer = default
            .read()
            .filter(|_| self.listed.kind == RoomKind::Room)
            .and_then(|default| VersionUpgrade::between(present, default));
        match newer {
            None => RoomUpgrade::NoneNewer,
            Some(upgrade) if self.listed.roles.present.may_upgrade() => {
                RoomUpgrade::Offered(upgrade)
            }
            Some(_) => RoomUpgrade::NotYours,
        }
    }
}

impl RoomEdit {
    pub(super) fn read_default_version(&mut self, port: Arc<dyn UpgradePort>) {
        self.watching.spawn_reporting(&self.events, async move {
            let version = port
                .default_version()
                .await
                .inspect_err(|e| {
                    tracing::warn!("could not read the homeserver's default room version: {e}");
                })
                .ok();
            AppEvent::RoomEdit(RoomEditEvent::DefaultVersionRead(version))
        });
    }

    pub(in crate::app) fn default_version_read(&mut self, version: Option<String>) {
        let read = version.map_or(DefaultVersion::Unreadable, DefaultVersion::Read);
        if self.default_version != read {
            self.default_version = read;
            self.publish();
        }
    }

    pub(in crate::app) fn begin_upgrade(&mut self, room_id: &RoomId) -> Option<(String, String)> {
        let form = self.form.as_mut().filter(|form| form.room_id == *room_id)?;
        let settings = form.settings.as_ref()?;
        let RoomUpgrade::Offered(upgrade) = form.version(settings, &self.default_version).upgrade
        else {
            return None;
        };
        form.page_error = UserMessage::default();
        Some((upgrade.version, form.listed.name.clone()))
    }
}
