use std::{fmt, io, result};

use thiserror::Error;

use crate::domain::event_size::Oversize;
use crate::domain::keyring::KeyringTrouble;
use crate::domain::link::InsecureSignInPage;
use crate::domain::timeline::TimelineFocus;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("UI: {0}")]
    Ui(String),

    #[error(transparent)]
    Io(#[from] io::Error),

    #[cfg(feature = "matrix")]
    #[error(transparent)]
    Matrix(#[from] matrix_sdk::Error),

    #[error("keyring: {0}")]
    Keyring(#[from] KeyringTrouble),

    #[error(transparent)]
    Serde(#[from] serde_json::Error),

    #[error("Configuration: {0}")]
    Config(String),

    #[error("authentication failed ({kind}): {detail}")]
    Auth { kind: AuthFailure, detail: String },

    #[error("the attachment is not a viewable image")]
    UnviewableMedia,

    #[error("the message the timeline should open around cannot be loaded")]
    FocusedEventUnavailable,

    #[error("the room has to be opened again at {0:?}")]
    ReopenTimeline(TimelineFocus),

    #[error("the attachment is larger than the {limit} byte upload limit")]
    AttachmentTooLarge { limit: u64 },

    #[error("the event would be {0}")]
    EventTooLarge(Oversize),

    #[error("the homeserver refused the event as too large")]
    EventRefusedAsTooLarge,

    #[error("the room's power levels do not let you send it")]
    SendNotAllowed,

    #[error("an identity alert holds every encrypted send in the room until it is resolved")]
    SendHeld,

    #[error("the person is no longer in your direct chat with them")]
    PartnerLeftChat,

    #[error("the homeserver refused the new password as too weak: {0}")]
    WeakPassword(String),

    #[error("{0}")]
    LoginUnresolved(String),

    #[error("{account}")]
    Explained { account: String, cause: Box<Self> },

    #[error("{0}")]
    Other(String),
}

impl AppError {
    pub fn other(error: impl fmt::Display) -> Self {
        Self::Other(error.to_string())
    }

    pub fn explained(self, account: impl FnOnce(&Self) -> String) -> Self {
        Self::Explained {
            account: account(&self),
            cause: Box::new(self),
        }
    }

    pub fn keyring_trouble(&self) -> Option<&KeyringTrouble> {
        match self {
            Self::Keyring(trouble) => Some(trouble),
            Self::Explained { cause, .. } => cause.keyring_trouble(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    Unreachable,
    InvalidCredentials,
    AccountDeactivated,
    InvalidUsername,
    RateLimited,
    MethodUnsupported,
    IdentityDiverged,
    SessionNotReusable,
    InsecureSignInPage,
    Unknown,
}

impl fmt::Display for AuthFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Unreachable => "unreachable",
            Self::InvalidCredentials => "invalid credentials",
            Self::AccountDeactivated => "account deactivated",
            Self::InvalidUsername => "invalid username",
            Self::RateLimited => "rate limited",
            Self::MethodUnsupported => "method unsupported",
            Self::IdentityDiverged => "local signing key diverged from the published one",
            Self::SessionNotReusable => "the sign-in did not return the device it was asked for",
            Self::InsecureSignInPage => "insecure sign-in page",
            Self::Unknown => "unknown",
        };
        f.write_str(name)
    }
}

impl From<InsecureSignInPage> for AppError {
    fn from(refused: InsecureSignInPage) -> Self {
        Self::Auth {
            kind: AuthFailure::InsecureSignInPage,
            detail: refused.to_string(),
        }
    }
}

impl From<Oversize> for AppError {
    fn from(oversize: Oversize) -> Self {
        Self::EventTooLarge(oversize)
    }
}

pub type Result<T> = result::Result<T, AppError>;
