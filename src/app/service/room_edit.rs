use super::AppService;
use crate::app::event::RoomEditEvent;
use crate::app::room_edit::{Detail, EditPorts, ListedRoom};
use crate::commands::ui::RoomEditCommand;
use crate::domain::room::RoomId;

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
        }
    }

    pub(super) fn follow_edited_room(&mut self) {
        let listed = self
            .room_edit
            .edited_room()
            .and_then(|room_id| self.listed_room(room_id));
        self.room_edit.follow_room(listed);
    }

    fn listed_room(&self, room_id: &RoomId) -> Option<ListedRoom> {
        let room = self.room_directory.room(room_id).map(ListedRoom::from);
        room.or_else(|| self.room_directory.space(room_id).map(ListedRoom::from))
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
        }
    }

    fn edit_room(&mut self, room_id: &RoomId) {
        let Some(port) = self.port(|a| &a.room_edit) else {
            return;
        };
        let Some(listed) = self.listed_room(room_id).filter(ListedRoom::may_edit) else {
            tracing::debug!(%room_id, "the room is not listed or nothing about it is yours to change");
            return;
        };
        self.room_edit.open(port, room_id, listed);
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
