mod queue;

use std::collections::HashMap;
use std::sync::Arc;

use tokio::time::{Instant, sleep_until};

use self::queue::{Queue, Step};
use super::event::{AppEvent, UpgradeEvent};
use super::input::EventSender;
use super::room_directory::Membership;
use super::task_group::TaskGroup;
use crate::commands::view::{UpgradeInvitesStage, UpgradeInvitesView};
use crate::domain::invite_people::InviteResult;
use crate::domain::member_name::NamedUser;
use crate::domain::room::RoomId;
use crate::domain::user_info::UserId;
use crate::ports::matrix::UpgradePort;
use crate::ports::output::AppOutputPort;

const NAMES_SHOWN: usize = 3;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Turn {
    pub(super) room_id: RoomId,
    pub(super) turn: u64,
}

struct Inviting {
    turn: u64,
    queue: Queue,
    stage: UpgradeInvitesStage,
}

pub(super) struct UpgradeInvites {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    tasks: TaskGroup,
    rooms: HashMap<RoomId, Inviting>,
    turns: u64,
    selected: Option<RoomId>,
    finished: i32,
    shown: UpgradeInvitesView,
}

impl UpgradeInvites {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            tasks: TaskGroup::new("upgrade-invites"),
            rooms: HashMap::new(),
            turns: 0,
            selected: None,
            finished: 0,
            shown: UpgradeInvitesView::default(),
        }
    }

    pub(super) fn begin(
        &mut self,
        port: Arc<dyn UpgradePort>,
        room_id: &RoomId,
        people: Vec<NamedUser>,
    ) {
        if people.is_empty() {
            return;
        }
        tracing::info!(%room_id, people = people.len(), "inviting the members of the room this one replaced");
        let inviting = Inviting {
            turn: 0,
            queue: Queue::new(people),
            stage: UpgradeInvitesStage::Inviting,
        };
        self.rooms.insert(room_id.clone(), inviting);
        self.go_on(port, room_id);
    }

    pub(super) fn retry(&mut self, port: Arc<dyn UpgradePort>, room_id: &RoomId) {
        let Some(inviting) = self
            .rooms
            .get_mut(room_id)
            .filter(|inviting| inviting.stage == UpgradeInvitesStage::Failed)
        else {
            tracing::debug!(%room_id, "nobody is left to invite again");
            return;
        };
        inviting.queue = inviting.queue.with_the_uninvited();
        self.go_on(port, room_id);
    }

    pub(super) fn end(&mut self, room_id: &RoomId) {
        if self.rooms.remove(room_id).is_some() {
            tracing::info!(%room_id, "no more invites to the upgraded room");
            self.publish();
        }
    }

    pub(super) fn invited(
        &mut self,
        port: Arc<dyn UpgradePort>,
        turn: &Turn,
        outcome: InviteResult,
    ) -> bool {
        let Some(inviting) = self.inviting(turn) else {
            return false;
        };
        inviting.queue.settle(outcome, Instant::now());
        self.go_on(port, &turn.room_id);
        self.rooms
            .get(&turn.room_id)
            .is_none_or(|inviting| inviting.stage == UpgradeInvitesStage::Failed)
    }

    pub(super) fn rested(&mut self, port: Arc<dyn UpgradePort>, turn: &Turn) {
        if self.inviting(turn).is_some() {
            self.go_on(port, &turn.room_id);
        }
    }

    pub(super) fn show(&mut self, selected: Option<&RoomId>) {
        if self.selected.as_ref() != selected {
            self.selected = selected.cloned();
            self.publish();
        }
    }

    pub(super) fn follow(&mut self, membership: &Membership<'_>) {
        let before = self.rooms.len();
        self.rooms.retain(|room_id, _| membership.has_room(room_id));
        if self.rooms.len() != before {
            self.publish();
        }
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.rooms.clear();
        self.selected = None;
        self.shown = UpgradeInvitesView::default();
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }

    fn inviting(&mut self, turn: &Turn) -> Option<&mut Inviting> {
        self.rooms
            .get_mut(&turn.room_id)
            .filter(|inviting| inviting.turn == turn.turn)
    }

    fn go_on(&mut self, port: Arc<dyn UpgradePort>, room_id: &RoomId) {
        self.turns = self.turns.wrapping_add(1);
        let turn = Turn {
            room_id: room_id.clone(),
            turn: self.turns,
        };
        let Some(inviting) = self.rooms.get_mut(room_id) else {
            return;
        };
        inviting.turn = turn.turn;
        match inviting.queue.step(Instant::now()) {
            Step::Invite(user_id) => {
                inviting.stage = UpgradeInvitesStage::Inviting;
                self.spawn_invite(port, turn, UserId::new(user_id));
            }
            Step::Rest { until, limited } => {
                inviting.stage = if limited {
                    UpgradeInvitesStage::Limited
                } else {
                    UpgradeInvitesStage::Inviting
                };
                self.tasks.spawn_reporting(&self.events, async move {
                    sleep_until(until).await;
                    AppEvent::Upgrade(UpgradeEvent::InvitesRested(turn))
                });
            }
            Step::Done if inviting.queue.uninvited().is_empty() => {
                tracing::info!(%room_id, "invited everyone to the upgraded room");
                self.rooms.remove(room_id);
                if self.selected.as_ref() == Some(room_id) {
                    self.finished = self.finished.wrapping_add(1);
                }
            }
            Step::Done => {
                tracing::warn!(
                    %room_id,
                    people = inviting.queue.uninvited().len(),
                    "some people could not be invited to the upgraded room"
                );
                inviting.stage = UpgradeInvitesStage::Failed;
            }
        }
        self.publish();
    }

    fn spawn_invite(&mut self, port: Arc<dyn UpgradePort>, turn: Turn, user_id: UserId) {
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = port.invite(&turn.room_id, &user_id).await;
            AppEvent::Upgrade(UpgradeEvent::Invited { turn, outcome })
        });
    }

    fn publish(&mut self) {
        let view = self.view();
        if view == self.shown {
            return;
        }
        self.shown = view.clone();
        self.output
            .publish(Box::new(move |state| state.upgrade_invites = view));
    }

    fn view(&self) -> UpgradeInvitesView {
        let Some((room_id, inviting)) = self
            .selected
            .as_ref()
            .and_then(|room_id| self.rooms.get_key_value(room_id))
        else {
            return UpgradeInvitesView {
                finished: self.finished,
                ..UpgradeInvitesView::default()
            };
        };
        let uninvited = inviting.queue.uninvited();
        UpgradeInvitesView {
            room_id: Some(room_id.clone()),
            stage: inviting.stage,
            done: inviting.queue.done(),
            total: inviting.queue.total(),
            uninvited: uninvited.len(),
            names: uninvited
                .iter()
                .take(NAMES_SHOWN)
                .map(NamedUser::shown)
                .collect(),
            finished: self.finished,
        }
    }
}
