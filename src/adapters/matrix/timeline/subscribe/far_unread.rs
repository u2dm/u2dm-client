use std::time::Duration;

use matrix_sdk::config::RequestConfig;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::room::MessagesOptions;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk::serde_helpers::extract_thread_root;
use matrix_sdk::{Result as SdkResult, Room};
use tokio::time::timeout;

use super::read_marks::ReadMarks;
use crate::adapters::matrix::timeline::event_filter::ShownEvents;

const CONTEXT_EVENTS: u32 = 100;
const PAGES_PAST_THE_CONTEXT: usize = 10;
const FAR_UNREAD_WAIT: Duration = Duration::from_secs(5);

pub(super) async fn first_far_unread(room: &Room, marks: &ReadMarks) -> Option<OwnedEventId> {
    timeout(FAR_UNREAD_WAIT, first_unread_after_a_mark(room, marks))
        .await
        .ok()
        .flatten()
}

async fn first_unread_after_a_mark(room: &Room, marks: &ReadMarks) -> Option<OwnedEventId> {
    let shown = ShownEvents::of(room).await;
    for mark in marks.newest_first() {
        match first_unread_after(mark, room, marks, &shown).await {
            Ok(None) => tracing::debug!(%mark, "nothing to show after this read mark"),
            Ok(first_unread) => return first_unread,
            Err(e) => tracing::debug!(%mark, "nothing around this read mark: {e}"),
        }
    }
    None
}

async fn first_unread_after(
    mark: &EventId,
    room: &Room,
    marks: &ReadMarks,
    shown: &ShownEvents,
) -> SdkResult<Option<OwnedEventId>> {
    let retries = Some(RequestConfig::short_retry());
    let context = room
        .event_with_context(mark, true, CONTEXT_EVENTS.into(), retries)
        .await?;
    let in_context = first_unread_of(&context.events_after, marks, shown);
    if in_context.is_some() {
        return Ok(in_context);
    }
    let mut next = context.next_batch_token;
    for _ in 0..PAGES_PAST_THE_CONTEXT {
        let Some(from) = next else { break };
        let page = room.messages(page_from(&from)).await?;
        let in_page = first_unread_of(&page.chunk, marks, shown);
        if in_page.is_some() || page.chunk.is_empty() {
            return Ok(in_page);
        }
        next = page.end;
    }
    Ok(None)
}

fn page_from(token: &str) -> MessagesOptions {
    let mut page = MessagesOptions::forward().from(token);
    page.limit = CONTEXT_EVENTS.into();
    page
}

fn first_unread_of(
    after_mark: &[TimelineEvent],
    marks: &ReadMarks,
    shown: &ShownEvents,
) -> Option<OwnedEventId> {
    let unread = after_mark
        .iter()
        .rposition(|event| marks.cover(event))
        .map_or(0, |last_read| last_read.saturating_add(1));
    after_mark
        .get(unread..)?
        .iter()
        .find(|event| shown.include(event) && extract_thread_root(event.raw()).is_none())?
        .event_id()
        .map(ToOwned::to_owned)
}
