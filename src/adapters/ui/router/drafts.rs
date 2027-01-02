use super::Tx;
use crate::adapters::draft_size::{self, EditedProfile};
use crate::adapters::ui::conversation::conversation_of;
use crate::adapters::ui::emote;
use crate::adapters::ui::props::send_command;
use crate::adapters::ui::schema::{define_ui_enum, draft_outcomes};
use crate::adapters::ui::sending::SendingContext;
use crate::commands::ui::{MessageDraft, ReplyDraft, UiCommand};
use crate::domain::emote::ComposerText;
use crate::domain::event_size::{EventSize, Oversize};
use crate::domain::message::{EditKind, EditTarget, MessageEdit, TextRevision};
use crate::domain::poll::{ChoiceMode, PollDisclosure, PollDraft};
use crate::domain::profile_book::DefaultProfile;
use crate::domain::room::RoomId;

draft_outcomes!(define_ui_enum DraftOutcome;);

pub enum DraftVerdict {
    Accepted,
    Incomplete,
    TooLong(Oversize),
    Held,
}

impl DraftVerdict {
    pub fn outcome(&self) -> DraftOutcome {
        match self {
            Self::Accepted => DraftOutcome::Accepted,
            Self::Incomplete => DraftOutcome::Incomplete,
            Self::TooLong(_) => DraftOutcome::TooLong,
            Self::Held => DraftOutcome::Held,
        }
    }

    pub fn shorten_by(&self) -> i32 {
        match self {
            Self::TooLong(oversize) => i32::from(oversize.shorten_by()),
            Self::Accepted | Self::Incomplete | Self::Held => 0,
        }
    }
}

fn held(context: &SendingContext) -> bool {
    let held = context.held_by_alert();
    if held {
        tracing::info!("holding a draft until the room's identity alert is resolved");
    }
    held
}

fn sent_if_it_fits(size: EventSize, send: impl FnOnce()) -> DraftVerdict {
    match size.checked() {
        Ok(_) => {
            send();
            DraftVerdict::Accepted
        }
        Err(oversize) => {
            tracing::info!(%oversize, "refusing a draft too large to send");
            DraftVerdict::TooLong(oversize)
        }
    }
}

pub fn send_message(
    tx: &Tx,
    conversation: String,
    body: String,
    reply_to: String,
    reply_sender: String,
    reply_preview: String,
) -> DraftVerdict {
    let Some(conversation) = conversation_of(conversation).filter(|_| !body.is_empty()) else {
        return DraftVerdict::Incomplete;
    };
    let context = SendingContext::of(&conversation);
    if held(&context) {
        return DraftVerdict::Held;
    }
    let emotes = emote::bound_in(&body);
    let choice = context.choice(&body);
    let size = if reply_to.is_empty() {
        draft_size::message(choice.text, &emotes, choice.profile, &context.facts())
    } else {
        draft_size::reply(
            choice.text,
            &emotes,
            &reply_to,
            choice.profile,
            &context.facts(),
        )
    };
    let reply = (!reply_to.is_empty()).then_some(ReplyDraft {
        event_id: reply_to,
        sender: reply_sender,
        preview: reply_preview,
    });
    sent_if_it_fits(size, || {
        send_command(
            tx,
            UiCommand::SendMessage {
                conversation,
                draft: MessageDraft {
                    body,
                    reply,
                    emotes,
                },
            },
        );
    })
}

pub struct EditedRow {
    pub event_id: String,
    pub local_id: String,
    pub profile: RowProfile,
}

impl EditedRow {
    pub fn by_ids(event_id: String, local_id: String) -> Self {
        Self {
            event_id,
            local_id,
            profile: RowProfile::default(),
        }
    }
}

#[derive(Default)]
pub struct RowProfile {
    pub id: String,
    pub fallback: String,
}

impl RowProfile {
    fn edited(&self) -> Option<EditedProfile<'_>> {
        (!self.id.is_empty()).then(|| EditedProfile {
            id: &self.id,
            fallback: Some(self.fallback.as_str()).filter(|name| !name.is_empty()),
        })
    }
}

pub struct EditedText {
    pub caption: bool,
    pub restored: bool,
    pub original: String,
    pub body: String,
}

pub fn edit_message(
    tx: &Tx,
    conversation: String,
    row: EditedRow,
    text: EditedText,
) -> DraftVerdict {
    let Some(conversation) = conversation_of(conversation) else {
        return DraftVerdict::Incomplete;
    };
    let Some(target) = EditTarget::of(row.event_id, row.local_id) else {
        return DraftVerdict::Incomplete;
    };
    let kind = if text.caption {
        EditKind::Caption
    } else {
        EditKind::Message
    };
    let original = (!text.restored).then_some(text.original);
    match TextRevision::of(kind, original.as_deref(), text.body) {
        TextRevision::Blank => DraftVerdict::Incomplete,
        TextRevision::Unchanged => DraftVerdict::Accepted,
        TextRevision::Changed(body) => {
            let context = SendingContext::of(&conversation);
            if held(&context) {
                return DraftVerdict::Held;
            }
            let edit = MessageEdit {
                target,
                kind,
                emotes: emote::bound_in(&body),
                body,
                original,
            };
            let size = draft_size::edit(&edit, row.profile.edited(), &context.facts());
            sent_if_it_fits(size, || {
                send_command(tx, UiCommand::EditMessage { conversation, edit });
            })
        }
    }
}

pub fn send_attachment(
    tx: &Tx,
    conversation: String,
    caption: String,
    as_document: bool,
    reply_to: String,
) {
    let Some(conversation) = conversation_of(conversation) else {
        return;
    };
    send_command(
        tx,
        UiCommand::SendAttachment {
            conversation,
            caption: ComposerText {
                emotes: emote::bound_in(&caption),
                text: caption,
            },
            as_document,
            reply_to: (!reply_to.is_empty()).then_some(reply_to),
        },
    );
}

fn poll_draft(
    question: String,
    answers: Vec<String>,
    multiple: bool,
    hide_results: bool,
) -> Option<PollDraft> {
    PollDraft::parse(
        question,
        answers,
        ChoiceMode::from_multiple(multiple),
        PollDisclosure::from_hidden(hide_results),
    )
    .inspect_err(|reason| tracing::debug!(?reason, "refusing a poll draft"))
    .ok()
}

pub fn send_poll(
    tx: &Tx,
    conversation: String,
    question: String,
    answers: Vec<String>,
    multiple: bool,
    hide_results: bool,
) -> DraftVerdict {
    let Some(conversation) = conversation_of(conversation) else {
        return DraftVerdict::Incomplete;
    };
    let Some(draft) = poll_draft(question, answers, multiple, hide_results) else {
        return DraftVerdict::Incomplete;
    };
    let context = SendingContext::of(&conversation);
    if held(&context) {
        return DraftVerdict::Held;
    }
    let size = draft_size::poll_start(&draft, &context.facts());
    sent_if_it_fits(size, || {
        send_command(
            tx,
            UiCommand::SendPoll {
                conversation,
                draft,
            },
        );
    })
}

pub fn edit_poll(
    tx: &Tx,
    event_id: String,
    question: String,
    answers: Vec<String>,
    multiple: bool,
    hide_results: bool,
) -> DraftVerdict {
    if event_id.is_empty() {
        return DraftVerdict::Incomplete;
    }
    let Some(draft) = poll_draft(question, answers, multiple, hide_results) else {
        return DraftVerdict::Incomplete;
    };
    let context = SendingContext::selected();
    if held(&context) {
        return DraftVerdict::Held;
    }
    let size = draft_size::poll_edit(&draft, &event_id, &context.facts());
    sent_if_it_fits(size, || {
        send_command(tx, UiCommand::EditPoll { event_id, draft });
    })
}

fn send_as(tx: &Tx, room_id: String, default: DefaultProfile) {
    if room_id.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::SendAs {
            room_id: RoomId::new(room_id),
            default,
        },
    );
}

pub fn send_as_profile(tx: &Tx, room_id: String, profile_id: String) {
    if !profile_id.is_empty() {
        send_as(tx, room_id, DefaultProfile::Profile(profile_id));
    }
}

pub fn send_as_yourself(tx: &Tx, room_id: String) {
    send_as(tx, room_id, DefaultProfile::Nobody);
}

pub fn send_as_default(tx: &Tx, room_id: String) {
    send_as(tx, room_id, DefaultProfile::Inherit);
}
