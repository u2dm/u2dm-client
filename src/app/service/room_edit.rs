use std::sync::Arc;

use super::AppService;
use crate::app::event::RoomEditEvent;
use crate::app::room_edit::{
    Detail, EditPorts, FormPorts, ListedRoom, OfferedSpace, PagePorts, RoomEdit,
};
use crate::commands::ui::RoomEditCommand;
use crate::commands::view::RoomEditPage;
use crate::domain::room::RoomId;
use crate::domain::room_addresses::AddressChange;
use crate::domain::user_info::server_part;
use crate::ports::matrix::{RoomAddressPort, RoomEditPort, RoomInfoPort};

impl AppService {
    pub(super) fn handle_room_edit_command(&mut self, command: RoomEditCommand) {
        match command {
            RoomEditCommand::Open(room_id) => self.edit_room(&room_id),
            RoomEditCommand::Cancel => self.room_edit.close(),
            RoomEditCommand::Pick(picture) => self.room_edit.pick(picture),
            RoomEditCommand::Remove(picture) => self.room_edit.remove(picture),
            RoomEditCommand::Save {
                room_id,
                name,
                topic,
            } => self.save_room_edit(&room_id, &name, &topic),
            RoomEditCommand::Admit { room_id, policy } => {
                self.with_settings(|edit, port| edit.admit(port, &room_id, policy));
            }
            RoomEditCommand::AdmitSpace {
                room_id,
                space_id,
                admitted,
            } => self.with_settings(|edit, port| {
                edit.admit_space(port, &room_id, &space_id, admitted);
            }),
            RoomEditCommand::LetOthersAsk {
                room_id,
                others_ask,
            } => self.with_settings(|edit, port| {
                edit.let_others_ask(port, &room_id, others_ask);
            }),
            RoomEditCommand::ShowPage(page) => self.show_room_edit_page(page),
            RoomEditCommand::RetryAddresses => {
                self.with_addresses(RoomEdit::load_addresses);
            }
            RoomEditCommand::AddAddress { room_id, typed } => {
                self.with_addresses(|edit, port| edit.add_address(port, &room_id, &typed));
            }
            RoomEditCommand::PublishAddress { room_id, alias } => {
                self.change_address(&room_id, AddressChange::Publish(alias));
            }
            RoomEditCommand::MakeMainAddress { room_id, alias } => {
                self.change_address(&room_id, AddressChange::MakeMain(alias));
            }
            RoomEditCommand::RemoveAddress { room_id, alias } => {
                self.change_address(&room_id, AddressChange::Remove(alias));
            }
            RoomEditCommand::ListInDirectory { room_id, listed } => {
                self.with_addresses(|edit, port| edit.list_in_directory(port, &room_id, listed));
            }
            RoomEditCommand::ShareHistory { room_id, readers } => {
                self.with_settings(|edit, port| edit.share_history(port, &room_id, readers));
            }
            RoomEditCommand::TurnOnEncryption(room_id) => {
                self.with_settings(|edit, port| edit.turn_on_encryption(port, &room_id));
            }
            RoomEditCommand::PageMembers => self.with_members(RoomEdit::page_members),
            RoomEditCommand::RetryMembers => self.with_members(RoomEdit::retry_members),
            RoomEditCommand::FilterMembers(query) => {
                self.with_members(|edit, port| edit.filter_members(port, query));
            }
            RoomEditCommand::RequireRole {
                room_id,
                permission,
                role,
            } => self.require_role(&room_id, permission, role),
            RoomEditCommand::Upgrade {
                room_id,
                invites_members,
            } => self.upgrade_room(&room_id, invites_members),
        }
    }

    fn with_settings(&mut self, act: impl FnOnce(&mut RoomEdit, Arc<dyn RoomEditPort>)) {
        if let Some(port) = self.port(|a| &a.room_edit) {
            act(&mut self.room_edit, port);
        }
    }

    fn with_addresses(&mut self, act: impl FnOnce(&mut RoomEdit, Arc<dyn RoomAddressPort>)) {
        if let Some(port) = self.port(|a| &a.room_addresses) {
            act(&mut self.room_edit, port);
        }
    }

    fn with_members(&mut self, act: impl FnOnce(&mut RoomEdit, Arc<dyn RoomInfoPort>)) {
        if let Some(port) = self.port(|a| &a.room_info) {
            act(&mut self.room_edit, port);
        }
    }

    fn show_room_edit_page(&mut self, page: RoomEditPage) {
        let (Some(addresses), Some(members)) = (
            self.port(|a| &a.room_addresses),
            self.port(|a| &a.room_info),
        ) else {
            return;
        };
        self.room_edit
            .show_page(PagePorts { addresses, members }, page);
    }

    fn change_address(&mut self, room_id: &RoomId, change: AddressChange) {
        self.with_addresses(|edit, port| edit.change_address(port, room_id, change));
    }

    pub(super) fn follow_admitted_spaces(&mut self) {
        let Some((room_id, named)) = self.room_edit.edited_access() else {
            return;
        };
        let parents: Vec<RoomId> = self.room_directory.parents_of(room_id).collect();
        let others = named.iter().filter(|id| !parents.contains(*id)).cloned();
        let offered = parents
            .iter()
            .cloned()
            .chain(others)
            .map(|id| OfferedSpace {
                name: self.room_directory.joined_name(&id).map(str::to_owned),
                id,
            })
            .collect();
        self.room_edit.offer_spaces(offered);
    }

    pub(super) fn follow_edited_room(&mut self) {
        let listed = self
            .room_edit
            .edited_room()
            .and_then(|room_id| self.listed_room(room_id));
        let port = self.port(|a| &a.room_info);
        self.room_edit.follow_room(port, listed);
    }

    fn listed_room(&self, room_id: &RoomId) -> Option<ListedRoom> {
        let roles = self.shown_roles(room_id)?;
        if let Some(room) = self.room_directory.room(room_id) {
            let in_your_call = self.calls.joined_room() == Some(room_id);
            return Some(
                ListedRoom::of_room(room, roles)
                    .or_in_your_call(in_your_call)
                    .or_upgrading(self.upgrades.is_replacing(room_id)),
            );
        }
        let space = self.room_directory.space(room_id)?;
        Some(ListedRoom::of_space(space, roles))
    }

    pub(super) fn handle_room_edit(&mut self, event: RoomEditEvent) {
        match event {
            RoomEditEvent::Followed { form, settings } => self.room_edit.followed(form, settings),
            RoomEditEvent::Picked {
                form,
                picture,
                picked,
            } => self.room_edit.picked(form, picture, picked),
            RoomEditEvent::Written {
                request,
                room_id,
                outcome,
            } => {
                if let Ok(Detail::Banner(banner)) = &outcome {
                    self.room_banners.note_written(room_id, banner.clone());
                }
                self.room_edit.written(request, outcome);
            }
            RoomEditEvent::ChangedAtOnce {
                form,
                request,
                setting,
                outcome,
            } => self
                .room_edit
                .changed_at_once(form, request, setting, outcome),
            RoomEditEvent::AddressesFound {
                form,
                request,
                found,
            } => self.with_addresses(|edit, port| {
                edit.addresses_found(port, form, request, found);
            }),
            RoomEditEvent::AddressChanged {
                form,
                request,
                outcome,
            } => self.room_edit.address_changed(form, request, outcome),
            RoomEditEvent::ListingChanged {
                form,
                request,
                outcome,
            } => self.room_edit.listing_changed(form, request, outcome),
            RoomEditEvent::Members(event) => {
                self.with_members(|edit, port| edit.members_landed(port, event));
            }
            RoomEditEvent::DefaultVersionRead(version) => {
                self.room_edit.default_version_read(version);
            }
        }
    }

    fn edit_room(&mut self, room_id: &RoomId) {
        let Some(running) = self.held_session.running() else {
            return;
        };
        let ports = FormPorts {
            settings: Arc::clone(&running.room_edit),
            upgrades: Arc::clone(&running.upgrades),
        };
        let server = server_part(&running.session.user_id).to_owned();
        let Some(listed) = self.listed_room(room_id).filter(ListedRoom::may_edit) else {
            tracing::debug!(%room_id, "the room is not listed or nothing about it is yours to change");
            return;
        };
        self.room_edit.open(ports, room_id, listed, server);
    }

    fn save_room_edit(&mut self, room_id: &RoomId, name: &str, topic: &str) {
        let (Some(settings), Some(banners)) =
            (self.port(|a| &a.room_edit), self.port(|a| &a.room_banners))
        else {
            return;
        };
        let ports = EditPorts { settings, banners };
        self.room_edit.save(&ports, room_id, name, topic);
    }
}
