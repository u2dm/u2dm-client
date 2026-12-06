use matrix_sdk::room::edit::EditedContent;
use matrix_sdk::ruma::events::AnyMessageLikeEventContent;
use matrix_sdk::ruma::events::poll::unstable_end::UnstablePollEndEventContent;
use matrix_sdk::ruma::events::poll::unstable_response::UnstablePollResponseEventContent;
use matrix_sdk::ruma::events::poll::unstable_start::{
    ReplacementUnstablePollStartEventContent, UnstablePollAnswer, UnstablePollStartContentBlock,
    UnstablePollStartEventContent,
};
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::timeline::{Timeline, TimelineEventItemId};
use tokio::sync::mpsc;

use super::filter::TimelineItems;
use super::rowless_sends::{RowlessSendGuard, report, report_held};
use super::{refuse_held, refuse_oversized};
use crate::adapters::draft_size::POLL_START_TYPE;
use crate::adapters::matrix::permissions::poll_permissions;
use crate::adapters::poll_content::{ANSWER_ID_BYTES, fallback_text, start_block};
use crate::domain::poll::{Poll, PollAction, PollDraft, PollRevision, RevisedAnswer};
use crate::domain::timeline::TimelineUpdate;
use crate::error::{AppError, Result};
use crate::util::random_hex;

fn revised_start(revision: PollRevision) -> Result<(String, UnstablePollStartContentBlock)> {
    let PollRevision {
        question,
        answers,
        choice,
        disclosure,
    } = revision;
    let fallback_text = fallback_text(&question, answers.iter().map(|answer| answer.text.as_str()));
    let answers = answers
        .into_iter()
        .map(|RevisedAnswer { id, text }| {
            UnstablePollAnswer::new(id.unwrap_or_else(|| random_hex(ANSWER_ID_BYTES)), text)
        })
        .collect();
    Ok((
        fallback_text,
        start_block(&question, answers, choice, disclosure)?,
    ))
}

fn own_editable_poll<'a>(items: &'a TimelineItems, target: &EventId) -> Option<&'a Poll> {
    items
        .message_of_event(target)
        .filter(|message| message.is_own)
        .and_then(|message| message.body.poll())
        .filter(|poll| poll.editable)
}

async fn apply_revision(
    timeline: &Timeline,
    target: OwnedEventId,
    revision: PollRevision,
) -> Result<()> {
    if !poll_permissions(timeline.room()).await.start {
        return Err(AppError::Other(
            "the room's power levels refuse poll edits".to_owned(),
        ));
    }
    refuse_held(timeline.room()).await?;
    let (fallback_text, new_content) = revised_start(revision)?;
    let replacement = UnstablePollStartEventContent::Replacement(
        ReplacementUnstablePollStartEventContent::plain_text(
            fallback_text.clone(),
            new_content.clone(),
            target.clone(),
        ),
    );
    refuse_oversized(
        timeline.room(),
        &AnyMessageLikeEventContent::UnstablePollStart(replacement),
        POLL_START_TYPE,
    )
    .await?;
    timeline
        .edit(
            &TimelineEventItemId::EventId(target),
            EditedContent::PollStart {
                fallback_text,
                new_content,
            },
        )
        .await
        .map_err(AppError::other)
}

fn revision_of(
    items: &TimelineItems,
    event_id: &str,
    draft: &PollDraft,
) -> Result<Option<(OwnedEventId, PollRevision)>> {
    let target = OwnedEventId::try_from(event_id).map_err(AppError::other)?;
    let poll = own_editable_poll(items, &target).ok_or_else(|| {
        AppError::Other("only an own poll nobody has answered can be edited".to_owned())
    })?;
    Ok(poll.revise(draft).map(|revision| (target, revision)))
}

pub(super) async fn edit(
    timeline: &Timeline,
    items: &TimelineItems,
    event_id: &str,
    draft: &PollDraft,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) {
    let applied = match revision_of(items, event_id, draft) {
        Ok(Some((target, revision))) => apply_revision(timeline, target, revision).await,
        Ok(None) => {
            tracing::debug!(event_id, "ignoring a poll edit that changes nothing");
            Ok(())
        }
        Err(e) => Err(e),
    };
    match applied {
        Ok(()) => {}
        Err(AppError::SendHeld) => report_held(timeline_tx).await,
        Err(e) => {
            tracing::warn!(event_id, "the poll edit was not sent: {e}");
            report(PollAction::Edit, timeline_tx).await;
        }
    }
}

pub(super) async fn vote(
    timeline: &Timeline,
    items: &TimelineItems,
    event_id: &str,
    answer_id: &str,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) {
    let Ok(target) = OwnedEventId::try_from(event_id) else {
        tracing::warn!(event_id, "ignoring a vote for a malformed event id");
        return;
    };
    let Some(selection) = items
        .message_of_event(&target)
        .and_then(|message| message.body.poll())
        .and_then(|poll| poll.next_selection(answer_id))
    else {
        tracing::debug!(event_id, "ignoring a vote that would change nothing");
        return;
    };
    if blocked(timeline, PollAction::Vote, timeline_tx).await {
        return;
    }
    let content = UnstablePollResponseEventContent::new(selection, target);
    queue(timeline, content.into(), PollAction::Vote, timeline_tx).await;
}

pub(super) async fn end(
    timeline: &Timeline,
    items: &TimelineItems,
    event_id: &str,
    sends: &RowlessSendGuard,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> Option<OwnedEventId> {
    let Ok(target) = OwnedEventId::try_from(event_id) else {
        tracing::warn!(event_id, "ignoring a poll end for a malformed event id");
        return None;
    };
    let Some(poll) = items
        .message_of_event(&target)
        .filter(|message| message.is_own)
        .and_then(|message| message.body.poll())
        .filter(|poll| poll.is_open())
    else {
        tracing::warn!(
            event_id,
            "ignoring a poll end for anything but an own open poll"
        );
        return None;
    };
    if blocked(timeline, PollAction::End, timeline_tx).await {
        return None;
    }
    sends.end(UnstablePollEndEventContent::new(
        end_fallback(poll),
        target.clone(),
    ));
    Some(target)
}

async fn blocked(
    timeline: &Timeline,
    action: PollAction,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) -> bool {
    let permissions = poll_permissions(timeline.room()).await;
    let allowed = match action {
        PollAction::Vote => permissions.vote,
        PollAction::End => permissions.end,
        PollAction::Edit => permissions.start,
    };
    if !allowed {
        tracing::debug!(?action, "the room's power levels refuse this poll action");
        report(action, timeline_tx).await;
        return true;
    }
    if refuse_held(timeline.room()).await.is_err() {
        report_held(timeline_tx).await;
        return true;
    }
    false
}

async fn queue(
    timeline: &Timeline,
    content: AnyMessageLikeEventContent,
    action: PollAction,
    timeline_tx: &mpsc::Sender<TimelineUpdate>,
) {
    if let Err(e) = timeline.send(content).await {
        tracing::warn!(?action, "the send queue refused a poll send: {e}");
        report(action, timeline_tx).await;
    }
}

fn end_fallback(poll: &Poll) -> String {
    let leaders: Vec<&str> = poll.leaders().map(|answer| answer.text.as_str()).collect();
    match leaders.as_slice() {
        [] => "The poll has closed with no top answer".to_owned(),
        [only] => format!("The poll has closed. Top answer: {only}"),
        several => format!("The poll has closed. Top answers: {}", several.join(", ")),
    }
}
