use u2dm_probe::view::timeline::{
    AttachmentDto, ImageCopyDto, LatestReplyDto, LinkDto, NotificationDto, NowPlayingDto, PackDto,
    PacksDto, PaginationDto, PinnedDto, PinnedMessageDto, SourceDto, ThreadDto, ThreadsDto,
    UnseenMentionsDto, UnsentDto, ViewerDto,
};

use crate::adapters::demo::probe::names;
use crate::adapters::ui::ViewedMark;
use crate::commands::ui::Draft;
use crate::commands::view::{
    AttachmentView, AudioView, CopiedLink, ImageCopyView, NotificationsView, PackView,
    PaginationView, PinnedView, SourceState, ThreadsView, TrackFile, UnseenMentionsView,
    UnsentMessage, ViewedItem, ViewerFile, ViewerView,
};
use crate::domain::event_size::Oversize;
use crate::domain::image_pack::{ImagePack, ImageUsage, PackOrigin, PackTitle};
use crate::domain::media::MediaFailure;
use crate::domain::member_name::NamedUser;
use crate::domain::message::{EditKind, PinnedMessage};
use crate::domain::push::{NoticeButton, NoticeContent};
use crate::domain::thread::{LatestReply, ThreadSummary};
use crate::domain::timeline::{MediaPlace, OlderHistory, SourceEncryption};

pub(super) fn notifications(source: &NotificationsView) -> Vec<NotificationDto> {
    source
        .shown
        .iter()
        .map(|shown| {
            let notice = &shown.notice;
            let (kind, sender, profile) = match &notice.content {
                NoticeContent::Message {
                    sender, profile, ..
                } => ("message", sender.as_ref(), profile.clone()),
                NoticeContent::HiddenMessage => ("hidden-message", None, None),
                NoticeContent::Service { actor, .. } => ("service", Some(actor), None),
                NoticeContent::Invite { inviter } => ("invite", inviter.as_ref(), None),
                NoticeContent::ReplyNotSent => ("reply-not-sent", None, None),
            };
            NotificationDto {
                serial: shown.serial,
                room_id: notice.room_id.to_string(),
                room_name: notice.room_name.clone(),
                kind: kind.to_owned(),
                sender: sender.map(NamedUser::shown),
                profile,
                highlight: notice.tweaks.highlight,
                sound: notice.tweaks.sound,
                buttons: shown
                    .offer
                    .buttons
                    .iter()
                    .map(|button| button_name(*button).to_owned())
                    .collect(),
                reply: shown.offer.reply,
            }
        })
        .collect()
}

const fn button_name(button: NoticeButton) -> &'static str {
    match button {
        NoticeButton::MarkRead => "mark_read",
        NoticeButton::AcceptInvite => "accept_invite",
        NoticeButton::DeclineInvite => "decline_invite",
        NoticeButton::JoinCall { .. } => "join_call",
        NoticeButton::OpenKeyring => "open_keyring",
    }
}

pub(super) fn link(source: &CopiedLink) -> LinkDto {
    LinkDto {
        serial: source.serial,
        url: source.url.clone(),
    }
}

pub(super) fn event_source(state: &SourceState) -> SourceDto {
    let status = names::source_status(state);
    match state {
        SourceState::Closed => SourceDto {
            status: status.to_owned(),
            event_id: None,
            encryption: None,
            json: None,
            edit_json: None,
            encryption_json: None,
        },
        SourceState::Locating { event_id } | SourceState::Unavailable { event_id } => SourceDto {
            status: status.to_owned(),
            event_id: Some(event_id.clone()),
            encryption: None,
            json: None,
            edit_json: None,
            encryption_json: None,
        },
        SourceState::Ready(source) => SourceDto {
            status: status.to_owned(),
            event_id: Some(source.event_id.clone()),
            encryption: Some(names::source_encryption(&source.encryption).to_owned()),
            json: Some(source.json.clone()),
            edit_json: source.edit_json.clone(),
            encryption_json: match &source.encryption {
                SourceEncryption::Decrypted { details } => Some(details.clone()),
                SourceEncryption::Plain | SourceEncryption::Undecryptable => None,
            },
        },
    }
}

pub(super) fn pagination(source: PaginationView) -> PaginationDto {
    PaginationDto {
        generation: source.generation,
        backwards_loading: source.older_history == OlderHistory::Loading,
        older_history: older_history(source.older_history).to_owned(),
        forwards_loading: source.forwards_loading,
        new_messages: source.new_messages,
    }
}

fn older_history(source: OlderHistory) -> &'static str {
    match source {
        OlderHistory::Unknown => "unknown",
        OlderHistory::Available => "available",
        OlderHistory::Loading => "loading",
        OlderHistory::Failed => "failed",
        OlderHistory::Ended => "ended",
    }
}

fn pinned_message(source: &PinnedMessage) -> PinnedMessageDto {
    PinnedMessageDto {
        event_id: source.event_id.clone(),
        kind: names::preview_kind(source.kind).to_owned(),
        body: source.body.plain.clone(),
    }
}

pub(super) fn pinned(source: &PinnedView) -> PinnedDto {
    PinnedDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        shown: source.shown,
        messages: source.messages.iter().map(pinned_message).collect(),
        pinned_ids: source.pinned_ids.iter().cloned().collect(),
    }
}

fn latest_reply(source: &LatestReply) -> LatestReplyDto {
    LatestReplyDto {
        event_id: source.event_id.clone(),
        sender: source.sender.shown(),
        is_own: source.is_own,
        kind: names::preview_kind(source.kind).to_owned(),
        body: source.body.plain.clone(),
    }
}

fn thread(root: &str, source: &ThreadSummary) -> ThreadDto {
    ThreadDto {
        root: root.to_owned(),
        replies: source.replies,
        latest: source.latest.as_ref().map(latest_reply),
    }
}

pub(super) fn threads(source: &ThreadsView) -> ThreadsDto {
    ThreadsDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        threads: source
            .summaries
            .iter()
            .map(|(root, summary)| thread(root, summary))
            .collect(),
    }
}

pub(super) fn unseen_mentions(source: &UnseenMentionsView) -> UnseenMentionsDto {
    UnseenMentionsDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        event_ids: source.event_ids.iter().cloned().collect(),
    }
}

fn pack(source: &ImagePack) -> PackDto {
    let (title, untitled) = match &source.title {
        PackTitle::Named(name) => (name.clone(), false),
        PackTitle::Personal => (String::new(), true),
    };
    let origin = match source.origin {
        PackOrigin::Personal => "personal",
        PackOrigin::Room => "room",
        PackOrigin::Global => "global",
    };
    let shortcodes = |offered: fn(ImageUsage) -> bool| {
        source
            .images
            .iter()
            .filter(|image| offered(image.usage))
            .map(|image| image.shortcode.clone())
            .collect()
    };
    PackDto {
        id: source.id.to_string(),
        title,
        untitled,
        origin: origin.to_owned(),
        shortcodes: shortcodes(|_| true),
        stickers: shortcodes(ImageUsage::offers_sticker),
    }
}

pub(super) fn image_packs(source: &PackView) -> PacksDto {
    PacksDto {
        generation: source.generation,
        ready_images: source.ready_images,
        room_encrypted: source.room_encrypted,
        loading: source.loading,
        packs: source.packs.iter().map(pack).collect(),
    }
}

pub(super) fn attachment(source: &AttachmentView) -> AttachmentDto {
    AttachmentDto {
        visible: source.visible,
        filename: source.filename.clone(),
        mimetype: source.mimetype.clone(),
        size: source.size,
        width: source.width,
        height: source.height,
        kind: names::attachment_kind(source.kind).to_owned(),
        duration_ms: source.duration.map(|value| value.as_millis()),
        has_preview: source.preview_path.is_some(),
        sending: source.sending,
        error: names::user_message_kind(source.error).to_owned(),
        error_detail: source.error_detail.clone(),
    }
}

pub(super) fn viewer(source: &ViewerView) -> ViewerDto {
    let shown = ViewerDto {
        kind: names::viewed_mark(ViewedMark::of(&source.item)).to_owned(),
        file: viewer_file(&source.file).to_owned(),
        ..ViewerDto::default()
    };
    match &source.item {
        ViewedItem::Locating { event_id } => ViewerDto {
            event_id: event_id.clone(),
            ..shown
        },
        ViewedItem::Message(MediaPlace {
            media,
            earlier,
            later,
        }) => ViewerDto {
            event_id: media.event_id.clone(),
            title: media.sender.clone(),
            caption: media.caption.clone().unwrap_or_default(),
            earlier: *earlier,
            later: *later,
            ..shown
        },
        ViewedItem::Picture(picture) => ViewerDto {
            mxc: picture.mxc.clone(),
            title: picture.name.clone(),
            ..shown
        },
    }
}

const fn viewer_file(file: &ViewerFile) -> &'static str {
    match file {
        ViewerFile::Fetching => "fetching",
        ViewerFile::Ready(_) => "ready",
        ViewerFile::PlaysElsewhere => "plays-elsewhere",
        ViewerFile::Failed(MediaFailure::NoSource) => "no-source",
        ViewerFile::Failed(MediaFailure::Download) => "download",
        ViewerFile::Failed(MediaFailure::TooLarge) => "too-large",
        ViewerFile::Failed(MediaFailure::Storage) => "storage",
        ViewerFile::Failed(MediaFailure::Unreadable) => "unreadable",
    }
}

pub(super) const fn image_copy(source: ImageCopyView) -> ImageCopyDto {
    ImageCopyDto {
        under_way: source.under_way,
        copied: source.copied,
    }
}

pub(super) fn unsent(source: &UnsentMessage) -> UnsentDto {
    let (reply_to, edits, caption) = match &source.draft {
        Draft::Message(message) => (
            message.reply.as_ref().map(|reply| reply.event_id.clone()),
            None,
            false,
        ),
        Draft::Edit(edit) => (
            None,
            edit.target
                .event_id()
                .or_else(|| edit.target.local_id())
                .map(str::to_owned),
            edit.kind == EditKind::Caption,
        ),
    };
    UnsentDto {
        submission: source.submission,
        room_id: source.conversation.room_id.to_string(),
        thread: source.conversation.thread.clone(),
        body: source.draft.body().to_owned(),
        reply_to,
        edits,
        caption,
        emotes: source
            .draft
            .emotes()
            .iter()
            .map(|emote| emote.token.clone())
            .collect(),
        shorten_by: source.oversize.map(Oversize::shorten_by),
    }
}

pub(super) fn audio(source: &AudioView) -> Option<NowPlayingDto> {
    let now = source.now_playing.as_ref()?;
    Some(NowPlayingDto {
        request: now.request,
        room_id: now.room_id.to_string(),
        event_id: now.event_id.clone(),
        sender: now.sender.clone(),
        profile: now.profile.clone(),
        kind: names::audio_kind(now.meta.kind).to_owned(),
        title: now.meta.filename.clone(),
        duration_ms: now.meta.duration.map(|value| value.as_millis()),
        has_waveform: now.meta.waveform.is_some(),
        downloaded: matches!(now.file, TrackFile::Ready(_)),
    })
}
