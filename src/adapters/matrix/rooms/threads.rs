use std::collections::{HashMap, HashSet};
use std::future::{Future, pending};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use matrix_sdk::Room;
use matrix_sdk::deserialized_responses::{TimelineEvent, TimelineEventKind};
use matrix_sdk::event_cache::{
    EventsOrigin, RoomEventCache, RoomEventCacheUpdate, TimelineVectorDiffs,
};
use matrix_sdk::room::ListThreadsOptions;
use matrix_sdk::ruma::events::relation::RelationType;
use matrix_sdk::ruma::room_version_rules::RedactionRules;
use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk::serde_helpers::{
    extract_bundled_thread, extract_redaction_target, extract_relation, extract_thread_root,
};
use matrix_sdk_ui::eyeball_im::VectorDiff;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tokio::time::sleep;

use super::build::preview_from_event;
use crate::adapters::matrix::diff_values::values_of;
use crate::adapters::matrix::member_name::named_member;
use crate::adapters::matrix::message_profile::profile_of_event;
use crate::adapters::matrix::session::ClientHandle;
use crate::domain::room::RoomId;
use crate::domain::thread::{LatestReply, ThreadSummaries, ThreadSummary};
use crate::error::{AppError, Result};
use crate::ports::matrix::ThreadsPort;

const THREADS_ASKED_FOR: u32 = 50;
const AFTER_A_CHANGE: Duration = Duration::from_millis(500);
const AFTER_A_FAILURE: Duration = Duration::from_secs(30);
const ENCRYPTED_EVENT: &str = "m.room.encrypted";

pub(in crate::adapters::matrix) struct MatrixThreads {
    matrix: Arc<ClientHandle>,
}

impl MatrixThreads {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self { matrix }
    }
}

#[async_trait]
impl ThreadsPort for MatrixThreads {
    async fn follow_threads(
        &self,
        room_id: &RoomId,
        threads_tx: mpsc::Sender<ThreadSummaries>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        room.client()
            .event_cache()
            .subscribe()
            .map_err(AppError::other)?;
        let (cache, _cache_kept) = room.event_cache().await.map_err(AppError::other)?;
        let (_, mut updates) = cache.subscribe().await.map_err(AppError::other)?;
        let mut members = Box::pin(members_of(&room));
        let mut members_known = false;
        let mut listing = Listing::after(Duration::ZERO, &room, &cache);
        let mut known = KnownThreads::in_room(&room);
        let mut sent = ThreadSummaries::new();
        loop {
            tokio::select! {
                listed = listing.next() => match listed {
                    Ok(listed) => {
                        known.take(listed);
                        listing.settle();
                    }
                    Err(e) => {
                        tracing::warn!(%room_id, "the room's threads could not be listed: {e}");
                        listing = Listing::after(AFTER_A_FAILURE, &room, &cache);
                    }
                },
                update = updates.recv() => {
                    let outcome = match update {
                        Ok(update) => known.follow(update),
                        Err(RecvError::Lagged(_)) => Followed::AskAgain,
                        Err(RecvError::Closed) => return Ok(()),
                    };
                    match outcome {
                        Followed::AskAgain => {
                            known.arrived.clear();
                            listing = Listing::after(AFTER_A_CHANGE, &room, &cache);
                        }
                        Followed::UpToDate => {}
                    }
                    if !listing.is_under_way() {
                        known.arrived.clear();
                    }
                }
                () = &mut members, if !members_known => {
                    members_known = true;
                    known.name_again();
                }
            }
            let summaries = known.summaries(&room).await;
            if summaries != sent {
                tracing::debug!(%room_id, threads = summaries.len(), "the room's threads changed");
                if threads_tx.send(summaries.clone()).await.is_err() {
                    return Ok(());
                }
                sent = summaries;
            }
        }
    }
}

async fn members_of(room: &Room) {
    if let Err(e) = room.sync_members().await {
        tracing::debug!(room_id = %room.room_id(), "the members could not be loaded: {e}");
    }
}

struct ListedThread {
    root: OwnedEventId,
    replies: u32,
    latest: Option<TimelineEvent>,
    ahead_of_sync: bool,
}

struct ListedThreads {
    threads: Vec<ListedThread>,
    all: bool,
}

struct Listing<'a> {
    answer: Option<Pin<Box<dyn Future<Output = Result<ListedThreads>> + Send + 'a>>>,
}

impl<'a> Listing<'a> {
    fn after(pause: Duration, room: &'a Room, cache: &'a RoomEventCache) -> Self {
        let answer = async move {
            sleep(pause).await;
            listed_threads(room, cache).await
        };
        Self {
            answer: Some(Box::pin(answer)),
        }
    }

    async fn next(&mut self) -> Result<ListedThreads> {
        match &mut self.answer {
            Some(answer) => answer.await,
            None => pending().await,
        }
    }

    const fn is_under_way(&self) -> bool {
        self.answer.is_some()
    }

    fn settle(&mut self) {
        self.answer = None;
    }
}

async fn listed_threads(room: &Room, cache: &RoomEventCache) -> Result<ListedThreads> {
    let page = room
        .list_threads(ListThreadsOptions {
            limit: Some(THREADS_ASKED_FOR.into()),
            ..ListThreadsOptions::default()
        })
        .await
        .map_err(AppError::other)?;
    let mut threads = Vec::with_capacity(page.chunk.len());
    for first_message in page.chunk {
        threads.extend(listed_thread(room, cache, &first_message).await);
    }
    Ok(ListedThreads {
        threads,
        all: page.prev_batch_token.is_none(),
    })
}

async fn listed_thread(
    room: &Room,
    cache: &RoomEventCache,
    first_message: &TimelineEvent,
) -> Option<ListedThread> {
    let bundled = extract_bundled_thread(first_message.raw())?;
    let latest = match first_message.bundled_latest_thread_event() {
        Some(latest) => Some(decrypted(room, latest).await),
        None => None,
    };
    let delivered = match latest.as_ref().and_then(TimelineEvent::event_id) {
        Some(event_id) => cache
            .find_event(event_id)
            .await
            .is_ok_and(|event| event.is_some()),
        None => true,
    };
    Some(ListedThread {
        root: first_message.event_id()?.to_owned(),
        replies: u32::try_from(bundled.count).unwrap_or(u32::MAX),
        latest,
        ahead_of_sync: !delivered,
    })
}

async fn decrypted(room: &Room, event: TimelineEvent) -> TimelineEvent {
    let still_encrypted = matches!(event.kind, TimelineEventKind::PlainText { .. })
        && matches!(event.raw().get_field::<String>("type"), Ok(Some(kind)) if kind == ENCRYPTED_EVENT);
    if !still_encrypted {
        return event;
    }
    room.decrypt_event(event.raw().cast_ref_unchecked(), None)
        .await
        .inspect_err(|e| tracing::debug!("a thread's latest reply could not be decrypted: {e}"))
        .unwrap_or(event)
}

#[derive(PartialEq, Eq)]
enum Followed {
    UpToDate,
    AskAgain,
}

struct Reply {
    root: OwnedEventId,
    event: TimelineEvent,
}

struct KnownThread {
    replies: u32,
    latest: Option<TimelineEvent>,
    edit: Option<TimelineEvent>,
    ahead_of_sync: bool,
    summary: Option<ThreadSummary>,
}

impl KnownThread {
    fn show(&mut self, latest: TimelineEvent) {
        self.latest = Some(latest);
        self.edit = None;
        self.summary = None;
    }

    fn is_latest(&self, event_id: &EventId) -> bool {
        self.latest.as_ref().and_then(TimelineEvent::event_id) == Some(event_id)
    }

    async fn summarized(&mut self, room: &Room) -> ThreadSummary {
        if let Some(summary) = &self.summary {
            return summary.clone();
        }
        let latest = match &self.latest {
            Some(latest) => latest_reply(room, latest, self.edit.as_ref()).await,
            None => None,
        };
        let summary = ThreadSummary {
            replies: self.replies,
            latest,
        };
        self.summary = Some(summary.clone());
        summary
    }
}

struct KnownThreads {
    threads: HashMap<OwnedEventId, KnownThread>,
    lists_every_thread: bool,
    counted: HashSet<OwnedEventId>,
    arrived: Vec<Reply>,
    rules: RedactionRules,
}

impl KnownThreads {
    fn in_room(room: &Room) -> Self {
        Self {
            threads: HashMap::new(),
            lists_every_thread: false,
            counted: HashSet::new(),
            arrived: Vec::new(),
            rules: room.clone_info().room_version_rules_or_default().redaction,
        }
    }

    fn take(&mut self, listed: ListedThreads) {
        let ListedThreads { threads, all } = listed;
        self.lists_every_thread = all;
        if all {
            self.threads.clear();
        }
        for ListedThread {
            root,
            replies,
            latest,
            ahead_of_sync,
        } in threads
        {
            let arrived_since = self.arrived_after(&root, latest.as_ref());
            let newest = arrived_since.last().cloned();
            let newer = u32::try_from(arrived_since.len()).unwrap_or(u32::MAX);
            let arrived_meanwhile = latest
                .as_ref()
                .and_then(TimelineEvent::event_id)
                .is_some_and(|latest| self.counted.contains(latest));
            let thread = KnownThread {
                replies: replies.saturating_add(newer),
                latest: newest.or(latest),
                edit: None,
                ahead_of_sync: ahead_of_sync && !arrived_meanwhile,
                summary: None,
            };
            self.threads.insert(root, thread);
        }
        let started_meanwhile: Vec<Reply> = self
            .arrived
            .extract_if(.., |reply| !self.threads.contains_key(&reply.root))
            .collect();
        for reply in started_meanwhile {
            self.count(reply);
        }
        self.arrived.clear();
    }

    fn arrived_after(&self, root: &EventId, latest: Option<&TimelineEvent>) -> Vec<TimelineEvent> {
        let in_thread: Vec<&TimelineEvent> = self
            .arrived
            .iter()
            .filter(|reply| reply.root == root)
            .map(|reply| &reply.event)
            .collect();
        let Some(latest) = latest else {
            return in_thread.into_iter().cloned().collect();
        };
        let after_latest = in_thread
            .iter()
            .position(|event| event.event_id() == latest.event_id())
            .map(|at| at.saturating_add(1));
        match after_latest {
            Some(from) => in_thread.into_iter().skip(from).cloned().collect(),
            None => in_thread
                .into_iter()
                .filter(|event| event.timestamp() > latest.timestamp())
                .cloned()
                .collect(),
        }
    }

    fn follow(&mut self, update: RoomEventCacheUpdate) -> Followed {
        let RoomEventCacheUpdate::UpdateTimelineEvents(TimelineVectorDiffs { diffs, origin }) =
            update
        else {
            return Followed::UpToDate;
        };
        if matches!(origin, EventsOrigin::Pagination) {
            return Followed::UpToDate;
        }
        let mut followed = Followed::UpToDate;
        for diff in diffs {
            let outcome = match diff {
                VectorDiff::Clear => Followed::AskAgain,
                VectorDiff::Set { value, .. } => {
                    self.show_again(value);
                    Followed::UpToDate
                }
                diff => self.arrive(values_of(diff)),
            };
            if outcome == Followed::AskAgain {
                followed = Followed::AskAgain;
            }
        }
        followed
    }

    fn arrive(&mut self, events: Vec<TimelineEvent>) -> Followed {
        let mut followed = Followed::UpToDate;
        for event in events {
            if let Some(root) = extract_thread_root(event.raw()) {
                let new = event
                    .event_id()
                    .is_some_and(|event_id| self.counted.insert(event_id.to_owned()));
                if new {
                    let reply = Reply { root, event };
                    self.arrived.push(Reply {
                        root: reply.root.clone(),
                        event: reply.event.clone(),
                    });
                    if self.count(reply) == Followed::AskAgain {
                        followed = Followed::AskAgain;
                    }
                }
            } else if extract_redaction_target(event.raw(), &self.rules).is_some() {
                if !self.threads.is_empty() {
                    followed = Followed::AskAgain;
                }
            } else {
                self.edit_latest(event);
            }
        }
        followed
    }

    fn count(&mut self, reply: Reply) -> Followed {
        let Reply { root, event } = reply;
        let Some(thread) = self.threads.get_mut(&root) else {
            if !self.lists_every_thread {
                return Followed::AskAgain;
            }
            self.threads.insert(
                root,
                KnownThread {
                    replies: 1,
                    latest: Some(event),
                    edit: None,
                    ahead_of_sync: false,
                    summary: None,
                },
            );
            return Followed::UpToDate;
        };
        if event.event_id().is_some_and(|id| thread.is_latest(id)) {
            thread.ahead_of_sync = false;
        } else if thread.ahead_of_sync {
            return Followed::AskAgain;
        } else {
            thread.replies = thread.replies.saturating_add(1);
            thread.show(event);
        }
        Followed::UpToDate
    }

    fn edit_latest(&mut self, event: TimelineEvent) {
        let Some((RelationType::Replacement, edited)) = extract_relation(event.raw()) else {
            return;
        };
        if let Some(thread) = self
            .threads
            .values_mut()
            .find(|thread| thread.is_latest(&edited))
            && thread.latest.as_ref().and_then(TimelineEvent::sender) == event.sender()
        {
            thread.edit = Some(event);
            thread.summary = None;
        }
    }

    fn show_again(&mut self, event: TimelineEvent) {
        let Some(event_id) = event.event_id().map(ToOwned::to_owned) else {
            return;
        };
        for thread in self.threads.values_mut() {
            if thread.is_latest(&event_id) {
                thread.latest = Some(event);
                thread.summary = None;
                return;
            }
            if let Some(edit) = &mut thread.edit
                && edit.event_id() == Some(&*event_id)
            {
                *edit = event;
                thread.summary = None;
                return;
            }
        }
    }

    fn name_again(&mut self) {
        for thread in self.threads.values_mut() {
            thread.summary = None;
        }
    }

    async fn summaries(&mut self, room: &Room) -> ThreadSummaries {
        let mut summaries = ThreadSummaries::new();
        for (thread_root, thread) in &mut self.threads {
            summaries.insert(thread_root.to_string(), thread.summarized(room).await);
        }
        summaries
    }
}

async fn latest_reply(
    room: &Room,
    latest: &TimelineEvent,
    edit: Option<&TimelineEvent>,
) -> Option<LatestReply> {
    let sender = latest.sender()?;
    let shown = edit.unwrap_or(latest).raw();
    let profile = profile_of_event(shown);
    let preview = preview_from_event(&shown.deserialize().ok()?, profile.as_ref())?;
    Some(LatestReply {
        event_id: latest.event_id()?.to_string(),
        sender: named_member(room, &sender).await,
        profile: preview.profile,
        is_own: sender == room.own_user_id(),
        kind: preview.kind,
        body: preview.body,
    })
}
