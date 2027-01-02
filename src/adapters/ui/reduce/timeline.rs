use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use slint::Model;

use super::{count_rows_put_above, is_adopted, next_prepend_token, readopt_timeline, set_focus};
use crate::adapters::ui::backend::{
    UiBackend, UiEventContext, enrich_message, keep_shown_enrichment,
};
use crate::adapters::ui::dto::{
    QuotedMessage, RowMarks, ThreadMark, message_to_dto, preview_line, quoted_message,
    reader_to_dto, thread_mark,
};
use crate::adapters::ui::fields::{MemberRowFields, MessageFields};
use crate::adapters::ui::place;
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::{apply_rows, apply_timeline_patch, rows_to_redo};
use crate::adapters::ui::rows::{patch_rows_by_id, row_index};
use crate::adapters::ui::session::{active_generation, from_snapshot, with_session};
use crate::adapters::ui::splice_model::SpliceModel;
use crate::commands::view::{
    AppViewState, CopiedLink, PaginationView, PinnedView, PresenceView, ReadersView, SourceState,
    ThreadsView, TypingView, UnseenMentionsView,
};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessagePreviewKind, TimelineMessage};
use crate::domain::presence::PresenceLine;
use crate::domain::room::RoomId;
use crate::domain::thread::ThreadSummary;
use crate::domain::timeline::{OlderHistory, SourceEncryption, TimelinePatch, TimelineStatus};
use crate::util::saturating_i32;

pub(super) fn apply_timeline<B: UiBackend>(
    w: &B::Window,
    room_id: &RoomId,
    generation: i32,
    patch: Box<TimelinePatch>,
    ctx: &UiEventContext<'_, B>,
) {
    let selected = w.get_string(StringProp::SelectedRoomId);
    let matches = is_active(w, room_id, generation);
    tracing::debug!(
        patch = patch.label(),
        %room_id,
        generation,
        %selected,
        matches,
        "dispatch_effect received Timeline event"
    );
    if !matches {
        return;
    }

    let opens_room = patch.opens_room();
    let opens_new_timeline = opens_room && !is_adopted(generation);
    let replaces_loaded_window = opens_room && !opens_new_timeline;

    if opens_room {
        apply_timeline_status(w, TimelineStatus::Ready);
    }
    if opens_new_timeline {
        let (anchor, offset) = opening_anchor(&patch);
        tracing::debug!(
            anchor,
            offset,
            generation,
            label = patch.label(),
            %room_id,
            "publishing the anchor the timeline opens at"
        );
        set_focus(w, None);
        w.set_int(IntProp::AnchorOffset, offset);
        w.set_int(IntProp::AnchorIndex, anchor);
        readopt_timeline(w, generation);
    }
    let put_above = patch.rows_put_above();
    if put_above > 0 {
        w.set_int(IntProp::RowsPutAbove, count_rows_put_above(put_above));
    }
    if patch.is_prepend() {
        w.set_int(IntProp::PrependToken, next_prepend_token());
    }

    let anchor_row_moved = patch.shifts_rows() || replaces_loaded_window;
    let (pinned_ids, unseen_ids, threads) = from_snapshot(|view| {
        (
            Arc::clone(&view.pinned.pinned_ids),
            Arc::clone(&view.unseen_mentions.event_ids),
            view.threads.clone(),
        )
    })
    .unwrap_or_default();
    let marks = |m: &TimelineMessage| RowMarks {
        pinned: is_listed(&pinned_ids, m),
        unseen_mention: is_listed(&unseen_ids, m),
        thread: known_thread(&threads, room_id, m),
    };
    apply_timeline_patch(
        &ctx.models.timeline,
        *patch,
        &|m| message_to_dto(m, marks(m), ctx.media).into(),
        &keep_shown_enrichment::<B>,
        &|entry, delta| enrich_message::<B>(entry, delta, ctx.media),
        &|entry| entry.unique_id(),
    );
    if anchor_row_moved {
        w.set_int(IntProp::AnchorIndex, anchor_row::<B>(&ctx.models.timeline));
    }
}

fn known_thread(
    threads: &ThreadsView,
    room_id: &RoomId,
    message: &TimelineMessage,
) -> Option<ThreadMark> {
    let summary = threads.summary_in(room_id, message.event_id.as_deref()?)?;
    Some(thread_mark(Some(summary)))
}

fn is_listed(event_ids: &BTreeSet<String>, message: &TimelineMessage) -> bool {
    message
        .event_id
        .as_ref()
        .is_some_and(|event_id| event_ids.contains(event_id))
}

pub(super) fn apply_pin_marks<B: UiBackend>(
    last: Option<&BTreeSet<String>>,
    next: &BTreeSet<String>,
    ctx: &UiEventContext<'_, B>,
) {
    mark_rows::<B>(last, next, ctx, B::Message::set_pinned);
}

pub(super) fn apply_threads<B: UiBackend>(
    last: Option<&ThreadsView>,
    next: &ThreadsView,
    ctx: &UiEventContext<'_, B>,
) {
    if last == Some(next) {
        return;
    }
    let known = last
        .filter(|last| last.room_id == next.room_id)
        .map(|last| &*last.summaries);
    let changed = changed_threads(known, &next.summaries);
    if changed.is_empty() {
        return;
    }
    patch_rows_by_id(
        &*ctx.models.timeline,
        &changed,
        &B::Message::event_id,
        |entry| {
            let mark = thread_mark(next.summaries.get(entry.event_id()));
            show_thread::<B>(entry, mark);
        },
    );
}

fn changed_threads<'a>(
    last: Option<&'a BTreeMap<String, ThreadSummary>>,
    next: &'a BTreeMap<String, ThreadSummary>,
) -> HashSet<&'a str> {
    let gone = last
        .into_iter()
        .flatten()
        .filter(|(root, _)| !next.contains_key(*root));
    let changed = next
        .iter()
        .filter(|(root, summary)| last.and_then(|last| last.get(*root)) != Some(*summary));
    gone.chain(changed).map(|(root, _)| root.as_str()).collect()
}

fn show_thread<B: UiBackend>(entry: &mut B::Message, mark: ThreadMark) {
    let ThreadMark {
        replies,
        sender,
        profile,
        is_own,
        kind,
        body,
    } = mark;
    entry.set_thread_replies(replies);
    entry.set_thread_sender(sender);
    entry.set_thread_profile(profile);
    entry.set_thread_is_own(is_own);
    entry.set_thread_kind(kind);
    entry.set_thread_body(body);
}

pub(super) fn apply_unseen_mentions<B: UiBackend>(
    w: &impl UiProps,
    last: Option<&UnseenMentionsView>,
    next: &UnseenMentionsView,
    ctx: &UiEventContext<'_, B>,
) {
    show_unseen_mention_count(w, next);
    mark_rows::<B>(
        last.map(|last| &*last.event_ids),
        &next.event_ids,
        ctx,
        B::Message::set_unseen_mention,
    );
}

pub(super) fn show_unseen_mention_count(w: &impl UiProps, view: &UnseenMentionsView) {
    let selected = w.get_string(StringProp::SelectedRoomId);
    w.set_int(
        IntProp::UnseenMentions,
        saturating_i32(view.count_in(selected.as_str())),
    );
}

fn mark_rows<B: UiBackend>(
    last: Option<&BTreeSet<String>>,
    next: &BTreeSet<String>,
    ctx: &UiEventContext<'_, B>,
    mark: impl Fn(&mut B::Message, bool),
) {
    let changed: HashSet<&str> = match last {
        Some(last) => last
            .symmetric_difference(next)
            .map(String::as_str)
            .collect(),
        None => next.iter().map(String::as_str).collect(),
    };
    if changed.is_empty() {
        return;
    }
    patch_rows_by_id(
        &*ctx.models.timeline,
        &changed,
        &B::Message::event_id,
        |entry| {
            let listed = next.contains(entry.event_id());
            mark(entry, listed);
        },
    );
}

pub(super) fn apply_source(w: &impl UiProps, state: &SourceState) {
    let (event_id, source) = match state {
        SourceState::Closed => ("", None),
        SourceState::Locating { event_id } | SourceState::Unavailable { event_id } => {
            (event_id.as_str(), None)
        }
        SourceState::Ready(source) => (source.event_id.as_str(), Some(source.as_ref())),
    };
    let encryption = source.map_or(&SourceEncryption::Plain, |source| &source.encryption);
    let encryption_json = match encryption {
        SourceEncryption::Decrypted { details } => details.as_str(),
        SourceEncryption::Plain | SourceEncryption::Undecryptable => "",
    };
    w.set_text(StringProp::SourceEventId, event_id);
    w.set_text(
        StringProp::SourceJson,
        source.map_or("", |source| source.json.as_str()),
    );
    w.set_text(
        StringProp::SourceEditJson,
        source
            .and_then(|source| source.edit_json.as_deref())
            .unwrap_or(""),
    );
    w.set_text(StringProp::SourceEncryptionJson, encryption_json);
    w.set_source_encryption(encryption);
    w.set_source_status(state);
}

pub(super) fn apply_readers<B: UiBackend>(
    w: &B::Window,
    last: Option<&ReadersView>,
    readers: &ReadersView,
    ctx: &UiEventContext<'_, B>,
) {
    let ReadersView {
        status,
        message,
        total,
        rows,
        has_more,
        pages_landed,
        avatars_ready,
    } = readers;

    if last.is_none_or(|l| l.message != *message) {
        apply_quoted_message(w, quoted_message(message.as_deref()));
    }
    if last.is_none_or(|l| l.total != *total) {
        w.set_int(IntProp::ReadersCount, saturating_i32(*total));
    }
    if last.is_none_or(|l| l.has_more != *has_more) {
        w.set_bool(BoolProp::ReadersHasMore, *has_more);
    }
    if last.is_none_or(|l| l.pages_landed != *pages_landed) {
        w.set_int(IntProp::ReadersPagesLanded, *pages_landed);
    }
    let shown = last.map(|l| (&l.rows, l.avatars_ready));
    if let Some(previous) = rows_to_redo(shown, rows, *avatars_ready) {
        apply_rows(
            &ctx.models.readers,
            rows.as_ref(),
            previous,
            ctx.media,
            &|reader| reader_to_dto(reader, ctx.media).into(),
            &|entry| entry.user_id(),
        );
    }
    if last.is_none_or(|l| l.status != *status) {
        w.set_readers_status(*status);
    }
}

fn apply_quoted_message(w: &impl UiProps, quoted: QuotedMessage) {
    let QuotedMessage {
        sender,
        profile,
        sent_at,
        kind,
        body,
        service_kind,
        service_target,
    } = quoted;
    w.set_string(StringProp::ReadersSender, sender);
    w.set_string(StringProp::ReadersProfile, profile);
    w.set_string(StringProp::ReadersSentAt, sent_at);
    w.set_readers_kind(kind);
    w.set_string(StringProp::ReadersBody, body);
    w.set_readers_service_kind(service_kind);
    w.set_string(StringProp::ReadersServiceTarget, service_target);
}

pub(super) fn apply_copied_links(
    w: &impl UiProps,
    last: Option<&AppViewState>,
    message_link: &CopiedLink,
    room_link: &CopiedLink,
) {
    if last.is_none_or(|l| l.message_link != *message_link) {
        apply_copied_link(
            w,
            message_link,
            StringProp::MessageLink,
            IntProp::MessageLinkSerial,
        );
    }
    if last.is_none_or(|l| l.room_link != *room_link) {
        apply_copied_link(w, room_link, StringProp::RoomLink, IntProp::RoomLinkSerial);
    }
}

fn apply_copied_link(w: &impl UiProps, link: &CopiedLink, url: StringProp, serial: IntProp) {
    w.set_text(url, link.url.as_str());
    w.set_int(serial, link.serial);
}

pub(super) fn sync_timeline_chrome(w: &impl UiProps, pagination: &PaginationView) {
    let (older_history, forwards, badge) = if pagination.generation == active_generation() {
        (
            pagination.older_history,
            pagination.forwards_loading,
            pagination.new_messages,
        )
    } else {
        (OlderHistory::Unknown, false, 0)
    };
    w.set_bool(
        BoolProp::BackwardsLoading,
        older_history == OlderHistory::Loading,
    );
    w.set_bool(
        BoolProp::OlderHistoryAvailable,
        older_history == OlderHistory::Available,
    );
    w.set_bool(BoolProp::ForwardsLoading, forwards);
    w.set_int(IntProp::NewMessagesCount, saturating_i32(badge));
}

pub(super) fn apply_pinned(w: &impl UiProps, pinned: &PinnedView) {
    let selected = w.get_string(StringProp::SelectedRoomId);
    let shown = pinned.shown_in(selected.as_str());
    let (count, index) = match shown {
        Some(_) => (pinned.messages.len(), pinned.shown),
        None => (0, 0),
    };
    w.set_int(IntProp::PinnedCount, saturating_i32(count));
    w.set_int(IntProp::PinnedIndex, saturating_i32(index));
    w.set_text(
        StringProp::PinnedEventId,
        shown.map_or("", |message| message.event_id.as_str()),
    );
    w.set_pinned_kind(shown.map_or(MessagePreviewKind::None, |message| message.kind));
    w.set_string(
        StringProp::PinnedBody,
        shown
            .map(|message| preview_line(&message.body))
            .unwrap_or_default(),
    );
}

pub(super) fn apply_room_people(
    w: &impl UiProps,
    last: Option<&AppViewState>,
    typing: &TypingView,
    presence: &PresenceView,
) {
    apply_typing(w, last.map(|l| &l.typing), typing);
    apply_presence(w, last.map(|l| &l.presence), presence);
}

fn apply_presence(w: &impl UiProps, last: Option<&PresenceView>, view: &PresenceView) {
    if last == Some(view) {
        return;
    }
    let PresenceView { partner, person } = view;
    let partner_line = partner
        .as_ref()
        .map_or(PresenceLine::Hidden, |partner| partner.line);
    w.set_text(
        StringProp::PresenceRoomId,
        partner
            .as_ref()
            .map_or("", |partner| partner.room_id.as_ref()),
    );
    w.set_presence_partner(partner_line);
    w.set_int(IntProp::PresencePartnerMinutes, minutes_seen(partner_line));
    let person_line = person
        .as_ref()
        .map_or(PresenceLine::Hidden, |person| person.line);
    w.set_text(
        StringProp::PresenceUserId,
        person.as_ref().map_or("", |person| person.user_id.as_ref()),
    );
    w.set_presence_person(person_line);
    w.set_int(IntProp::PresencePersonMinutes, minutes_seen(person_line));
    w.set_text(
        StringProp::PresenceStatus,
        person
            .as_ref()
            .and_then(|person| person.status.as_deref())
            .unwrap_or_default(),
    );
}

fn minutes_seen(line: PresenceLine) -> i32 {
    match line {
        PresenceLine::LastSeen { minutes } => saturating_i32(minutes),
        PresenceLine::Hidden | PresenceLine::Online | PresenceLine::Away => 0,
    }
}

fn apply_typing(w: &impl UiProps, last: Option<&TypingView>, view: &TypingView) {
    if last == Some(view) {
        return;
    }
    let typists = view.typists.users();
    let shown = |at: usize| typists.get(at).map(NamedUser::shown).unwrap_or_default();
    w.set_text(
        StringProp::TypingRoomId,
        view.room_id.as_deref().unwrap_or_default(),
    );
    w.set_int(IntProp::TypingCount, saturating_i32(typists.len()));
    w.set_text(StringProp::TypingFirst, shown(0));
    w.set_text(StringProp::TypingSecond, shown(1));
}

fn anchor_row<B: UiBackend>(model: &SpliceModel<B::Message>) -> i32 {
    let focus = with_session(|session| {
        session
            .room
            .focus_event_id
            .clone()
            .or_else(|| session.places.back_at().map(ToOwned::to_owned))
    });
    let is_anchor = |entry: &B::Message| match &focus {
        Some(event_id) => entry.event_id() == event_id,
        None => entry.first_unread(),
    };
    row_index(
        (0..model.row_count())
            .find(|row| model.row_data(*row).is_some_and(|entry| is_anchor(&entry))),
    )
}

fn opening_anchor(patch: &TimelinePatch) -> (i32, i32) {
    match place::row_back_at(patch) {
        Some((row, offset)) => (row_index(Some(row)), offset),
        None => (row_index(patch.unread_anchor().map(|anchor| anchor.row)), 0),
    }
}

pub(super) fn is_active(w: &impl UiProps, room_id: &RoomId, generation: i32) -> bool {
    w.get_string(StringProp::SelectedRoomId).as_str() == room_id.as_ref()
        && active_generation() == generation
}

pub(super) fn apply_timeline_status(w: &impl UiProps, status: TimelineStatus) {
    w.set_bool(
        BoolProp::TimelineRetryable,
        matches!(status, TimelineStatus::Failed { retryable: true }),
    );
    w.set_timeline_state(status);
}
