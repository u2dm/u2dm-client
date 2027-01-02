mod track;

use std::collections::HashMap;
use std::sync::Arc;

pub(super) use self::track::Target;
use self::track::{Retargeted, Track};
use super::event::{AppEvent, OutsiderEvent};
use super::input::EventSender;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{OutsiderList, OutsidersView, PendingDecision};
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind};
use crate::domain::room::RoomId;
use crate::domain::user_info::UserId;
use crate::error::AppError;
use crate::ports::matrix::OutsiderPort;
use crate::ports::output::AppOutputPort;

pub(super) type Seat = (RoomId, UserId);
type Decisions = HashMap<Seat, Decided>;

struct Decided {
    request: u64,
    event_id: String,
    name: String,
    decision: Decision,
    accepted: bool,
}

impl Decided {
    fn pending(&self) -> PendingDecision {
        PendingDecision::from(self.decision)
    }
}

pub(super) struct Targets {
    pub(super) room_requests: Option<Target>,
    pub(super) space_requests: Option<Target>,
    pub(super) banned: Option<Target>,
}

pub(super) struct Answered {
    pub(super) room_id: RoomId,
    pub(super) decision: Decision,
    pub(super) refusal: Option<UserMessage>,
}

fn refusal(decision: Decision, failure: InviteFailure, name: &str) -> UserMessage {
    let kind = match (decision, failure) {
        (_, InviteFailure::RateLimited(_)) => {
            return UserMessage::new(UserMessageKind::RateLimited);
        }
        (Decision::Accept, InviteFailure::Blocked) => UserMessageKind::InviteBlocked,
        (Decision::Accept, _) => UserMessageKind::AcceptRequestFailed,
        (Decision::Decline, _) => UserMessageKind::DeclineRequestFailed,
        (Decision::Unban, _) => UserMessageKind::UnbanFailed,
    };
    UserMessage::about(kind, &name)
}

pub(super) struct Outsiders {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    actions: TaskGroup,
    tracks: [Track; 3],
    watches: u64,
    decisions: Decisions,
    requests: u64,
    room_error: UserMessage,
}

impl Outsiders {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            actions: TaskGroup::new("outsider-decisions"),
            tracks: [
                Track::new(OutsiderList::RoomRequests, "room-requests"),
                Track::new(OutsiderList::SpaceRequests, "space-requests"),
                Track::new(OutsiderList::Banned, "banned-people"),
            ],
            watches: 0,
            decisions: Decisions::new(),
            requests: 0,
            room_error: UserMessage::default(),
        }
    }

    pub(super) fn follow(&mut self, port: Option<&Arc<dyn OutsiderPort>>, targets: Targets) {
        let Targets {
            room_requests,
            space_requests,
            banned,
        } = targets;
        let mut moved = false;
        for (track, target) in self
            .tracks
            .iter_mut()
            .zip([room_requests, space_requests, banned])
        {
            let retargeted = track.retarget(target.filter(|_| port.is_some()));
            if matches!(retargeted, Retargeted::Unmoved) {
                continue;
            }
            moved = true;
            if track.is(OutsiderList::RoomRequests) && !matches!(retargeted, Retargeted::RolesMoved)
            {
                self.room_error = UserMessage::default();
            }
            if let (Retargeted::Elsewhere(target), Some(port)) = (retargeted, port) {
                self.watches = self.watches.wrapping_add(1);
                track.watch(&self.events, Arc::clone(port), target, self.watches);
            }
        }
        if moved {
            self.settle();
            self.publish();
        }
    }

    pub(super) fn listed(
        &mut self,
        port: Arc<dyn OutsiderPort>,
        watch: u64,
        listed: Result<Vec<Outsider>, AppError>,
    ) {
        let Some(track) = self.tracks.iter_mut().find(|track| track.holds(watch)) else {
            return;
        };
        track.listed(&self.events, port, listed);
        self.settle();
        self.publish();
    }

    pub(super) fn avatars_ready(&mut self, watch: u64, ready: usize) {
        if let Some(track) = self.tracks.iter_mut().find(|track| track.holds(watch)) {
            track.avatars_landed(ready);
            self.publish();
        }
    }

    pub(super) fn page(&mut self, port: Arc<dyn OutsiderPort>, list: OutsiderList) {
        self.change(list, |track, events, _| track.page(events, port));
    }

    pub(super) fn search_banned(&mut self, port: Arc<dyn OutsiderPort>, query: String) {
        self.change(OutsiderList::Banned, |track, events, _| {
            track.search(events, port, query)
        });
    }

    pub(super) fn retry_banned(&mut self, port: Arc<dyn OutsiderPort>) {
        self.watches = self.watches.wrapping_add(1);
        self.change(OutsiderList::Banned, |track, events, watch| {
            track.retry(events, port, watch)
        });
    }

    pub(super) fn decide(
        &mut self,
        port: Arc<dyn OutsiderPort>,
        room_id: RoomId,
        user_id: UserId,
        decision: Decision,
    ) -> bool {
        let Some(person) = self
            .tracks
            .iter()
            .find_map(|track| track.person(&room_id, &user_id, decision))
        else {
            tracing::debug!(%room_id, %user_id, ?decision, "ignoring a decision that is not offered");
            return false;
        };
        let (event_id, name) = (person.event_id.clone(), person.shown());
        let seat = (room_id, user_id);
        if self.decisions.contains_key(&seat) {
            tracing::debug!(room_id = %seat.0, user_id = %seat.1, "the person is already being decided about");
            return false;
        }
        self.requests = self.requests.wrapping_add(1);
        let request = self.requests;
        self.decisions.insert(
            seat.clone(),
            Decided {
                request,
                event_id,
                name,
                decision,
                accepted: false,
            },
        );
        self.publish();
        self.actions.spawn_reporting(&self.events, async move {
            let (room_id, user_id) = &seat;
            let outcome = port.decide(room_id, user_id, decision).await;
            AppEvent::Outsider(OutsiderEvent::Decided {
                seat,
                request,
                outcome,
            })
        });
        true
    }

    pub(super) fn decided(
        &mut self,
        seat: Seat,
        request: u64,
        outcome: InviteResult,
    ) -> Option<Answered> {
        let decided = self
            .decisions
            .get_mut(&seat)
            .filter(|decided| decided.request == request)?;
        let decision = decided.decision;
        let refused = match outcome {
            Ok(()) => {
                decided.accepted = true;
                None
            }
            Err(failure) => Some(refusal(decision, failure, &decided.name)),
        };
        if refused.is_some() {
            self.decisions.remove(&seat);
        }
        self.settle();
        self.publish();
        Some(Answered {
            room_id: seat.0,
            decision,
            refusal: refused,
        })
    }

    pub(super) fn tell_beside_requests(&mut self, message: UserMessage) {
        if self.room_error != message {
            self.room_error = message;
            self.publish();
        }
    }

    pub(super) fn listed_person(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
    ) -> Option<(OutsiderKind, Arc<Outsider>)> {
        self.tracks
            .iter()
            .find_map(|track| track.listed_person(room_id, user_id))
    }

    pub(super) fn lists_requests_of(&self, room_id: &RoomId) -> bool {
        self.tracks.iter().any(|track| {
            track.is(OutsiderList::RoomRequests) && track.follows(room_id, Decision::Accept.about())
        })
    }

    pub(super) async fn restart(&mut self) {
        let [room, space, banned] = &mut self.tracks;
        tokio::join!(
            room.restart(),
            space.restart(),
            banned.restart(),
            self.actions.restart()
        );
        self.decisions.clear();
        self.room_error = UserMessage::default();
    }

    pub(super) async fn shutdown(&mut self) {
        let [room, space, banned] = &mut self.tracks;
        tokio::join!(
            room.shutdown(),
            space.shutdown(),
            banned.shutdown(),
            self.actions.shutdown()
        );
    }

    fn change(
        &mut self,
        list: OutsiderList,
        change: impl FnOnce(&mut Track, &EventSender, u64) -> bool,
    ) {
        let changed = self
            .tracks
            .iter_mut()
            .find(|track| track.is(list))
            .is_some_and(|track| change(track, &self.events, self.watches));
        if changed {
            self.publish();
        }
    }

    fn settle(&mut self) {
        let Self {
            tracks, decisions, ..
        } = self;
        decisions.retain(|(room_id, _), decided| {
            let kind = decided.decision.about();
            !decided.accepted
                || tracks
                    .iter()
                    .any(|track| track.may_still_list(room_id, kind, &decided.event_id))
        });
    }

    fn publish(&self) {
        let [room, space, banned] = &self.tracks;
        let view = OutsidersView {
            room: room.view(&self.decisions),
            asking: room.event_ids(),
            room_error: self.room_error.clone(),
            space: space.view(&self.decisions),
            banned: banned.view(&self.decisions),
        };
        self.output
            .publish(Box::new(move |state| state.outsiders = view));
    }
}
