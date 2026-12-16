use std::collections::{HashMap, HashSet};
use std::sync::Mutex as StdMutex;
use std::{mem, slice};

use matrix_sdk::send_queue::{LocalEcho, LocalEchoContent, RoomSendQueueUpdate};
use matrix_sdk_base::store::SerializableEventContent;

use crate::adapters::matrix::message_profile::profile_of_content;
use crate::domain::message_profile::MessageProfile;

#[derive(Default)]
struct Learnt {
    by_transaction: HashMap<String, Option<MessageProfile>>,
    changed: HashSet<String>,
}

#[derive(Default)]
pub(in crate::adapters::matrix) struct LocalProfiles {
    learnt: StdMutex<Learnt>,
}

impl LocalProfiles {
    pub(super) fn learn_echoes(&self, echoes: &[LocalEcho]) {
        for echo in echoes {
            if let LocalEchoContent::Event {
                serialized_event, ..
            } = &echo.content
            {
                self.learn(echo.transaction_id.as_str(), serialized_event);
            }
        }
    }

    pub(super) fn learn_update(&self, update: &RoomSendQueueUpdate) {
        match update {
            RoomSendQueueUpdate::NewLocalEvent(echo) => self.learn_echoes(slice::from_ref(echo)),
            RoomSendQueueUpdate::ReplacedLocalEvent {
                transaction_id,
                new_content,
            } => self.learn(transaction_id.as_str(), new_content),
            _ => {}
        }
    }

    pub(super) fn of(&self, transaction_id: &str) -> Option<MessageProfile> {
        let learnt = self.learnt.lock().ok()?;
        learnt.by_transaction.get(transaction_id).cloned().flatten()
    }

    pub(super) fn take_changed(&self) -> HashSet<String> {
        self.learnt
            .lock()
            .map(|mut learnt| mem::take(&mut learnt.changed))
            .unwrap_or_default()
    }

    fn learn(&self, transaction_id: &str, content: &SerializableEventContent) {
        let (raw, _) = content.raw();
        let profile = profile_of_content(raw);
        let Ok(mut learnt) = self.learnt.lock() else {
            return;
        };
        if learnt.by_transaction.get(transaction_id) == Some(&profile) {
            return;
        }
        learnt
            .by_transaction
            .insert(transaction_id.to_owned(), profile);
        learnt.changed.insert(transaction_id.to_owned());
    }
}
