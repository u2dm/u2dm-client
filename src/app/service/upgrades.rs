use std::sync::Arc;

use super::AppService;
use crate::app::event::UpgradeEvent;
use crate::app::upgrade_invites::Turn;
use crate::app::upgrades::{Order, Replaced, Replacement, Toward, UpgradeJoined};
use crate::commands::ui::UpgradeCommand;
use crate::commands::view::RoomEditPage;
use crate::domain::invite_people::InviteResult;
use crate::domain::room::RoomId;
use crate::domain::timeline::TimelineFocus;

impl AppService {
    pub(super) fn handle_upgrade_command(&mut self, command: &UpgradeCommand) {
        match command {
            UpgradeCommand::JoinSuccessor(room_id) => {
                self.join_upgrade_link(room_id, Toward::Successor);
            }
            UpgradeCommand::JoinPredecessor(room_id) => {
                self.join_upgrade_link(room_id, Toward::Predecessor);
            }
            UpgradeCommand::RetryInvites(room_id) => {
                if let Some(port) = self.port(|a| &a.upgrades) {
                    self.upgrade_invites.retry(port, room_id);
                }
            }
            UpgradeCommand::EndInvites(room_id) => self.end_upgrade_invites(room_id),
        }
    }

    pub(super) async fn handle_upgrade(&mut self, event: UpgradeEvent) {
        match event {
            UpgradeEvent::JoinSettled(joined) => self.settle_upgrade_join(joined).await,
            UpgradeEvent::Replaced(replaced) => self.settle_replacement(*replaced).await,
            UpgradeEvent::Invited { turn, outcome } => self.settle_upgrade_invite(&turn, outcome),
            UpgradeEvent::InvitesRested(turn) => {
                if let Some(port) = self.port(|a| &a.upgrades) {
                    self.upgrade_invites.rested(port, &turn);
                }
            }
        }
    }

    pub(super) fn join_upgrade_link(&mut self, room_id: &RoomId, toward: Toward) {
        let Some(port) = self.port(|a| &a.upgrades) else {
            return;
        };
        let membership = self.room_directory.membership();
        self.upgrades
            .join(port, toward, self.room_directory.room(room_id), &membership);
        self.refresh_upgrades();
    }

    pub(super) async fn settle_upgrade_join(&mut self, joined: UpgradeJoined) {
        let membership = self.room_directory.membership();
        let arrival = self
            .upgrades
            .settled(joined, &membership, self.selection.room.as_ref());
        self.open_upgraded(arrival).await;
    }

    pub(super) async fn follow_upgrades(&mut self) {
        let membership = self.room_directory.membership();
        let arrival = self
            .upgrades
            .follow(&membership, self.selection.room.as_ref());
        self.open_upgraded(arrival).await;
    }

    async fn open_upgraded(&mut self, arrival: Option<RoomId>) {
        match arrival {
            Some(room_id) => self.select_room(room_id).await,
            None => self.refresh_upgrades(),
        }
    }

    pub(super) fn refresh_upgrades(&mut self) {
        let selected = self
            .selection
            .room
            .as_ref()
            .and_then(|room_id| self.room_directory.room(room_id));
        let membership = self.room_directory.membership();
        self.upgrades.refresh(selected, &membership);
        self.upgrade_invites.show(self.selection.room.as_ref());
    }

    pub(super) fn upgrade_room(&mut self, room_id: &RoomId, invites_members: bool) {
        let Some(running) = self.held_session.running() else {
            return;
        };
        let upgrades = Arc::clone(&running.upgrades);
        let members = Arc::clone(&running.room_info);
        let own = running.session.user_id.clone();
        let Some((version, name)) = self.room_edit.begin_upgrade(room_id) else {
            tracing::debug!(%room_id, "no upgrade is offered for the room");
            return;
        };
        let spaces = self
            .room_directory
            .parents_of(room_id)
            .filter(|space| self.room_directory.space_powers(space).add_children)
            .collect();
        let order = Order {
            room_id: room_id.clone(),
            name,
            version,
            spaces,
            own,
            invites_members,
        };
        self.upgrades.replace(upgrades, members, order);
        self.refresh_upgrades();
    }

    async fn settle_replacement(&mut self, replaced: Replaced) {
        let room_id = replaced.room_id.clone();
        let directory = &self.room_directory;
        let refusal = self.upgrades.replaced(replaced, |space| {
            directory
                .space_name(space)
                .map_or_else(|| space.to_string(), str::to_owned)
        });
        if let Some(refusal) = refusal {
            self.tell_on_page(&room_id, RoomEditPage::Version, refusal);
        }
        self.follow_replacements().await;
    }

    pub(super) async fn follow_replacements(&mut self) {
        loop {
            let membership = self.room_directory.membership();
            self.upgrade_invites.follow(&membership);
            let Some(replacement) = self.upgrades.replacement(&membership) else {
                break;
            };
            self.open_replacement(replacement).await;
        }
        self.refresh_upgrades();
    }

    async fn open_replacement(&mut self, replacement: Replacement) {
        let Replacement { from, to, people } = replacement;
        tracing::info!(%from, %to, "the upgraded room is listed");
        if self.room_edit.edited_room() == Some(&from) {
            self.room_edit.close();
        }
        if let Some(port) = self.port(|a| &a.upgrades) {
            self.upgrade_invites.begin(port, &to, people);
        }
        if self.selection.room.as_ref() == Some(&from) {
            self.open_linked_room(to, TimelineFocus::ReadPosition).await;
        }
    }

    fn settle_upgrade_invite(&mut self, turn: &Turn, outcome: InviteResult) {
        let Some(port) = self.port(|a| &a.upgrades) else {
            return;
        };
        if self.upgrade_invites.invited(port, turn, outcome) {
            self.refetch_members_of(&turn.room_id);
        }
    }

    fn end_upgrade_invites(&mut self, room_id: &RoomId) {
        self.upgrade_invites.end(room_id);
        self.refetch_members_of(room_id);
    }

    fn refetch_members_of(&mut self, room_id: &RoomId) {
        if let Some(port) = self.port(|a| &a.room_info) {
            self.room_info.members_changed(port, room_id);
        }
    }
}
