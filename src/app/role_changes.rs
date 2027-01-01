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
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::{Permission, PermissionGroups, PermissionLevel};
use crate::domain::room_roles::{GivenRole, PowerLevel, RoomRoles};
use crate::domain::user_info::UserId;
use crate::ports::matrix::{LeavePort, RoomEditPort};
use crate::ports::output::AppOutputPort;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    OfPerson(PowerLevel),
    OfPermission(PermissionLevel),
}

#[derive(Clone)]
enum Wanted {
    Role {
        user_id: UserId,
        name: String,
        role: GivenRole,
    },
    Permission {
        permission: Permission,
        role: MemberRole,
    },
}

impl Wanted {
    fn level_in(&self, roles: &RoomRoles) -> Level {
        match self {
            Self::Role { user_id, .. } => Level::OfPerson(roles.level_of(user_id)),
            Self::Permission { permission, .. } => {
                Level::OfPermission(roles.permissions.level(*permission))
            }
        }
    }

    fn target_in(&self, roles: &RoomRoles) -> Level {
        match self {
            Self::Role { role, .. } => Level::OfPerson(PowerLevel::from(*role)),
            Self::Permission { role, .. } => {
                Level::OfPermission(PermissionLevel::at(roles.level_requiring(*role)))
            }
        }
    }

    async fn write(&self, port: &dyn RoomEditPort, room_id: &RoomId) -> ActionOutcome {
        match self {
            Self::Role { user_id, role, .. } => ActionOutcome::of(
                port.give_role(room_id, user_id, *role).await,
                |e| tracing::warn!(%room_id, %user_id, ?role, "failed to change the role: {e}"),
            ),
            Self::Permission { permission, role } => ActionOutcome::of(
                port.require_role(room_id, *permission, *role).await,
                |e| tracing::warn!(%room_id, ?permission, ?role, "failed to change the permission: {e}"),
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    Sent { request: u64, before: Level },
    Accepted { before: Level },
}

struct Change {
    room_id: RoomId,
    wanted: Wanted,
    stage: Stage,
}

impl Change {
    fn is(&self, sent: u64) -> bool {
        matches!(self.stage, Stage::Sent { request, .. } if request == sent)
    }

    fn is_shown_by(&self, roles: &RoomRoles) -> bool {
        let level = self.wanted.level_in(roles);
        level == self.wanted.target_in(roles)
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

fn kind_of(room_id: &RoomId, directory: &RoomDirectory) -> RoomKind {
    if directory.room(room_id).is_some() {
        RoomKind::Room
    } else {
        RoomKind::Space
    }
}

pub(super) enum RoleFailure {
    OfPerson {
        room_id: RoomId,
        user_id: UserId,
        message: UserMessage,
    },
    OfPermission {
        room_id: RoomId,
        message: UserMessage,
    },
}

fn failure_of(room_id: RoomId, wanted: Wanted, directory: &RoomDirectory) -> RoleFailure {
    match wanted {
        Wanted::Role { user_id, name, .. } => {
            let yours = directory
                .roles(&room_id)
                .is_some_and(|roles| roles.own == user_id);
            let message = if yours {
                UserMessage::new(UserMessageKind::OwnRoleChangeFailed)
            } else {
                UserMessage::about(UserMessageKind::RoleChangeFailed, &name)
            };
            RoleFailure::OfPerson {
                room_id,
                user_id,
                message,
            }
        }
        Wanted::Permission { .. } => {
            let name = directory.joined_name(&room_id).unwrap_or_default();
            RoleFailure::OfPermission {
                message: UserMessage::about(UserMessageKind::PermissionChangeFailed, &name),
                room_id,
            }
        }
    }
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
        let offered = !self.changes_role(room_id, user_id)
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
        self.enqueue(
            room_id,
            Wanted::Role {
                user_id: user_id.clone(),
                name,
                role,
            },
        );
        self.close_menu();
    }

    pub(super) fn require(
        &mut self,
        room_id: &RoomId,
        permission: Permission,
        role: MemberRole,
        directory: &RoomDirectory,
    ) {
        let listed = PermissionGroups::of(kind_of(room_id, directory))
            .all()
            .any(|known| known == permission);
        let offered = listed
            && !self.changes_permission(room_id, permission)
            && directory
                .roles(room_id)
                .is_some_and(|roles| roles.offers_to_require(permission, role));
        if !offered {
            tracing::debug!(%room_id, ?permission, ?role, "ignoring a permission that is not offered");
            return;
        }
        self.enqueue(room_id, Wanted::Permission { permission, role });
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
                    room_id, wanted, ..
                } = self.changes.remove(at);
                Some(failure_of(room_id, wanted, directory))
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
                .is_some_and(|roles| !change.is_shown_by(roles))
        });
        if let Some(port) = port {
            for at in self.due() {
                self.send(Arc::clone(&port), at, directory);
            }
        }
        self.follow_menu(directory);
    }

    pub(super) fn shown(&self, room_id: &RoomId, directory: &RoomDirectory) -> Option<ShownRoles> {
        let mut shown = ShownRoles {
            present: Arc::clone(directory.roles(room_id)?),
            changing: Vec::new(),
            requiring: Vec::new(),
        };
        for wanted in self.wanted_in(room_id) {
            match wanted {
                Wanted::Role { user_id, role, .. } => shown.changing.push((user_id.clone(), *role)),
                Wanted::Permission { permission, role } => {
                    shown.requiring.push((*permission, *role));
                }
            }
        }
        Some(shown)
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

    fn enqueue(&mut self, room_id: &RoomId, wanted: Wanted) {
        self.changes.push(Change {
            room_id: room_id.clone(),
            wanted,
            stage: Stage::Waiting,
        });
    }

    fn wanted_in(&self, room_id: &RoomId) -> impl Iterator<Item = &Wanted> {
        self.changes
            .iter()
            .filter(move |change| change.room_id == *room_id)
            .map(|change| &change.wanted)
    }

    fn changes_role(&self, room_id: &RoomId, person: &UserId) -> bool {
        self.wanted_in(room_id)
            .any(|wanted| matches!(wanted, Wanted::Role { user_id, .. } if user_id == person))
    }

    fn changes_permission(&self, room_id: &RoomId, sought: Permission) -> bool {
        self.wanted_in(room_id).any(
            |wanted| matches!(wanted, Wanted::Permission { permission, .. } if *permission == sought),
        )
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
            before: change.wanted.level_in(roles),
        };
        let (room_id, wanted) = (change.room_id.clone(), change.wanted.clone());
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = wanted.write(port.as_ref(), &room_id).await;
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
            (roles.offers_any(&menu.user_id) && !self.changes_role(&menu.room_id, &menu.user_id))
                .then(|| RoleMenuTarget {
                    room_id: menu.room_id.clone(),
                    kind: kind_of(&menu.room_id, directory),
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
