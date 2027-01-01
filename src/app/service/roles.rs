use super::AppService;
use crate::app::event::RoleEvent;
use crate::app::role_changes::RoleFailure;
use crate::app::show_toast;
use crate::commands::messages::UserMessage;
use crate::commands::ui::RoleCommand;
use crate::commands::view::{ShownRoles, Toast};
use crate::domain::room::RoomId;
use crate::domain::room_roles::GivenRole;
use crate::domain::user_info::UserId;

impl AppService {
    pub(super) fn handle_role_command(&mut self, command: RoleCommand) {
        match command {
            RoleCommand::OpenMenu { room_id, user_id } => self.open_role_menu(room_id, user_id),
            RoleCommand::CloseMenu => self.role_changes.close_menu(),
            RoleCommand::Give {
                room_id,
                user_id,
                role,
            } => self.give_role(&room_id, &user_id, role),
        }
    }

    fn open_role_menu(&mut self, room_id: RoomId, user_id: UserId) {
        let Some(port) = self.port(|a| &a.leaves) else {
            return;
        };
        let name = self
            .user_info
            .member_name(&room_id, &user_id)
            .or_else(|| self.room_edit.member_name(&room_id, &user_id))
            .unwrap_or_else(|| user_id.to_string());
        self.role_changes
            .open_menu(port, room_id, user_id, name, &self.room_directory);
    }

    fn give_role(&mut self, room_id: &RoomId, user_id: &UserId, role: GivenRole) {
        self.tell_about_role(room_id, user_id, UserMessage::default());
        self.role_changes
            .give(room_id, user_id, role, &self.room_directory);
    }

    pub(super) fn handle_role_event(&mut self, event: RoleEvent) {
        match event {
            RoleEvent::Answered { request, outcome } => {
                let failure = self
                    .role_changes
                    .answered(request, outcome, &self.room_directory);
                if let Some(RoleFailure {
                    room_id,
                    user_id,
                    message,
                }) = failure
                {
                    self.tell_about_role(&room_id, &user_id, message);
                }
            }
            RoleEvent::StandingRead {
                generation,
                standing,
            } => self.role_changes.standing_read(generation, standing),
        }
    }

    fn tell_about_role(&mut self, room_id: &RoomId, user_id: &UserId, message: UserMessage) {
        if self.user_info.shows_member(room_id, user_id) {
            self.user_info.tell(message);
        } else if self.room_edit.shows_roles_of(room_id) {
            self.room_edit.tell_on_roles_page(message);
        } else if message != UserMessage::default() {
            show_toast(self.output.as_ref(), Toast::Error(message));
        }
    }

    pub(super) fn shown_roles(&self, room_id: &RoomId) -> Option<ShownRoles> {
        self.role_changes.shown(room_id, &self.room_directory)
    }

    pub(super) fn follow_roles(&mut self) {
        if self.role_menu_lost_its_opener() {
            self.role_changes.close_menu();
        }
        let port = self.port(|a| &a.room_edit);
        self.role_changes.follow(port, &self.room_directory);
        let Some(room_id) = self.user_info.shown_room() else {
            return;
        };
        let roles = self.shown_roles(room_id);
        self.user_info.follow_roles(roles);
        if self.user_info.person().is_none() {
            self.follow_presence();
        }
    }

    fn role_menu_lost_its_opener(&self) -> bool {
        self.role_changes
            .menu_seat()
            .is_some_and(|(room_id, user_id)| {
                !self.user_info.shows_member(room_id, user_id)
                    && !self.room_edit.shows_roles_of(room_id)
            })
    }
}
