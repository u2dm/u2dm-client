use std::collections::VecDeque;
use std::mem;
use std::time::Duration;

use tokio::time::Instant;

use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::member_name::NamedUser;

const UNSPECIFIED_LIMIT: Duration = Duration::from_secs(5);
const AFTER_A_FAILURE: Duration = Duration::from_secs(5);
const LONG_REST: Duration = Duration::from_secs(10);
const MOST_TRIES: u32 = 3;

struct Waiting {
    person: NamedUser,
    ready_at: Option<Instant>,
    limited: bool,
    failures: u32,
}

impl Waiting {
    const fn new(person: NamedUser) -> Self {
        Self {
            person,
            ready_at: None,
            limited: false,
            failures: 0,
        }
    }

    fn is_ready(&self, now: Instant) -> bool {
        self.ready_at.is_none_or(|ready_at| ready_at <= now)
    }
}

pub(super) enum Step {
    Invite(String),
    Rest { until: Instant, limited: bool },
    Done,
}

pub(super) struct Queue {
    total: usize,
    waiting: VecDeque<Waiting>,
    asked: Option<Waiting>,
    uninvited: Vec<NamedUser>,
    just_limited: bool,
    limited_until: Option<Instant>,
}

impl Queue {
    pub(super) fn new(people: Vec<NamedUser>) -> Self {
        Self {
            total: people.len(),
            waiting: people.into_iter().map(Waiting::new).collect(),
            asked: None,
            uninvited: Vec::new(),
            just_limited: false,
            limited_until: None,
        }
    }

    pub(super) fn with_the_uninvited(&self) -> Self {
        Self::new(self.uninvited.clone())
    }

    pub(super) const fn total(&self) -> usize {
        self.total
    }

    pub(super) fn done(&self) -> usize {
        self.total
            .saturating_sub(self.waiting.len())
            .saturating_sub(usize::from(self.asked.is_some()))
    }

    pub(super) fn uninvited(&self) -> &[NamedUser] {
        &self.uninvited
    }

    pub(super) fn step(&mut self, now: Instant) -> Step {
        if let Some(until) = self.limited_until.filter(|until| *until > now) {
            return rest(until, true, now);
        }
        self.limited_until = None;
        let ready = self.waiting.iter().position(|next| next.is_ready(now));
        if let Some(next) = ready.and_then(|index| self.waiting.remove(index)) {
            let user_id = next.person.user_id.clone();
            self.asked = Some(next);
            return Step::Invite(user_id);
        }
        let soonest = self
            .waiting
            .iter()
            .filter_map(|next| Some((next.ready_at?, next.limited)))
            .min();
        match soonest {
            Some((until, limited)) => rest(until, limited, now),
            None => Step::Done,
        }
    }

    pub(super) fn settle(&mut self, outcome: InviteResult, now: Instant) {
        let Some(mut asked) = self.asked.take() else {
            return;
        };
        let limited_before = mem::take(&mut self.just_limited);
        match outcome {
            Ok(()) => {}
            Err(InviteFailure::RateLimited(wait)) => {
                let until = now + wait.unwrap_or(UNSPECIFIED_LIMIT);
                self.just_limited = true;
                if limited_before {
                    self.limited_until = Some(until);
                }
                asked.ready_at = Some(until);
                asked.limited = true;
                self.waiting.push_front(asked);
            }
            Err(InviteFailure::Failed) if asked.failures + 1 < MOST_TRIES => {
                asked.failures += 1;
                asked.ready_at = Some(now + AFTER_A_FAILURE);
                asked.limited = false;
                self.waiting.push_back(asked);
            }
            Err(InviteFailure::Blocked | InviteFailure::Refused | InviteFailure::Failed) => {
                self.uninvited.push(asked.person);
            }
        }
    }
}

fn rest(until: Instant, limited: bool, now: Instant) -> Step {
    Step::Rest {
        until,
        limited: limited && until.duration_since(now) >= LONG_REST,
    }
}
