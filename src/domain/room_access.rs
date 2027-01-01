use crate::domain::room::RoomId;
use crate::domain::room_state::HistoryVisibility;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum JoinRule {
    Public,
    Restricted {
        allowed: Vec<RoomId>,
    },
    KnockRestricted {
        allowed: Vec<RoomId>,
    },
    Knock,
    #[default]
    Invite,
    Private,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinPolicy {
    Invited,
    Spaces,
    Anyone,
    Asking,
    Other,
}

impl JoinRule {
    pub const fn policy(&self) -> JoinPolicy {
        match self {
            Self::Invite => JoinPolicy::Invited,
            Self::Restricted { .. } | Self::KnockRestricted { .. } => JoinPolicy::Spaces,
            Self::Public => JoinPolicy::Anyone,
            Self::Knock => JoinPolicy::Asking,
            Self::Private | Self::Unsupported => JoinPolicy::Other,
        }
    }

    pub fn admitted(&self) -> &[RoomId] {
        match self {
            Self::Restricted { allowed } | Self::KnockRestricted { allowed } => allowed,
            Self::Public | Self::Knock | Self::Invite | Self::Private | Self::Unsupported => &[],
        }
    }

    pub fn admitting(&self, allowed: Vec<RoomId>) -> Self {
        match self {
            Self::KnockRestricted { .. } => Self::KnockRestricted { allowed },
            _ => Self::Restricted { allowed },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomVersion {
    pub id: String,
    pub admits_spaces: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HistoryReaders {
    Anyone,
    #[default]
    Members,
    SinceInvited,
    SinceJoined,
}

impl HistoryReaders {
    pub fn offered(self, encrypted: bool) -> bool {
        !encrypted || self != Self::Anyone
    }
}

impl From<HistoryVisibility> for HistoryReaders {
    fn from(visibility: HistoryVisibility) -> Self {
        match visibility {
            HistoryVisibility::WorldReadable => Self::Anyone,
            HistoryVisibility::Shared | HistoryVisibility::Unknown => Self::Members,
            HistoryVisibility::Invited => Self::SinceInvited,
            HistoryVisibility::Joined => Self::SinceJoined,
        }
    }
}
