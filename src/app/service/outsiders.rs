use std::sync::Arc;

use super::AppService;
use crate::app::event::OutsiderEvent;
use crate::app::outsiders::{Answered, Outsiders, Target, Targets};
use crate::app::show_toast;
use crate::commands::messages::UserMessage;
use crate::commands::ui::OutsiderCommand;
use crate::commands::view::{OutsiderList, RoomEditPage, Toast};
use crate::domain::outsiders::Decision;
use crate::domain::room::RoomId;
use crate::domain::user_info::UserId;
use crate::ports::matrix::OutsiderPort;

impl AppService {
    pub(super) fn handle_outsider_command(&mut self, command: OutsiderCommand) {
        match command {
            OutsiderCommand::Accept { room_id, user_id } => {
                self.decide_about(room_id, user_id, Decision::Accept);
            }
            OutsiderCommand::Decline { room_id, user_id } => {
                self.decide_about(room_id, user_id, Decision::Decline);
            }
            OutsiderCommand::Unban { room_id, user_id } => {
                self.decide_about(room_id, user_id, Decision::Unban);
            }
            OutsiderCommand::PageRoomRequests => self.with_outsiders(|outsiders, port| {
                outsiders.page(port, OutsiderList::RoomRequests);
            }),
            OutsiderCommand::PageSpaceRequests => self.with_outsiders(|outsiders, port| {
                outsiders.page(port, OutsiderList::SpaceRequests);
            }),
            OutsiderCommand::PageBanned => self.with_outsiders(|outsiders, port| {
                outsiders.page(port, OutsiderList::Banned);
            }),
            OutsiderCommand::FilterBanned(query) => self.with_outsiders(|outsiders, port| {
                outsiders.search_banned(port, query);
            }),
            OutsiderCommand::RetryBanned => self.with_outsiders(Outsiders::retry_banned),
        }
    }

    fn with_outsiders(&mut self, act: impl FnOnce(&mut Outsiders, Arc<dyn OutsiderPort>)) {
        if let Some(port) = self.port(|a| &a.outsiders) {
            act(&mut self.outsiders, port);
        }
    }

    fn decide_about(&mut self, room_id: RoomId, user_id: UserId, decision: Decision) {
        let Some(port) = self.port(|a| &a.outsiders) else {
            return;
        };
        self.tell_about_decision(&room_id, decision, UserMessage::default());
        self.outsiders.decide(port, room_id, user_id, decision);
    }

    pub(super) fn handle_outsider_event(&mut self, event: OutsiderEvent) {
        match event {
            OutsiderEvent::Listed { watch, listed } => self.with_outsiders(|outsiders, port| {
                outsiders.listed(port, watch, listed);
            }),
            OutsiderEvent::AvatarsReady { watch, ready } => {
                self.outsiders.avatars_ready(watch, ready);
            }
            OutsiderEvent::Decided {
                seat,
                request,
                outcome,
            } => {
                if let Some(answered) = self.outsiders.decided(seat, request, outcome) {
                    self.settle_decision(answered);
                }
            }
        }
    }

    fn settle_decision(&mut self, answered: Answered) {
        let Answered {
            room_id,
            decision,
            refusal,
        } = answered;
        if let Some(message) = refusal {
            self.tell_about_decision(&room_id, decision, message);
        } else if decision == Decision::Accept
            && let Some(port) = self.port(|a| &a.room_info)
        {
            self.room_info.members_changed(port, &room_id);
        }
    }

    fn tell_about_decision(&mut self, room_id: &RoomId, decision: Decision, message: UserMessage) {
        let beside_the_requests = decision != Decision::Unban
            && self.outsiders.lists_requests_of(room_id)
            && self.room_info.shown_room() == Some(room_id)
            && self.room_edit.edited_room() != Some(room_id);
        if beside_the_requests {
            self.outsiders.tell_beside_requests(message);
        } else if decision == Decision::Unban {
            self.tell_on_page(room_id, RoomEditPage::Banned, message);
        } else if self.room_directory.space(room_id).is_some() {
            self.tell_on_page(room_id, RoomEditPage::Requests, message);
        } else if message != UserMessage::default() {
            show_toast(self.output.as_ref(), Toast::Error(message));
        }
    }

    pub(super) fn follow_outsiders(&mut self) {
        let edited = self.room_edit.edited_room();
        let targets = Targets {
            room_requests: self
                .selection
                .room
                .as_ref()
                .and_then(|room_id| self.room_target(room_id))
                .filter(|target| target.roles.may_answer_requests()),
            space_requests: edited
                .and_then(|room_id| self.space_target(room_id))
                .filter(|target| target.roles.may_answer_requests()),
            banned: edited.and_then(|room_id| {
                self.room_target(room_id)
                    .or_else(|| self.space_target(room_id))
            }),
        };
        let port = self.port(|a| &a.outsiders);
        self.outsiders.follow(port.as_ref(), targets);
    }

    fn room_target(&self, room_id: &RoomId) -> Option<Target> {
        let room = self.room_directory.room(room_id)?;
        Some(Target {
            room_id: room_id.clone(),
            roles: Arc::clone(&room.roles),
        })
    }

    fn space_target(&self, room_id: &RoomId) -> Option<Target> {
        let space = self.room_directory.space(room_id)?;
        Some(Target {
            room_id: room_id.clone(),
            roles: Arc::clone(&space.roles),
        })
    }
}
