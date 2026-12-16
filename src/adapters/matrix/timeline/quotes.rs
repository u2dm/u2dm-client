use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Mutex as StdMutex;

use matrix_sdk::ruma::{EventId, OwnedEventId};
use matrix_sdk_ui::timeline::TimelineItemContent;

use crate::adapters::matrix::message_profile::StoredProfile;
use crate::domain::member_name::NamedUser;
use crate::domain::message::ReplyInfo;
use crate::domain::message_profile::MessageProfile;

struct KeptQuote {
    shown: ReplyInfo,
    content: TimelineItemContent,
}

#[derive(Default)]
struct Known {
    by_event: HashMap<OwnedEventId, KeptQuote>,
    learnt: HashSet<OwnedEventId>,
    profiles: HashMap<OwnedEventId, Option<MessageProfile>>,
    quoted: HashSet<OwnedEventId>,
    profiles_learnt: HashSet<OwnedEventId>,
    looked_up: HashSet<OwnedEventId>,
    wanted: Vec<OwnedEventId>,
}

#[derive(Default)]
pub(in crate::adapters::matrix) struct Quotes {
    known: StdMutex<Known>,
}

impl Quotes {
    pub(super) fn keep(
        &self,
        event_id: &EventId,
        quote: &ReplyInfo,
        content: &TimelineItemContent,
    ) {
        if let Ok(mut known) = self.known.lock()
            && known.by_event.get(event_id).map(|kept| &kept.shown) != Some(quote)
        {
            let kept = KeptQuote {
                shown: quote.clone(),
                content: content.clone(),
            };
            known.by_event.insert(event_id.to_owned(), kept);
            known.learnt.insert(event_id.to_owned());
        }
    }

    pub(super) fn kept(&self, event_id: &EventId) -> Option<(NamedUser, TimelineItemContent)> {
        let known = self.known.lock().ok()?;
        let kept = known.by_event.get(event_id)?;
        Some((kept.shown.sender.clone(), kept.content.clone()))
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

    pub(super) fn note_profile(&self, event_id: &EventId, profile: Option<&MessageProfile>) {
        let Ok(mut known) = self.known.lock() else {
            return;
        };
        if known
            .profiles
            .get(event_id)
            .is_some_and(|noted| noted.as_ref() == profile)
        {
            return;
        }
        known.profiles.insert(event_id.to_owned(), profile.cloned());
        if known.quoted.contains(event_id) {
            known.profiles_learnt.insert(event_id.to_owned());
        }
    }

    pub(super) fn profile_of_quoted(&self, event_id: &EventId) -> Option<MessageProfile> {
        let mut known = self.known.lock().ok()?;
        known.quoted.insert(event_id.to_owned());
        if let Some(noted) = known.profiles.get(event_id) {
            return noted.clone();
        }
        if known.looked_up.insert(event_id.to_owned()) {
            known.wanted.push(event_id.to_owned());
        }
        None
    }

    pub(super) fn take_wanted_profiles(&self) -> Vec<OwnedEventId> {
        self.known
            .lock()
            .map(|mut known| mem::take(&mut known.wanted))
            .unwrap_or_default()
    }

    pub(super) fn learn_stored(&self, event_id: &EventId, stored: StoredProfile) {
        match stored {
            StoredProfile::Read(profile) => self.note_profile(event_id, profile.as_ref()),
            StoredProfile::Undecrypted => {
                if let Ok(mut known) = self.known.lock() {
                    known.looked_up.remove(event_id);
                }
            }
        }
    }

    pub(super) fn take_learnt_profiles(&self) -> HashSet<OwnedEventId> {
        self.known
            .lock()
            .map(|mut known| mem::take(&mut known.profiles_learnt))
            .unwrap_or_default()
    }
}
