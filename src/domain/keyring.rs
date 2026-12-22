use std::fmt;

use thiserror::Error;

const UNNAMED: &str = "the keyring";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringService {
    KdeWallet,
    GnomeKeyring,
    KeePassXc,
}

impl KeyringService {
    pub const fn name(self) -> &'static str {
        match self {
            Self::KdeWallet => "KDE Wallet",
            Self::GnomeKeyring => "GNOME Keyring",
            Self::KeePassXc => "KeePassXC",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keeper {
    pub service: Option<KeyringService>,
    pub keyring: Option<String>,
    pub manager: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum KeyringStatus {
    #[default]
    Unchecked,
    Open(Keeper),
    Closed(ClosedKeyring),
}

impl KeyringStatus {
    pub const fn is_open(&self) -> bool {
        matches!(self, Self::Open(_))
    }

    pub const fn keeper(&self) -> Option<&Keeper> {
        match self {
            Self::Unchecked => None,
            Self::Open(keeper) => Some(keeper),
            Self::Closed(closed) => Some(&closed.keeper),
        }
    }

    pub const fn keeper_mut(&mut self) -> Option<&mut Keeper> {
        match self {
            Self::Unchecked => None,
            Self::Open(keeper) => Some(keeper),
            Self::Closed(closed) => Some(&mut closed.keeper),
        }
    }

    pub fn service(&self) -> Option<KeyringService> {
        self.keeper()?.service
    }
}

impl fmt::Display for KeyringStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unchecked => f.write_str("the keyring has not been read yet"),
            Self::Open(keeper) => {
                let name = keeper.service.map_or(UNNAMED, KeyringService::name);
                write!(f, "{name} is unlocked")
            }
            Self::Closed(closed) => closed.fmt(f),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyClosed {
    Locked,
    AccessNeeded,
    Missing,
    NoDefault,
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub struct ClosedKeyring {
    pub why: WhyClosed,
    pub keeper: Keeper,
}

impl ClosedKeyring {
    pub const fn waits_for_unlock(&self) -> bool {
        matches!(self.why, WhyClosed::Locked | WhyClosed::AccessNeeded)
    }

    pub fn can_be_asked(&self) -> bool {
        match self.why {
            WhyClosed::Locked | WhyClosed::AccessNeeded => true,
            WhyClosed::NoDefault => self.keeper.service != Some(KeyringService::KeePassXc),
            WhyClosed::Missing | WhyClosed::Unreadable(_) => false,
        }
    }
}

impl fmt::Display for ClosedKeyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.keeper.service.map_or(UNNAMED, KeyringService::name);
        match &self.why {
            WhyClosed::Locked => write!(f, "{name} is locked"),
            WhyClosed::AccessNeeded => write!(f, "{name} has not allowed access to an entry"),
            WhyClosed::Missing => f.write_str("no keyring is running"),
            WhyClosed::NoDefault => write!(f, "{name} has no default keyring"),
            WhyClosed::Unreadable(reason) => write!(f, "{name} did not answer: {reason}"),
        }
    }
}

#[derive(Debug, Error)]
pub enum KeyringTrouble {
    #[error(transparent)]
    Closed(#[from] ClosedKeyring),
    #[error("{0}")]
    Failed(String),
}
