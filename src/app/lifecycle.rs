use crate::commands::ui::UiCommand;
use crate::domain::keyring::KeyringStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionStart {
    SignedIn,
    Restored,
    Resumed,
}

impl SessionStart {
    pub(super) const fn begins_saved(self) -> bool {
        match self {
            Self::SignedIn | Self::Restored => true,
            Self::Resumed => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RestoreTrigger {
    Start,
    Retry,
    KeyringChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyringWait {
    ForSession,
    ForLogin,
}

impl KeyringWait {
    pub(super) const fn is_over(self, keyring: &KeyringStatus) -> bool {
        match (keyring, self) {
            (KeyringStatus::Open(_), _) => true,
            (KeyringStatus::Closed(closed), Self::ForLogin) => closed.waits_for_unlock(),
            (KeyringStatus::Closed(_), Self::ForSession) | (KeyringStatus::Unchecked, _) => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AppPhase {
    Starting,
    Restoring,
    AwaitingKeyring(KeyringWait),
    RestorePaused,
    Blocked,
    LoggedOut,
    Authenticating,
    CancellingAuth,
    Syncing,
    SoftLoggedOut,
    Reauthenticating,
    CancellingReauth,
    LoggingOut,
    CleaningUp,
}

impl AppPhase {
    pub(super) const fn runs_unattended(self) -> bool {
        match self {
            Self::Starting
            | Self::Restoring
            | Self::AwaitingKeyring(KeyringWait::ForSession)
            | Self::Syncing => true,
            Self::AwaitingKeyring(KeyringWait::ForLogin)
            | Self::RestorePaused
            | Self::Blocked
            | Self::LoggedOut
            | Self::Authenticating
            | Self::CancellingAuth
            | Self::SoftLoggedOut
            | Self::Reauthenticating
            | Self::CancellingReauth
            | Self::LoggingOut
            | Self::CleaningUp => false,
        }
    }
}

pub(super) enum Settled {
    Awaited,
    Cancelled,
}

pub(super) struct Lifecycle {
    phase: AppPhase,
    attempt: u64,
    session: u64,
}

impl Lifecycle {
    pub(super) fn new() -> Self {
        Self {
            phase: AppPhase::Starting,
            attempt: 0,
            session: 0,
        }
    }

    pub(super) fn phase(&self) -> AppPhase {
        self.phase
    }

    pub(super) fn block(&mut self) {
        self.phase = AppPhase::Blocked;
    }

    pub(super) fn is_restoring(&self) -> bool {
        self.phase == AppPhase::Restoring
    }

    pub(super) fn begin_restore(&mut self) -> RestoreTrigger {
        let trigger = match self.phase {
            AppPhase::Starting => RestoreTrigger::Start,
            AppPhase::AwaitingKeyring(_) => RestoreTrigger::KeyringChange,
            _ => RestoreTrigger::Retry,
        };
        self.phase = AppPhase::Restoring;
        trigger
    }

    pub(super) fn pause_restore(&mut self) -> bool {
        self.stop_restoring(AppPhase::RestorePaused)
    }

    pub(super) fn await_keyring(&mut self, wait: KeyringWait) -> bool {
        self.stop_restoring(AppPhase::AwaitingKeyring(wait))
    }

    pub(super) fn awaited_keyring(&self) -> Option<KeyringWait> {
        match self.phase {
            AppPhase::AwaitingKeyring(wait) => Some(wait),
            _ => None,
        }
    }

    fn stop_restoring(&mut self, next: AppPhase) -> bool {
        if self.phase == AppPhase::Restoring {
            self.phase = next;
            true
        } else {
            false
        }
    }

    pub(super) fn begin_auth(&mut self) -> u64 {
        self.attempt = self.attempt.saturating_add(1);
        self.phase = AppPhase::Authenticating;
        self.attempt
    }

    pub(super) fn begin_reauth(&mut self) -> Option<u64> {
        if self.phase != AppPhase::SoftLoggedOut {
            return None;
        }
        self.attempt = self.attempt.saturating_add(1);
        self.phase = AppPhase::Reauthenticating;
        Some(self.attempt)
    }

    fn idle_after_auth(phase: AppPhase) -> Option<(AppPhase, Settled)> {
        match phase {
            AppPhase::Authenticating => Some((AppPhase::LoggedOut, Settled::Awaited)),
            AppPhase::CancellingAuth => Some((AppPhase::LoggedOut, Settled::Cancelled)),
            AppPhase::Reauthenticating => Some((AppPhase::SoftLoggedOut, Settled::Awaited)),
            AppPhase::CancellingReauth => Some((AppPhase::SoftLoggedOut, Settled::Cancelled)),
            _ => None,
        }
    }

    pub(super) fn settle_auth(&mut self, attempt: u64) -> Option<Settled> {
        let (idle, settled) =
            Self::idle_after_auth(self.phase).filter(|_| self.attempt == attempt)?;
        self.phase = idle;
        Some(settled)
    }

    pub(super) fn awaits(&self, attempt: u64) -> bool {
        self.attempt == attempt
            && matches!(
                self.phase,
                AppPhase::Authenticating | AppPhase::Reauthenticating
            )
    }

    pub(super) fn runs(&self, session: u64) -> bool {
        self.phase == AppPhase::Syncing && self.session == session
    }

    pub(super) fn cancel_auth(&mut self) -> bool {
        let cancelling = match self.phase {
            AppPhase::Authenticating => AppPhase::CancellingAuth,
            AppPhase::Reauthenticating => AppPhase::CancellingReauth,
            _ => return false,
        };
        self.phase = cancelling;
        true
    }

    pub(super) fn promote_to_syncing(&mut self, attempt: u64) -> Option<u64> {
        if self.phase == AppPhase::Authenticating && self.attempt == attempt {
            Some(self.start_session())
        } else {
            None
        }
    }

    fn start_session(&mut self) -> u64 {
        self.phase = AppPhase::Syncing;
        self.session = self.session.saturating_add(1);
        self.session
    }

    pub(super) fn suspend(&mut self) -> bool {
        if self.phase != AppPhase::Syncing {
            return false;
        }
        self.phase = AppPhase::SoftLoggedOut;
        true
    }

    pub(super) fn resume_syncing(&mut self, attempt: u64) -> Option<u64> {
        if self.phase == AppPhase::Reauthenticating && self.attempt == attempt {
            Some(self.start_session())
        } else {
            None
        }
    }

    pub(super) fn restore_succeeded(&mut self) -> Option<u64> {
        if self.phase == AppPhase::Restoring {
            Some(self.start_session())
        } else {
            None
        }
    }

    pub(super) fn restore_failed(&mut self) -> bool {
        self.stop_restoring(AppPhase::LoggedOut)
    }

    pub(super) fn begin_logout(&mut self) -> Option<u64> {
        if matches!(self.phase, AppPhase::Syncing | AppPhase::SoftLoggedOut) {
            self.phase = AppPhase::LoggingOut;
            Some(self.session)
        } else {
            None
        }
    }

    pub(super) fn ends(&self, session: u64) -> bool {
        matches!(self.phase, AppPhase::LoggingOut | AppPhase::CleaningUp) && self.session == session
    }

    pub(super) fn begin_cleanup(&mut self, session: u64) -> bool {
        if self.phase == AppPhase::LoggingOut && self.session == session {
            self.phase = AppPhase::CleaningUp;
            true
        } else {
            false
        }
    }

    pub(super) fn finish_logout(&mut self, session: u64) -> bool {
        if self.ends(session) {
            self.phase = AppPhase::LoggedOut;
            true
        } else {
            false
        }
    }
}

#[allow(clippy::too_many_lines)]
pub(super) fn command_allowed(phase: AppPhase, cmd: &UiCommand) -> bool {
    match cmd {
        UiCommand::WindowOpened | UiCommand::Quit => true,
        UiCommand::OpenExternalLink(_) => phase != AppPhase::Blocked,
        UiCommand::RestoreQuietly => phase == AppPhase::Starting,
        UiCommand::RestoreSession => matches!(phase, AppPhase::Starting | AppPhase::RestorePaused),
        UiCommand::OpenKeyring | UiCommand::OpenKeyringManager => {
            matches!(phase, AppPhase::AwaitingKeyring(_) | AppPhase::Syncing)
        }
        UiCommand::CheckServer(_)
        | UiCommand::LoginPassword(_)
        | UiCommand::LoginOAuth
        | UiCommand::BackToHomeserver => phase == AppPhase::LoggedOut,
        UiCommand::ReauthPassword(_) | UiCommand::ReauthOAuth => phase == AppPhase::SoftLoggedOut,
        UiCommand::CancelSignIn => {
            matches!(phase, AppPhase::Authenticating | AppPhase::Reauthenticating)
        }
        UiCommand::Logout => matches!(phase, AppPhase::Syncing | AppPhase::SoftLoggedOut),
        UiCommand::SelectSpace(_)
        | UiCommand::SelectDirect
        | UiCommand::MoveSpace { .. }
        | UiCommand::SelectRoom(_)
        | UiCommand::RevealRoom(_)
        | UiCommand::OpenNotification(_)
        | UiCommand::FilterRooms(_)
        | UiCommand::FoldInvites
        | UiCommand::UnfoldInvites
        | UiCommand::OpenSpace(_)
        | UiCommand::OpenParentSpace
        | UiCommand::OpenSpaceIndex
        | UiCommand::CloseSpaceIndex
        | UiCommand::PageSpaceIndex
        | UiCommand::RetrySpaceIndex
        | UiCommand::JoinSpaceChild(_)
        | UiCommand::OpenSpaceChild(_)
        | UiCommand::OpenInvite(_)
        | UiCommand::CloseInvite
        | UiCommand::AcceptInvite(_)
        | UiCommand::DeclineInvite(_)
        | UiCommand::Departure(_)
        | UiCommand::JoinSuccessor(_)
        | UiCommand::JoinPredecessor(_)
        | UiCommand::OpenRoomLink(_)
        | UiCommand::OpenRoomFinder
        | UiCommand::FindRoom(_)
        | UiCommand::JoinPreviewedRoom(_)
        | UiCommand::RetryRoomPreview
        | UiCommand::CloseRoomPreview
        | UiCommand::OpenCreateRoom
        | UiCommand::OpenCreateSpace
        | UiCommand::CloseCreateRoom
        | UiCommand::CreateRoom(_)
        | UiCommand::OpenInvitePeople(_)
        | UiCommand::CloseInvitePeople
        | UiCommand::SearchPeople(_)
        | UiCommand::RetryPeopleSearch
        | UiCommand::PickInvitee(_)
        | UiCommand::UnpickInvitee(_)
        | UiCommand::SendInvites(_)
        | UiCommand::OpenRoomInfo(_)
        | UiCommand::CloseRoomInfo
        | UiCommand::ShowRoomInfoPane
        | UiCommand::HideRoomInfoPane
        | UiCommand::PageRoomMembers
        | UiCommand::RetryRoomMembers
        | UiCommand::FilterRoomMembers(_)
        | UiCommand::SetRoomNotify { .. }
        | UiCommand::LeaveRoom(_)
        | UiCommand::RoomEdit(_)
        | UiCommand::Role(_)
        | UiCommand::Outsider(_)
        | UiCommand::OpenRoomMenu(_)
        | UiCommand::CloseRoomMenu
        | UiCommand::MarkRoomRead(_)
        | UiCommand::CopyRoomLink(_)
        | UiCommand::OpenRoomLog(_)
        | UiCommand::CloseRoomLog
        | UiCommand::OpenUserInfo(_)
        | UiCommand::OpenMemberInfo { .. }
        | UiCommand::CloseUserInfo
        | UiCommand::RetryUserInfo
        | UiCommand::ChooseProfileBanner
        | UiCommand::RemoveProfileBanner
        | UiCommand::MessageUser(_)
        | UiCommand::VerifyUser(_)
        | UiCommand::IgnoreUser(_)
        | UiCommand::UnignoreUser(_)
        | UiCommand::KickUser { .. }
        | UiCommand::BanUser { .. }
        | UiCommand::UnbanUser(_)
        | UiCommand::AcceptIdentity(_)
        | UiCommand::WithdrawVerification(_)
        | UiCommand::AcknowledgeIdentityReset
        | UiCommand::OpenEncryption
        | UiCommand::CloseEncryption
        | UiCommand::ShowEncryptionOverview
        | UiCommand::EnterRecoveryKey
        | UiCommand::UseRecoveryKey(_)
        | UiCommand::VerifyWithOtherSession
        | UiCommand::SetUpRecovery
        | UiCommand::ChangeRecoveryKey
        | UiCommand::RetryEncryptionSetup
        | UiCommand::Keys(_)
        | UiCommand::Account(_)
        | UiCommand::Settings(_)
        | UiCommand::Auth(_)
        | UiCommand::ConfirmLogout
        | UiCommand::CancelLogout
        | UiCommand::SendMessage { .. }
        | UiCommand::ReplyFromNotification { .. }
        | UiCommand::SendAs { .. }
        | UiCommand::EditMessage { .. }
        | UiCommand::SuggestMentions { .. }
        | UiCommand::EndMentions
        | UiCommand::DismissUnsent { .. }
        | UiCommand::PickAttachment { .. }
        | UiCommand::SendAttachment { .. }
        | UiCommand::CancelAttachment
        | UiCommand::SendSticker { .. }
        | UiCommand::SendPoll { .. }
        | UiCommand::PaginateBackwards { .. }
        | UiCommand::PaginateForwards { .. }
        | UiCommand::JumpToLatest { .. }
        | UiCommand::JumpToEvent { .. }
        | UiCommand::OpenNextMention
        | UiCommand::MentionSeen { .. }
        | UiCommand::OpenPinned { .. }
        | UiCommand::PreviousPinned { .. }
        | UiCommand::NextPinned { .. }
        | UiCommand::CopyMessageLink { .. }
        | UiCommand::OpenEventSource { .. }
        | UiCommand::CloseEventSource
        | UiCommand::OpenReaders { .. }
        | UiCommand::CloseReaders
        | UiCommand::PageReaders
        | UiCommand::PinMessage { .. }
        | UiCommand::UnpinMessage { .. }
        | UiCommand::DeleteMessage { .. }
        | UiCommand::ToggleReaction { .. }
        | UiCommand::ReactWithEmote { .. }
        | UiCommand::SetPackGlobal { .. }
        | UiCommand::VotePoll { .. }
        | UiCommand::EndPoll { .. }
        | UiCommand::EditPoll { .. }
        | UiCommand::RetrySend { .. }
        | UiCommand::DiscardSend { .. }
        | UiCommand::RetryTimeline
        | UiCommand::AcceptVerification
        | UiCommand::RejectVerification
        | UiCommand::ConfirmVerification
        | UiCommand::DismissVerification
        | UiCommand::OpenMedia { .. }
        | UiCommand::LoadMedia { .. }
        | UiCommand::ShowRefused { .. }
        | UiCommand::OpenViewer { .. }
        | UiCommand::ViewPicture { .. }
        | UiCommand::CloseViewer
        | UiCommand::ViewEarlier
        | UiCommand::ViewLater
        | UiCommand::CopyViewed
        | UiCommand::SaveViewed
        | UiCommand::OpenViewedExternally
        | UiCommand::ShowViewedInChat
        | UiCommand::PlayAudio { .. }
        | UiCommand::CloseAudio
        | UiCommand::AudioEnded { .. }
        | UiCommand::OpenLink { .. }
        | UiCommand::SaveFile { .. }
        | UiCommand::Call(_)
        | UiCommand::DismissToast
        | UiCommand::SkipIdentityConfirmation => phase == AppPhase::Syncing,
    }
}
