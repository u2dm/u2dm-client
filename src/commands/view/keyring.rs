use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::domain::keyring::{KeyringService, KeyringStatus, WhyClosed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyringState {
    #[default]
    Unchecked,
    Open,
    Locked,
    AccessNeeded,
    Missing,
    NoDefault,
    NothingShared,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyringReminder {
    #[default]
    None,
    Icon,
    IconAndNotice,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct KeyringView {
    pub status: KeyringStatus,
    pub tells_status: bool,
    pub kept_by: Option<KeyringService>,
    pub asking: bool,
    pub unsaved: bool,
    pub reminder: KeyringReminder,
}

impl KeyringView {
    pub fn state(&self) -> KeyringState {
        let closed = match &self.status {
            KeyringStatus::Unchecked => return KeyringState::Unchecked,
            KeyringStatus::Open(_) => return KeyringState::Open,
            KeyringStatus::Closed(closed) => closed,
        };
        match closed.why {
            WhyClosed::Locked => KeyringState::Locked,
            WhyClosed::AccessNeeded => KeyringState::AccessNeeded,
            WhyClosed::Missing => KeyringState::Missing,
            WhyClosed::NoDefault if closed.can_be_asked() => KeyringState::NoDefault,
            WhyClosed::NoDefault => KeyringState::NothingShared,
            WhyClosed::Unreadable(_) => KeyringState::Unreadable,
        }
    }

    pub fn keeper_name(&self) -> String {
        let keeper = self.status.keeper();
        let service = keeper.and_then(|keeper| keeper.service);
        match (service, keeper.and_then(|keeper| keeper.keyring.as_deref())) {
            (Some(service), Some(keyring)) => format!("{name} ({keyring})", name = service.name()),
            (None, Some(keyring)) => keyring.to_owned(),
            (_, None) => self
                .kept_by
                .or(service)
                .map_or_else(String::new, |kept| kept.name().to_owned()),
        }
    }

    pub fn manager(&self) -> Option<&str> {
        self.status.keeper()?.manager.as_deref()
    }

    pub fn can_be_asked(&self) -> bool {
        match &self.status {
            KeyringStatus::Closed(closed) => closed.can_be_asked(),
            KeyringStatus::Open(_) | KeyringStatus::Unchecked => false,
        }
    }

    pub fn prompts(&self) -> bool {
        self.asking && self.can_be_asked()
    }

    pub fn notice(&self) -> UserMessage {
        let KeyringStatus::Closed(closed) = &self.status else {
            return UserMessage::default();
        };
        match (&closed.why, self.kept_by) {
            (WhyClosed::Missing, Some(keeper)) => {
                UserMessage::about(UserMessageKind::KeyringNotRunning, &keeper.name())
            }
            _ => UserMessage::from(closed),
        }
    }
}
