use std::sync::atomic::Ordering;

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::DemoAuthed;
use super::timeline_port::send_update;
use crate::adapters::demo::{data, threads};
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessageBody, RichText, TimelineMessage};
use crate::domain::room::RoomId;
use crate::domain::thread::{Conversation, ThreadSummaries};
use crate::domain::timeline::{Arrivals, TimelinePatch, TimelineUpdate};
use crate::error::Result;
use crate::ports::matrix::ThreadsPort;

const ARRIVING_REPLY: &str = "one more thing about this";

#[async_trait]
impl ThreadsPort for DemoAuthed {
    async fn follow_threads(
        &self,
        room_id: &RoomId,
        threads_tx: mpsc::Sender<ThreadSummaries>,
    ) -> Result<()> {
        let mut news = self.thread_news.subscribe();
        threads::pause().await;
        let mut sent = ThreadSummaries::new();
        loop {
            let listed = threads::listed(&self.room_history(room_id));
            if listed != sent {
                if threads_tx.send(listed.clone()).await.is_err() {
                    return Ok(());
                }
                sent = listed;
            }
            tokio::select! {
                changed = news.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                }
                () = threads_tx.closed() => return Ok(()),
            }
        }
    }
}

impl DemoAuthed {
    pub(super) fn tell_thread_news(&self) {
        self.thread_news
            .send_modify(|news| *news = news.wrapping_add(1));
    }

    pub(super) fn history_of(&self, conversation: &Conversation) -> Vec<TimelineMessage> {
        let history = self.room_history(&conversation.room_id);
        match &conversation.thread {
            Some(first_message) => threads::in_thread(history, first_message),
            None => threads::in_room(history),
        }
    }

    pub(super) fn thread_holding(&self, room_id: &RoomId, event_id: &str) -> Option<String> {
        self.room_history(room_id)
            .into_iter()
            .find(|message| message.event_id.as_deref() == Some(event_id))?
            .thread_root
    }

    pub(super) async fn let_a_reply_arrive(&self) {
        let Some((timeline_tx, message)) = self.land_a_reply() else {
            tracing::debug!("demo: no thread to reply in");
            return;
        };
        let arrivals = Arrivals::of([&message]);
        let arrival = TimelineUpdate::Patch {
            patch: Box::new(TimelinePatch::PushBack(message)),
            arrivals,
        };
        send_update(&timeline_tx, arrival).await;
    }

    fn land_a_reply(&self) -> Option<(mpsc::Sender<TimelineUpdate>, TimelineMessage)> {
        let conversation = self.active.lock().ok()?.as_ref()?.conversation.clone();
        let history = self.room_history(&conversation.room_id);
        let first_message = conversation
            .thread
            .clone()
            .or_else(|| threads::newest_thread(&history))?;
        let in_thread = threads::in_thread(history, &first_message);
        let sender = in_thread
            .iter()
            .rev()
            .find(|message| !message.is_own)
            .map(|message| NamedUser::new(message.sender.clone(), message.sender_name.clone()))?;
        let reply = TimelineMessage {
            thread_root: Some(first_message),
            ..data::arrived_message(
                self.sent.fetch_add(1, Ordering::Relaxed),
                &sender,
                MessageBody::Text(RichText::plain(ARRIVING_REPLY.to_owned())),
            )
        };
        let arrived_id = reply.unique_id.clone();
        self.arrived
            .lock()
            .ok()?
            .entry(conversation.room_id.clone())
            .or_default()
            .push(reply);
        self.tell_thread_news();
        let arrived = self
            .history_of(&conversation)
            .into_iter()
            .find(|message| message.unique_id == arrived_id)?;
        let mut guard = self.active.lock().ok()?;
        let active = guard
            .as_mut()
            .filter(|active| active.conversation == conversation)?;
        active.messages.push(arrived.clone());
        Some((active.timeline_tx.clone(), arrived))
    }
}
