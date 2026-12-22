#[derive(Clone, Copy)]
pub(in crate::app) enum KeyringEvent {
    StatusChanged,
    Answered,
    Overdue,
}

impl KeyringEvent {
    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            Self::StatusChanged => "KeyringStatusChanged",
            Self::Answered => "KeyringAnswered",
            Self::Overdue => "KeyringOverdue",
        }
    }
}
