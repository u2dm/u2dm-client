#[derive(Debug, Clone)]
pub struct VerificationEmoji {
    pub symbol: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationPeer {
    OwnSessions,
    OwnSession { device_id: String, name: String },
    Person(String),
}

#[derive(Debug, Clone)]
pub enum VerificationEvent {
    Requested {
        from: VerificationPeer,
    },
    RequestSent {
        to: VerificationPeer,
    },
    Refused {
        sender: String,
        refusal: VerificationRefusal,
    },
    Emojis(Vec<VerificationEmoji>),
    Confirming,
    Done,
    DoneSessionOnly,
    Cancelled(VerificationCancellation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationRefusal {
    CannotSign,
    NoIdentity,
    IdentityUnknown,
}

#[derive(Debug, Clone)]
pub enum VerificationCancellation {
    TimedOut,
    AcceptFailed,
    Declined,
    Withdrawn,
    Mismatch,
    AcceptedElsewhere,
    Remote,
    Failed,
}
