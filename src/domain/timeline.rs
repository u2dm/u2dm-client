use crate::domain::media::{AudioKind, AudioMeta, AvatarImage, ContentKey, ThumbnailOutcome};
use crate::domain::member_name::isolated;
use crate::domain::message::{Highlight, MessageBody, MessageEdit, TimelineMessage};
use crate::domain::poll::{PollAction, PollDraft};
use crate::domain::settings::{ReceiptVisibility, RowFilter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnreadAnchor {
    pub row: usize,
    pub count: u32,
}

#[derive(Debug, Clone, Copy)]
pub enum FailedSend {
    Retry,
    Discard,
}

#[derive(Debug, Clone, Default)]
pub struct Arrivals {
    pub new_messages: u32,
    pub from_others: bool,
    pub highlights: Vec<Highlight>,
}

impl Arrivals {
    pub fn of<'a>(messages: impl IntoIterator<Item = &'a TimelineMessage>) -> Self {
        let mut arrivals = Self::default();
        for message in messages {
            arrivals.new_messages = arrivals
                .new_messages
                .saturating_add(u32::from(message.counts_as_unread()));
            arrivals.from_others |= !message.is_own;
            arrivals.highlights.extend(message.highlight());
        }
        arrivals
    }

    pub fn is_silent(&self) -> bool {
        self.new_messages == 0 && !self.from_others
    }
}

#[derive(Debug, Clone, strum::IntoStaticStr)]
pub enum TimelinePatch {
    Reset(Vec<TimelineMessage>),
    Append(Vec<TimelineMessage>),
    PushFront(TimelineMessage),
    PushBack(TimelineMessage),
    Insert {
        index: usize,
        message: TimelineMessage,
    },
    Set {
        index: usize,
        message: TimelineMessage,
    },
    Remove {
        index: usize,
    },
    PopFront,
    PopBack,
    Truncate {
        length: usize,
    },
    Clear,
    Batch(Vec<TimelinePatch>),
    Enrich(EnrichmentDelta),
}

#[derive(Debug, Clone)]
pub struct EnrichmentDelta {
    pub unique_id: String,
    pub thumbnail_content: Option<ContentKey>,
    pub fingerprint: u64,
    pub thumbnail: ThumbnailOutcome,
    pub avatar: Option<AvatarImage>,
    pub pronouns: Option<Vec<String>>,
}

impl EnrichmentDelta {
    pub fn is_noop(&self) -> bool {
        matches!(self.thumbnail, ThumbnailOutcome::Unchanged)
            && self.avatar.is_none()
            && self.pronouns.is_none()
    }
}

impl TimelinePatch {
    pub fn label(&self) -> &'static str {
        self.into()
    }

    pub fn is_prepend(&self) -> bool {
        self.adds_at_front() && !self.adds_at_back()
    }

    pub fn rows_put_above(&self) -> usize {
        self.rows_above_after(0)
    }

    fn rows_above_after(&self, above: usize) -> usize {
        match self {
            Self::PushFront(_) => above.saturating_add(1),
            Self::Insert { index, .. } => above.saturating_add(usize::from(*index <= above)),
            Self::Remove { index } => above.saturating_sub(usize::from(*index < above)),
            Self::PopFront => above.saturating_sub(1),
            Self::Truncate { length } => above.min(*length),
            Self::Reset(_) | Self::Clear => 0,
            Self::Batch(patches) => patches
                .iter()
                .fold(above, |above, patch| patch.rows_above_after(above)),
            Self::Append(_)
            | Self::PushBack(_)
            | Self::Set { .. }
            | Self::PopBack
            | Self::Enrich(_) => above,
        }
    }

    pub fn changes_messages(&self) -> bool {
        match self {
            Self::Enrich(_) => false,
            Self::Batch(patches) => patches.iter().any(Self::changes_messages),
            _ => true,
        }
    }

    pub fn opens_room(&self) -> bool {
        self.last_reset().is_some()
    }

    pub fn row_of(&self, event_id: &str) -> Option<usize> {
        self.last_reset()?
            .iter()
            .position(|message| message.event_id.as_deref() == Some(event_id))
    }

    pub fn unread_anchor(&self) -> Option<UnreadAnchor> {
        let (row, run) = self.unread_run()?;
        let unread = run
            .iter()
            .filter(|message| message.counts_as_unread())
            .count();
        Some(UnreadAnchor {
            row,
            count: u32::try_from(unread).unwrap_or(u32::MAX),
        })
    }

    pub fn unread_highlights(&self) -> Vec<Highlight> {
        self.unread_run()
            .map(|(_, run)| run.iter().filter_map(TimelineMessage::highlight).collect())
            .unwrap_or_default()
    }

    fn unread_run(&self) -> Option<(usize, &[TimelineMessage])> {
        let messages = self.last_reset()?;
        let row = messages.iter().position(|m| m.is_first_unread)?;
        Some((row, messages.get(row..)?))
    }

    pub fn shifts_rows(&self) -> bool {
        match self {
            Self::PushFront(_)
            | Self::PopFront
            | Self::Insert { .. }
            | Self::Remove { .. }
            | Self::Truncate { .. } => true,
            Self::Batch(patches) => patches.iter().any(TimelinePatch::shifts_rows),
            _ => false,
        }
    }

    pub fn visit_messages_mut(&mut self, visit: &mut impl FnMut(&mut TimelineMessage)) {
        match self {
            Self::Reset(messages) | Self::Append(messages) => {
                for message in messages {
                    visit(message);
                }
            }
            Self::PushFront(message)
            | Self::PushBack(message)
            | Self::Insert { message, .. }
            | Self::Set { message, .. } => visit(message),
            Self::Batch(patches) => {
                for patch in patches {
                    patch.visit_messages_mut(visit);
                }
            }
            Self::Remove { .. }
            | Self::PopFront
            | Self::PopBack
            | Self::Truncate { .. }
            | Self::Clear
            | Self::Enrich(_) => {}
        }
    }

    fn last_reset(&self) -> Option<&[TimelineMessage]> {
        match self {
            Self::Reset(messages) => Some(messages),
            Self::Batch(patches) => patches.iter().rev().find_map(TimelinePatch::last_reset),
            _ => None,
        }
    }

    fn adds_at_front(&self) -> bool {
        match self {
            Self::PushFront(_) => true,
            Self::Insert { index, .. } => *index == 0,
            Self::Batch(patches) => patches.iter().any(TimelinePatch::adds_at_front),
            _ => false,
        }
    }

    fn adds_at_back(&self) -> bool {
        match self {
            Self::Append(_) | Self::PushBack(_) => true,
            Self::Batch(patches) => patches.iter().any(TimelinePatch::adds_at_back),
            _ => false,
        }
    }
}

#[derive(Debug)]
pub enum TimelineCommand {
    PaginateBackwards,
    PaginateForwards,
    MarkRead(ReceiptVisibility),
    JumpTo(String),
    ToggleReaction {
        event_id: String,
        key: String,
        shortcode: Option<String>,
    },
    VotePoll {
        event_id: String,
        answer_id: String,
    },
    EndPoll {
        event_id: String,
    },
    EditPoll {
        event_id: String,
        draft: PollDraft,
    },
    LocateAudio {
        request: u64,
        lookup: AudioLookup,
    },
    LocateMedia {
        request: u64,
        lookup: MediaLookup,
    },
    LocateSource {
        request: u64,
        event_id: String,
    },
    LocateReaders {
        request: u64,
        event_id: String,
    },
    LoadMedia {
        event_id: String,
    },
    ShowRefused {
        event_id: String,
    },
    RecheckMedia,
    Reclassify(RowFilter),
}

impl TimelineCommand {
    pub fn sends_an_event(&self) -> bool {
        match self {
            Self::ToggleReaction { .. }
            | Self::VotePoll { .. }
            | Self::EndPoll { .. }
            | Self::EditPoll { .. } => true,
            Self::PaginateBackwards
            | Self::PaginateForwards
            | Self::MarkRead(_)
            | Self::JumpTo(_)
            | Self::LocateAudio { .. }
            | Self::LocateMedia { .. }
            | Self::LocateSource { .. }
            | Self::LocateReaders { .. }
            | Self::LoadMedia { .. }
            | Self::ShowRefused { .. }
            | Self::RecheckMedia
            | Self::Reclassify(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioLookup {
    Event(String),
    VoiceAfter(String),
}

impl AudioLookup {
    pub fn anchor(&self) -> &str {
        match self {
            Self::Event(event_id) | Self::VoiceAfter(event_id) => event_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub event_id: String,
    pub sender: String,
    pub profile: String,
    pub meta: AudioMeta,
}

impl AudioTrack {
    fn of(message: TimelineMessage) -> Option<Self> {
        let meta = message.body.audio()?.clone();
        let sender = message.sender_name.shown(&message.sender);
        let profile = message.profile_name().map(isolated).unwrap_or_default();
        Some(Self {
            event_id: message.event_id?,
            sender,
            profile,
            meta,
        })
    }
}

pub fn locate_audio<I>(lookup: &AudioLookup, messages: I) -> Option<AudioTrack>
where
    I: IntoIterator<Item = TimelineMessage>,
{
    let mut from_anchor = messages
        .into_iter()
        .skip_while(|message| message.event_id.as_deref() != Some(lookup.anchor()));
    match lookup {
        AudioLookup::Event(_) => from_anchor.next().and_then(AudioTrack::of),
        AudioLookup::VoiceAfter(_) => from_anchor
            .skip(1)
            .filter_map(AudioTrack::of)
            .find(|track| track.meta.kind == AudioKind::Voice),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaLookup {
    Event(String),
    Before(String),
    After(String),
}

impl MediaLookup {
    pub fn anchor(&self) -> &str {
        match self {
            Self::Event(event_id) | Self::Before(event_id) | Self::After(event_id) => event_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewedKind {
    Photo,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewedMedia {
    pub kind: ViewedKind,
    pub event_id: String,
    pub sender: String,
    pub profile: String,
    pub timestamp: u64,
    pub caption: Option<String>,
    pub filename: Option<String>,
    pub mimetype: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub thumbnail: Option<ContentKey>,
}

impl ViewedMedia {
    fn is_in(message: &TimelineMessage) -> bool {
        message.event_id.is_some()
            && matches!(
                message.body,
                MessageBody::Image { .. } | MessageBody::Video { .. }
            )
    }

    fn of(message: &TimelineMessage) -> Option<Self> {
        let (kind, caption, image) = match &message.body {
            MessageBody::Image { caption, meta } => (ViewedKind::Photo, caption, meta),
            MessageBody::Video { caption, meta } => (ViewedKind::Video, caption, &meta.image),
            _ => return None,
        };
        Some(Self {
            kind,
            event_id: message.event_id.clone()?,
            sender: message.sender_name.shown(&message.sender),
            profile: message.profile_name().map(isolated).unwrap_or_default(),
            timestamp: message.timestamp,
            caption: caption.as_ref().map(|caption| caption.plain.clone()),
            filename: image.filename.clone(),
            mimetype: image.mimetype.clone(),
            width: image.width,
            height: image.height,
            thumbnail: image.thumbnail.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaPlace {
    pub media: ViewedMedia,
    pub earlier: bool,
    pub later: bool,
}

pub fn locate_media<'a, I>(lookup: &MediaLookup, messages: I) -> Option<MediaPlace>
where
    I: IntoIterator<Item = &'a TimelineMessage>,
{
    let rows: Vec<&TimelineMessage> = messages.into_iter().collect();
    let anchor = rows
        .iter()
        .position(|message| message.event_id.as_deref() == Some(lookup.anchor()))?;
    let viewable: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, message)| ViewedMedia::is_in(message))
        .map(|(row, _)| row)
        .collect();
    let found = match lookup {
        MediaLookup::Event(_) => viewable.binary_search(&anchor).ok()?,
        MediaLookup::Before(_) => viewable
            .partition_point(|row| *row < anchor)
            .checked_sub(1)?,
        MediaLookup::After(_) => viewable.partition_point(|row| *row <= anchor),
    };
    let message = viewable.get(found).and_then(|row| rows.get(*row))?;
    Some(MediaPlace {
        media: ViewedMedia::of(message)?,
        earlier: found > 0,
        later: found.saturating_add(1) < viewable.len(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceEncryption {
    Plain,
    Decrypted { details: String },
    Undecryptable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSource {
    pub event_id: String,
    pub json: String,
    pub edit_json: Option<String>,
    pub encryption: SourceEncryption,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageReaders {
    pub message: TimelineMessage,
    pub readers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineFocus {
    ReadPosition,
    Latest,
    FirstUnread(String),
    Event(String),
    Place(RoomPlace),
    Thread { root: String, at: ThreadEntry },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomPlace {
    pub event_id: String,
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadEntry {
    Newest,
    Message(String),
}

impl TimelineFocus {
    pub const fn newest_reply_in(root: String) -> Self {
        Self::Thread {
            root,
            at: ThreadEntry::Newest,
        }
    }

    pub fn is_live(&self) -> bool {
        self.center().is_none()
    }

    pub fn center(&self) -> Option<&str> {
        match self {
            Self::ReadPosition
            | Self::Latest
            | Self::Place(RoomPlace { live: true, .. })
            | Self::Thread { .. } => None,
            Self::FirstUnread(event_id)
            | Self::Event(event_id)
            | Self::Place(RoomPlace {
                event_id,
                live: false,
            }) => Some(event_id),
        }
    }

    pub fn target(&self) -> Option<&str> {
        match self {
            Self::Event(event_id)
            | Self::Thread {
                at: ThreadEntry::Message(event_id),
                ..
            } => Some(event_id),
            Self::ReadPosition
            | Self::Latest
            | Self::FirstUnread(_)
            | Self::Place(_)
            | Self::Thread {
                at: ThreadEntry::Newest,
                ..
            } => None,
        }
    }

    pub fn place(&self) -> Option<&str> {
        match self {
            Self::Place(place) => Some(&place.event_id),
            _ => None,
        }
    }

    pub fn thread_root(&self) -> Option<&str> {
        match self {
            Self::Thread { root, .. } => Some(root),
            _ => None,
        }
    }

    pub fn once_caught_up(&self) -> Self {
        match self {
            Self::Latest | Self::FirstUnread(_) => Self::Latest,
            Self::ReadPosition | Self::Event(_) | Self::Place(_) | Self::Thread { .. } => {
                Self::ReadPosition
            }
        }
    }

    pub fn to_open_anew(&self) -> Self {
        match self {
            Self::ReadPosition | Self::Latest | Self::Place(RoomPlace { live: true, .. }) => {
                Self::ReadPosition
            }
            Self::FirstUnread(_) | Self::Event(_) | Self::Place(RoomPlace { live: false, .. }) => {
                self.clone()
            }
            Self::Thread { root, .. } => Self::newest_reply_in(root.clone()),
        }
    }
}

pub enum TimelineAdvance {
    Anchored {
        count: u32,
        highlights: Vec<Highlight>,
    },
    UnreadUnresolved,
    Arrived {
        arrivals: Arrivals,
        opens_room: bool,
    },
    Focused,
}

#[derive(Debug, Clone, Copy)]
pub enum PaginationDirection {
    Backwards,
    Forwards,
}

#[derive(Debug, Clone, Copy)]
pub enum PaginationOutcome {
    Completed { hit_end: bool },
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TimelineStatus {
    #[default]
    None,
    Loading,
    LoadingUnread,
    LoadingFocus,
    Ready,
    Outdated,
    Failed {
        retryable: bool,
    },
    Disconnected,
}

impl TimelineStatus {
    pub fn opening(focus: &TimelineFocus) -> Self {
        match focus {
            TimelineFocus::ReadPosition
            | TimelineFocus::Latest
            | TimelineFocus::Place(_)
            | TimelineFocus::Thread {
                at: ThreadEntry::Newest,
                ..
            } => Self::Loading,
            TimelineFocus::FirstUnread(_) => Self::LoadingUnread,
            TimelineFocus::Event(_)
            | TimelineFocus::Thread {
                at: ThreadEntry::Message(_),
                ..
            } => Self::LoadingFocus,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OlderHistory {
    #[default]
    Unknown,
    Available,
    Loading,
    Failed,
    Ended,
}

#[derive(Debug, Clone, Default)]
pub struct PaginationState {
    pub older_history: OlderHistory,
    pub forwards_loading: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    UpToDate,
    Outdated,
}

#[derive(Debug, Clone)]
pub enum TimelineUpdate {
    Patch {
        patch: Box<TimelinePatch>,
        arrivals: Arrivals,
    },
    ResolvingUnread,
    UnreadUnresolved,
    Freshness(Freshness),
    Pagination {
        direction: PaginationDirection,
        outcome: PaginationOutcome,
    },
    JumpOutcome {
        event_id: String,
        target: JumpTarget,
    },
    AudioLocated {
        request: u64,
        track: Option<Box<AudioTrack>>,
    },
    MediaLocated {
        request: u64,
        place: Option<Box<MediaPlace>>,
    },
    SourceLocated {
        request: u64,
        source: Option<Box<EventSource>>,
    },
    ReadersLocated {
        request: u64,
        readers: Option<Box<MessageReaders>>,
    },
    PollSendFailed(PollAction),
    SendHeld,
    EditUnsaved(MessageEdit),
    DeleteFailed,
    ShowRefusedFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpTarget {
    Row(usize),
    NotRenderable,
    NotLoaded,
}

impl TimelineUpdate {
    pub fn patch(patch: TimelinePatch) -> Self {
        Self::Patch {
            patch: Box::new(patch),
            arrivals: Arrivals::default(),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Patch { patch, .. } => patch.label(),
            Self::ResolvingUnread => "ResolvingUnread",
            Self::UnreadUnresolved => "UnreadUnresolved",
            Self::Freshness(_) => "Freshness",
            Self::Pagination { .. } => "Pagination",
            Self::JumpOutcome { .. } => "JumpOutcome",
            Self::AudioLocated { .. } => "AudioLocated",
            Self::MediaLocated { .. } => "MediaLocated",
            Self::SourceLocated { .. } => "SourceLocated",
            Self::ReadersLocated { .. } => "ReadersLocated",
            Self::PollSendFailed(_) => "PollSendFailed",
            Self::SendHeld => "SendHeld",
            Self::EditUnsaved(_) => "EditUnsaved",
            Self::DeleteFailed => "DeleteFailed",
            Self::ShowRefusedFailed => "ShowRefusedFailed",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollMode {
    #[default]
    FollowLive,
    PreserveAnchor,
}
