use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Mutex as StdMutex;

use matrix_sdk::ruma::{EventId, OwnedEventId};

use crate::domain::message::ReplyInfo;

#[derive(Default)]
struct Known {
    by_event: HashMap<OwnedEventId, ReplyInfo>,
    learnt: HashSet<OwnedEventId>,
}

#[derive(Default)]
pub(in crate::adapters::matrix) struct Quotes {
    known: StdMutex<Known>,
}

impl Quotes {
    pub(super) fn keep(&self, event_id: &EventId, quote: &ReplyInfo) {
        if let Ok(mut known) = self.known.lock()
            && known.by_event.get(event_id) != Some(quote)
        {
            known.by_event.insert(event_id.to_owned(), quote.clone());
            known.learnt.insert(event_id.to_owned());
        }
    }

    pub(super) fn kept(&self, event_id: &EventId) -> Option<ReplyInfo> {
        self.known.lock().ok()?.by_event.get(event_id).cloned()
    }

    pub(super) fn holds(&self, event_id: &EventId) -> bool {
        self.known
            .lock()
            .is_ok_and(|known| known.by_event.contains_key(event_id))
    }

    pub(super) fn take_learnt(&self) -> HashSet<OwnedEventId> {
        self.known
            .lock()
            .map(|mut known| mem::take(&mut known.learnt))
            .unwrap_or_default()
    }
}
