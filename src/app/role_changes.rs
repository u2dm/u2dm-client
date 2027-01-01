use std::sync::Arc;

use super::event::{ActionOutcome, AppEvent, RoleEvent};
use super::input::EventSender;
use super::room_directory::RoomDirectory;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{OnlyAdminCheck, RoleMenuTarget, ShownRoles};
use crate::domain::departure::AdminStanding;
use crate::domain::room::RoomId;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_roles::{GivenRole, PowerLevel};
use crate::domain::user_info::UserId;
use crate::ports::matrix::{LeavePort, RoomEditPort};
use crate::ports::output::AppOutputPort;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    Sent { request: u64, before: PowerLevel },
    Accepted { before: PowerLevel },
}

struct Change {
    room_id: RoomId,
    user_id: UserId,
    name: String,
    role: GivenRole,
    stage: Stage,
}

impl Change {
    fn is(&self, sent: u64) -> bool {
        matches!(self.stage, Stage::Sent { request, .. } if request == sent)
    }

    fn is_shown_by(&self, level: PowerLevel) -> bool {
        level == PowerLevel::from(self.role)
            || matches!(self.stage, Stage::Accepted { before } if level != before)
    }
}

struct OpenMenu {
    generation: u64,
    room_id: RoomId,
    user_id: UserId,
    name: String,
    only_admin: OnlyAdminCheck,
}

pub(super) struct RoleFailure {
    pub(super) room_id: RoomId,
    pub(super) user_id: UserId,
    pub(super) message: UserMessage,
}

pub(super) struct RoleChanges {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    writing: TaskGroup,
    checking: TaskGroup,
    requests: u64,
    changes: Vec<Change>,
    menu: Option<OpenMenu>,
    shown_menu: Option<RoleMenuTarget>,
}

impl RoleChanges {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            writing: TaskGroup::new("role-changes"),
            checking: TaskGroup::new("role-menu"),
            requests: 0,
            changes: Vec::new(),
            menu: None,
            shown_menu: None,
        }
    }

    pub(super) fn open_menu(
        &mut self,
        port: Arc<dyn LeavePort>,
        room_id: RoomId,
        user_id: UserId,
        name: String,
        directory: &RoomDirectory,
    ) {
        self.checking.cancel_and_detach();
        self.requests = self.requests.wrapping_add(1);
        let generation = self.requests;
        let yours = directory
            .roles(&room_id)
            .is_some_and(|roles| roles.own == user_id);
        if yours {
            self.check_other_admins(port, room_id.clone(), generation);
        }
        self.menu = Some(OpenMenu {
            generation,
            room_id,
            user_id,
            name,
            only_admin: if yours {
                OnlyAdminCheck::Checking
            } else {
                OnlyAdminCheck::NotOnlyAdmin
            },
        });
    }

    pub(super) fn menu_seat(&self) -> Option<(&RoomId, &UserId)> {
        self.menu
            .as_ref()
            .map(|menu| (&menu.room_id, &menu.user_id))
    }

    pub(super) fn close_menu(&mut self) {
        self.menu = None;
        self.checking.cancel_and_detach();
    }

    pub(super) fn standing_read(&mut self, generation: u64, standing: Option<AdminStanding>) {
        if let Some(menu) = self
            .menu
            .as_mut()
            .filter(|menu| menu.generation == generation)
        {
            menu.only_admin = match standing {
                Some(AdminStanding::OnlyAdmin) => OnlyAdminCheck::OnlyAdmin,
                Some(AdminStanding::NotOnlyAdmin) | None => OnlyAdminCheck::NotOnlyAdmin,
            };
        }
    }

    pub(super) fn give(
        &mut self,
        room_id: &RoomId,
        user_id: &UserId,
        role: GivenRole,
        directory: &RoomDirectory,
    ) {
        let offered = !self.changes(room_id, user_id)
            && directory
                .roles(room_id)
                .is_some_and(|roles| roles.offers(user_id, role));
        if !offered {
            tracing::debug!(%room_id, %user_id, ?role, "ignoring a role that is not offered");
            return;
        }
        let name = self
            .menu
            .as_ref()
            .filter(|menu| menu.room_id == *room_id && menu.user_id == *user_id)
            .map_or_else(|| user_id.to_string(), |menu| menu.name.clone());
        self.changes.push(Change {
            room_id: room_id.clone(),
            user_id: user_id.clone(),
            name,
            role,
            stage: Stage::Waiting,
        });
        self.close_menu();
    }

    pub(super) fn answered(
        &mut self,
        request: u64,
        outcome: ActionOutcome,
        directory: &RoomDirectory,
    ) -> Option<RoleFailure> {
        let at = self.changes.iter().position(|change| change.is(request))?;
        match outcome {
            ActionOutcome::Done => {
                let change = self.changes.get_mut(at)?;
                if let Stage::Sent { before, .. } = change.stage {
                    change.stage = Stage::Accepted { before };
                }
                None
            }
            ActionOutcome::Failed => {
                let Change {
                    room_id,
                    user_id,
                    name,
                    ..
                } = self.changes.remove(at);
                let yours = directory
                    .roles(&room_id)
                    .is_some_and(|roles| roles.own == user_id);
                let message = if yours {
                    UserMessage::new(UserMessageKind::OwnRoleChangeFailed)
                } else {
                    UserMessage::about(UserMessageKind::RoleChangeFailed, &name)
                };
                Some(RoleFailure {
                    room_id,
                    user_id,
                    message,
                })
            }
        }
    }

    pub(super) fn follow(
        &mut self,
        port: Option<Arc<dyn RoomEditPort>>,
        directory: &RoomDirectory,
    ) {
        self.changes.retain(|change| {
            directory
                .roles(&change.room_id)
                .is_some_and(|roles| !change.is_shown_by(roles.level_of(&change.user_id)))
        });
        if let Some(port) = port {
            for at in self.due() {
                self.send(Arc::clone(&port), at, directory);
            }
        }
        self.follow_menu(directory);
    }

    pub(super) fn shown(&self, room_id: &RoomId, directory: &RoomDirectory) -> Option<ShownRoles> {
        Some(ShownRoles {
            present: Arc::clone(directory.roles(room_id)?),
            changing: self
                .changes
                .iter()
                .filter(|change| change.room_id == *room_id)
                .map(|change| (change.user_id.clone(), change.role))
                .collect(),
        })
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(self.writing.restart(), self.checking.restart());
        self.changes.clear();
        self.menu = None;
        self.shown_menu = None;
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(self.writing.shutdown(), self.checking.shutdown());
    }

    fn changes(&self, room_id: &RoomId, user_id: &UserId) -> bool {
        self.changes
            .iter()
            .any(|change| change.room_id == *room_id && change.user_id == *user_id)
    }

    fn due(&self) -> Vec<usize> {
        let first_in = |room_id: &RoomId| {
            self.changes
                .iter()
                .position(|change| change.room_id == *room_id)
        };
        self.changes
            .iter()
            .enumerate()
            .filter(|(at, change)| {
                change.stage == Stage::Waiting && first_in(&change.room_id) == Some(*at)
            })
            .map(|(at, _)| at)
            .collect()
    }

    fn send(&mut self, port: Arc<dyn RoomEditPort>, at: usize, directory: &RoomDirectory) {
        let Some(change) = self.changes.get_mut(at) else {
            return;
        };
        let Some(roles) = directory.roles(&change.room_id) else {
            return;
        };
        self.requests = self.requests.wrapping_add(1);
        let request = self.requests;
        change.stage = Stage::Sent {
            request,
            before: roles.level_of(&change.user_id),
        };
        let (room_id, user_id, role) =
            (change.room_id.clone(), change.user_id.clone(), change.role);
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = ActionOutcome::of(
                port.give_role(&room_id, &user_id, role).await,
                |e| tracing::warn!(%room_id, %user_id, ?role, "failed to change the role: {e}"),
            );
            AppEvent::Role(RoleEvent::Answered { request, outcome })
        });
    }

    fn check_other_admins(&mut self, port: Arc<dyn LeavePort>, room_id: RoomId, generation: u64) {
        self.checking.spawn_reporting(&self.events, async move {
            let standing = port
                .admin_standing(&room_id)
                .await
                .inspect_err(
                    |e| tracing::debug!(%room_id, "could not tell who else manages the room: {e}"),
                )
                .ok();
            AppEvent::Role(RoleEvent::StandingRead {
                generation,
                standing,
            })
        });
    }

    fn follow_menu(&mut self, directory: &RoomDirectory) {
        let target = self.menu.as_ref().and_then(|menu| {
            let roles = directory.roles(&menu.room_id)?;
            (roles.offers_any(&menu.user_id) && !self.changes(&menu.room_id, &menu.user_id)).then(
                || RoleMenuTarget {
                    room_id: menu.room_id.clone(),
                    kind: if directory.room(&menu.room_id).is_some() {
                        RoomKind::Room
                    } else {
                        RoomKind::Space
                    },
                    user_id: menu.user_id.clone(),
                    name: menu.name.clone(),
                    roles: Arc::clone(roles),
                    only_admin: menu.only_admin,
                },
            )
        });
        if target.is_none() && self.menu.is_some() {
            tracing::debug!("no role is left to offer, closing the role menu");
            self.close_menu();
        }
        if self.shown_menu != target {
            self.shown_menu.clone_from(&target);
            self.output
                .publish(Box::new(move |state| state.role_menu = target));
        }
    }
}
