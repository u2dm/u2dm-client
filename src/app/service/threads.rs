use super::AppService;
use crate::commands::ui::ThreadCommand;
use crate::domain::room::RoomId;
use crate::domain::timeline::{ThreadEntry, TimelineFocus};

impl AppService {
    pub(super) async fn handle_thread_command(&mut self, command: ThreadCommand) {
        if self.selection.room() != Some(command.room_id()) {
            tracing::debug!(%command, "ignoring a thread of a room that is not open");
            return;
        }
        match command {
            ThreadCommand::Open { room_id, root, at } => {
                let at = at.map_or(ThreadEntry::Newest, ThreadEntry::Message);
                self.open_room(room_id, TimelineFocus::Thread { root, at })
                    .await;
            }
            ThreadCommand::Close { room_id, place } => {
                if self.selection.thread().is_none() {
                    tracing::debug!(%room_id, "no thread is open to leave");
                    return;
                }
                let focus = place.map_or(TimelineFocus::ReadPosition, TimelineFocus::Place);
                self.open_room(room_id, focus).await;
            }
        }
    }

    pub(super) fn follow_threads(&mut self, room_id: RoomId) {
        if let Some(port) = self.port(|a| &a.threads) {
            self.threads.follow(port, room_id);
        }
    }
}
