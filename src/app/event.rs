mod call;
mod keyring;
mod people;
mod rooms;
mod security;
mod session;
mod settings;

use std::path::PathBuf;

pub(super) use self::call::{CallEvent, RingDeadline};
pub(super) use self::keyring::KeyringEvent;
pub(super) use self::people::{
    InvitePeopleEvent, MentionsEvent, PresenceEvent, ReadersEvent, UserInfoEvent,
};
pub(super) use self::rooms::{
    CreationSettled, DepartureEvent, MessageActionEvent, OutsiderEvent, PacksEvent, PreviewEvent,
    RoleEvent, RoomActionEvent, RoomBannerEvent, RoomEditEvent, RoomInfoEvent, SpaceIndexEvent,
    UpgradeEvent,
};
pub(super) use self::security::{AccountEvent, EncryptionEvent, IdentityEvent};
pub(super) use self::session::SessionEvent;
pub(super) use self::settings::{RuleSlot, SettingsEvent};
use super::invites::Answer;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::domain::event_size::Oversize;
use crate::domain::media::{MediaResult, PickedAttachment};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessageEdit, PinnedMessage};
use crate::domain::push::PushNotice;
use crate::domain::room::RoomId;
use crate::domain::thread::{Conversation, ThreadSummaries};
use crate::domain::timeline::{
    AudioTrack, EventSource, MediaPlace, MessageReaders, PaginationDirection, PaginationOutcome,
    TimelineAdvance, TimelineFocus,
};
use crate::domain::verification::VerificationEvent;
use crate::error::AppError;
use crate::ports::background::{BackgroundGrant, BackgroundRefusal};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionOutcome {
    Done,
    Failed,
}

impl ActionOutcome {
    pub(super) fn of<T>(result: Result<T, AppError>, on_failure: impl FnOnce(&AppError)) -> Self {
        match result {
            Ok(_) => Self::Done,
            Err(e) => {
                on_failure(&e);
                Self::Failed
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum EndReason {
    UserLogout,
    Expired,
    Deactivated,
}

pub(super) struct AttachmentPicked {
    pub(super) pick: u64,
    pub(super) conversation: Conversation,
    pub(super) outcome: Result<PickedAttachment, UserMessage>,
}

pub(super) enum AppEvent {
    Session(SessionEvent),
    Keyring(KeyringEvent),
    Timeline(TimelineEvent),
    SpaceOrderWriteFailed {
        op: u64,
        spaces: Vec<String>,
        error: String,
    },
    VerificationFlow {
        session: u64,
        event: VerificationEvent,
    },
    VerificationActionFailed {
        session: u64,
        failure: UserMessageKind,
    },
    AttachmentPicked(Box<AttachmentPicked>),
    AttachmentSettled {
        submission: u64,
        failure: Option<UserMessage>,
    },
    AudioFetched {
        request: u64,
        outcome: Result<PathBuf, UserMessageKind>,
    },
    ViewerFetched {
        request: u64,
        outcome: MediaResult<PathBuf>,
    },
    ImageCopied {
        request: i32,
        outcome: ActionOutcome,
    },
    SubmissionSettled {
        submission: i32,
        enqueue: Enqueue,
    },
    EditUnsaved {
        conversation: Conversation,
        edit: MessageEdit,
    },
    PinnedChanged {
        watch: u64,
        messages: Vec<PinnedMessage>,
    },
    ThreadsChanged {
        watch: u64,
        summaries: ThreadSummaries,
    },
    TypistsChanged {
        watch: u64,
        typists: Vec<NamedUser>,
    },
    Presence(PresenceEvent),
    Call(CallEvent),
    Notified {
        session: u64,
        notice: Box<PushNotice>,
    },
    SpaceIndex(SpaceIndexEvent),
    InviteAnswered {
        room_id: RoomId,
        name: String,
        answer: Answer,
        outcome: ActionOutcome,
    },
    Departure(DepartureEvent),
    Upgrade(UpgradeEvent),
    Preview(PreviewEvent),
    RoomCreation(CreationSettled),
    InvitePeople(InvitePeopleEvent),
    RoomInfo(RoomInfoEvent),
    RoomBanner(RoomBannerEvent),
    RoomEdit(RoomEditEvent),
    Role(RoleEvent),
    Outsider(OutsiderEvent),
    RoomAction(RoomActionEvent),
    MessageAction(MessageActionEvent),
    UserInfo(UserInfoEvent),
    Readers(ReadersEvent),
    Mentions(MentionsEvent),
    Packs(PacksEvent),
    Identity(IdentityEvent),
    Encryption(EncryptionEvent),
    Account(AccountEvent),
    Settings(SettingsEvent),
    BackgroundAnswered {
        start_at_login: bool,
        answer: Result<BackgroundGrant, BackgroundRefusal>,
    },
    RoomLogGrew,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Enqueue {
    Accepted,
    Refused,
    Oversized(Oversize),
}

impl AppEvent {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Session(event) => event.label(),
            Self::Keyring(event) => event.label(),
            Self::Timeline(event) => event.label(),
            Self::SpaceOrderWriteFailed { .. } => "SpaceOrderWriteFailed",
            Self::VerificationFlow { .. } => "VerificationFlow",
            Self::VerificationActionFailed { .. } => "VerificationActionFailed",
            Self::AttachmentPicked(_) => "AttachmentPicked",
            Self::AttachmentSettled { .. } => "AttachmentSettled",
            Self::AudioFetched { .. } => "AudioFetched",
            Self::ViewerFetched { .. } => "ViewerFetched",
            Self::ImageCopied { .. } => "ImageCopied",
            Self::SubmissionSettled { .. } => "SubmissionSettled",
            Self::EditUnsaved { .. } => "EditUnsaved",
            Self::PinnedChanged { .. } => "PinnedChanged",
            Self::ThreadsChanged { .. } => "ThreadsChanged",
            Self::TypistsChanged { .. } => "TypistsChanged",
            Self::Presence(event) => event.label(),
            Self::Call(event) => event.label(),
            Self::Notified { .. } => "Notified",
            Self::SpaceIndex(event) => event.label(),
            Self::InviteAnswered { .. } => "InviteAnswered",
            Self::Departure(event) => event.label(),
            Self::Upgrade(event) => event.label(),
            Self::Preview(event) => event.label(),
            Self::RoomCreation(_) => "RoomCreationSettled",
            Self::InvitePeople(event) => event.label(),
            Self::RoomInfo(event) => event.label(),
            Self::RoomBanner(event) => event.label(),
            Self::RoomEdit(event) => event.label(),
            Self::Role(event) => event.label(),
            Self::Outsider(event) => event.label(),
            Self::RoomAction(event) => event.label(),
            Self::MessageAction(event) => event.label(),
            Self::UserInfo(event) => event.label(),
            Self::Readers(event) => event.label(),
            Self::Mentions(event) => event.label(),
            Self::Packs(event) => event.label(),
            Self::Identity(event) => event.label(),
            Self::Encryption(event) => event.label(),
            Self::Account(event) => event.label(),
            Self::Settings(event) => event.label(),
            Self::BackgroundAnswered { .. } => "BackgroundAnswered",
            Self::RoomLogGrew => "RoomLogGrew",
        }
    }
}

pub(super) enum TimelineEvent {
    Advanced {
        room_id: RoomId,
        generation: i32,
        advance: TimelineAdvance,
    },
    PaginationCompleted {
        room_id: RoomId,
        generation: i32,
        direction: PaginationDirection,
        outcome: PaginationOutcome,
    },
    Refocus {
        room_id: RoomId,
        generation: i32,
        focus: TimelineFocus,
    },
    AudioLocated {
        room_id: RoomId,
        generation: i32,
        request: u64,
        track: Option<Box<AudioTrack>>,
    },
    MediaLocated {
        room_id: RoomId,
        generation: i32,
        request: u64,
        place: Option<Box<MediaPlace>>,
    },
    Changed {
        room_id: RoomId,
        generation: i32,
    },
    SourceLocated {
        room_id: RoomId,
        generation: i32,
        request: u64,
        source: Option<Box<EventSource>>,
    },
    ReadersLocated {
        room_id: RoomId,
        generation: i32,
        request: u64,
        readers: Option<Box<MessageReaders>>,
    },
    Unshowable {
        room_id: RoomId,
        event_id: String,
    },
}

impl TimelineEvent {
    fn label(&self) -> &'static str {
        match self {
            Self::Advanced { .. } => "TimelineAdvanced",
            Self::PaginationCompleted { .. } => "TimelinePaginationCompleted",
            Self::Refocus { .. } => "RefocusTimeline",
            Self::AudioLocated { .. } => "AudioLocated",
            Self::MediaLocated { .. } => "MediaLocated",
            Self::Changed { .. } => "TimelineChanged",
            Self::SourceLocated { .. } => "SourceLocated",
            Self::ReadersLocated { .. } => "ReadersLocated",
            Self::Unshowable { .. } => "UnshowableEvent",
        }
    }
}
