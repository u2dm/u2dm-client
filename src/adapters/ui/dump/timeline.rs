use slint::Model;
use u2dm_probe::timeline::row::{
    BodyEmojiDump, LinkRowDump, PollAnswerRowDump, ReactionRowDump, TimelineRowDump,
};

use crate::adapters::ui::backend::UiBackend;
use crate::adapters::ui::fields::{
    BodyLineFields, BodyPieceFields, MessageFields, MessageLinkFields, PollAnswerFields,
    ReactionFields,
};

pub(super) fn timeline_row<B: UiBackend>(row: usize, entry: &B::Message) -> TimelineRowDump {
    TimelineRowDump {
        row,
        unique_id: entry.unique_id().to_owned(),
        local_id: entry.local_id().to_owned(),
        event_id: entry.event_id().to_owned(),
        sender: entry.sender().to_owned(),
        sender_id: entry.sender_id().to_owned(),
        profile_name: entry.profile_name().to_owned(),
        profile_id: entry.profile_id().to_owned(),
        profile_fallback: entry.profile_fallback().to_owned(),
        sender_initial: entry.sender_initial().to_owned(),
        color_index: entry.color_index(),
        pronouns: entry.pronouns().into_iter().map(String::from).collect(),
        body: entry.body().to_owned(),
        has_links: entry.has_links(),
        links: entry
            .links()
            .iter()
            .map(|link| link_row::<B>(&link))
            .collect(),
        mentions_you: entry.mentions_you(),
        emote_only: entry.emote_only(),
        spoilers: entry.spoilers().to_owned(),
        preview_body: entry.preview_body().to_owned(),
        body_lines: entry
            .body_lines()
            .iter()
            .map(|line| line.pieces().row_count())
            .collect(),
        body_emoji: body_emoji::<B>(entry),
        timestamp: entry.timestamp().to_owned(),
        sent_at: entry.sent_at().to_owned(),
        day: entry.day(),
        message_type: entry.message_type().to_owned(),
        preview_kind: entry.preview_kind().to_owned(),
        service_kind: entry.service_kind().to_owned(),
        service_target: entry.service_target().to_owned(),
        service_reason: entry.service_reason().to_owned(),
        media_state: entry.media_state().to_owned(),
        media_failure: entry.media_failure().to_owned(),
        send_state: entry.send_state().to_owned(),
        send_progress: entry.send_progress(),
        delivery: entry.delivery().to_owned(),
        shield: entry.shield().to_owned(),
        shield_reason: entry.shield_reason().to_owned(),
        decryption_failure: entry.decryption_failure().to_owned(),
        readers: entry.readers().to_owned(),
        hidden_readers: entry.hidden_readers(),
        reader_count: entry.reader_count(),
        is_own: entry.is_own(),
        edited: entry.edited(),
        text_editable: entry.text_editable(),
        edit_text: entry.edit_text().to_owned(),
        pinned: entry.pinned(),
        unseen_mention: entry.unseen_mention(),
        first_unread: entry.first_unread(),
        needs_media: entry.needs_media(),
        has_avatar: entry.has_avatar(),
        image_width: entry.image_width(),
        image_height: entry.image_height(),
        duration: entry.duration().to_owned(),
        filename: entry.filename().to_owned(),
        mimetype: entry.mimetype().to_owned(),
        size: entry.size().to_owned(),
        map_link: entry.map_link().to_owned(),
        unsupported_kind: entry.unsupported_kind().to_owned(),
        audio_kind: entry.audio_kind().to_owned(),
        waveform: entry.waveform(),
        has_reply: entry.has_reply(),
        reply_event_id: entry.reply_event_id().to_owned(),
        reply_sender: entry.reply_sender().to_owned(),
        reply_profile: entry.reply_profile().to_owned(),
        reply_body: entry.reply_body().to_owned(),
        thread_root: entry.thread_root().to_owned(),
        thread_replies: entry.thread_replies(),
        thread_sender: entry.thread_sender().to_owned(),
        thread_profile: entry.thread_profile().to_owned(),
        thread_is_own: entry.thread_is_own(),
        thread_kind: entry.thread_kind().to_owned(),
        thread_body: entry.thread_body().to_owned(),
        reactions: entry
            .reactions()
            .iter()
            .map(|reaction| reaction_row::<B>(&reaction))
            .collect(),
        poll_phase: entry.poll_phase().to_owned(),
        poll_editable: entry.poll_editable(),
        poll_choices: entry.poll_choices(),
        poll_voters: entry.poll_voters(),
        poll_answers: entry
            .poll_answers()
            .iter()
            .map(|answer| poll_answer_row::<B>(&answer))
            .collect(),
    }
}

fn body_emoji<B: UiBackend>(entry: &B::Message) -> Vec<BodyEmojiDump> {
    entry
        .body_lines()
        .iter()
        .enumerate()
        .flat_map(|(index, line)| {
            line.pieces()
                .iter()
                .filter(|piece| !piece.key().is_empty())
                .map(|piece| BodyEmojiDump {
                    line: index,
                    key: piece.key().to_owned(),
                    art: piece.art().to_owned(),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn link_row<B: UiBackend>(entry: &B::MessageLink) -> LinkRowDump {
    LinkRowDump {
        label: entry.label().to_owned(),
        url: entry.url().to_owned(),
        target: entry.target().to_owned(),
        kind: entry.kind().to_owned(),
    }
}

fn poll_answer_row<B: UiBackend>(entry: &B::PollAnswer) -> PollAnswerRowDump {
    PollAnswerRowDump {
        id: entry.id().to_owned(),
        label: entry.label().to_owned(),
        count: entry.count(),
        share: entry.share(),
        mine: entry.mine(),
        leading: entry.leading(),
        votable: entry.votable(),
        voters: entry.voters().to_owned(),
        hidden_voters: entry.hidden_voters(),
    }
}

fn reaction_row<B: UiBackend>(entry: &B::Reaction) -> ReactionRowDump {
    ReactionRowDump {
        key: entry.key().to_owned(),
        label: entry.label().to_owned(),
        art: entry.art().to_owned(),
        count: entry.count(),
        mine: entry.mine(),
        send: entry.send().to_owned(),
        overflow: entry.overflow(),
        reactors: entry.reactors().to_owned(),
        hidden_reactors: entry.hidden_reactors(),
    }
}
