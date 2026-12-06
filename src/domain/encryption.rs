use crate::domain::identity::SessionAlert;
use crate::domain::uia::AuthChallenge;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SessionTrust {
    #[default]
    Unknown,
    NoIdentity,
    Unverified,
    Verified,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Recovery {
    #[default]
    Unknown,
    Off,
    On,
    Incomplete,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KeyStorage {
    #[default]
    Allowed,
    TurnedOff,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountEncryption {
    pub trust: SessionTrust,
    pub verified_sessions: bool,
    pub recovery: Recovery,
    pub key_storage: KeyStorage,
}

impl AccountEncryption {
    pub fn recovery_unlocks(self) -> bool {
        matches!(self.recovery, Recovery::On | Recovery::Incomplete)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IdentitySetup {
    #[default]
    Running,
    Settled,
    NeedsAuthentication,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityOutcome {
    Ready,
    NeedsAuthentication(Box<AuthChallenge>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Checking,
    SetupRefused,
    SetupFailed,
    Unverified,
    Verified,
}

impl Standing {
    pub fn of(trust: SessionTrust, setup: IdentitySetup) -> Self {
        match (trust, setup) {
            (SessionTrust::Verified, _) => Self::Verified,
            (SessionTrust::Unverified, _) => Self::Unverified,
            (SessionTrust::NoIdentity, IdentitySetup::NeedsAuthentication) => Self::SetupRefused,
            (SessionTrust::NoIdentity, IdentitySetup::Failed) => Self::SetupFailed,
            (SessionTrust::NoIdentity, IdentitySetup::Running | IdentitySetup::Settled)
            | (SessionTrust::Unknown, _) => Self::Checking,
        }
    }

    pub fn alert(self) -> Option<SessionAlert> {
        match self {
            Self::Unverified => Some(SessionAlert::Unverified),
            Self::SetupRefused | Self::SetupFailed => Some(SessionAlert::NotSetUp),
            Self::Checking | Self::Verified => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Attention {
    #[default]
    None,
    Session,
    SetUpRecovery,
    EnterRecoveryKey,
}

impl Attention {
    pub fn of(standing: Standing, recovery: Recovery, key_storage: KeyStorage) -> Self {
        match standing {
            Standing::Unverified | Standing::SetupRefused | Standing::SetupFailed => Self::Session,
            Standing::Checking => Self::None,
            Standing::Verified => Self::of_recovery(recovery, key_storage),
        }
    }

    fn of_recovery(recovery: Recovery, key_storage: KeyStorage) -> Self {
        match (recovery, key_storage) {
            (Recovery::Incomplete, _) => Self::EnterRecoveryKey,
            (Recovery::Off, KeyStorage::Allowed) => Self::SetUpRecovery,
            (Recovery::Off, KeyStorage::TurnedOff) | (Recovery::On | Recovery::Unknown, _) => {
                Self::None
            }
        }
    }
}

redacted! {
    #[derive(Clone, PartialEq, Eq)]
    pub struct RecoveryKey(String) => "RecoveryKey([REDACTED])";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAttempt {
    Unlocked,
    UnlockedWithoutBackup,
    WrongKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoverySetup {
    Created(RecoveryKey),
    BackupInTheWay,
}

redacted! {
    #[derive(Clone, PartialEq, Eq)]
    pub struct KeyPassphrase(String) => "KeyPassphrase([REDACTED])";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyImport {
    Imported { imported: usize, total: usize },
    WrongPassphrase,
    NotAKeyFile,
}
