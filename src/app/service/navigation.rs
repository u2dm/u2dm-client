use super::{AppService, EmittedRoom};
use crate::app::pinned::PinDirection;
use crate::app::room_directory::{InvitesFold, RoomDirectory, RoomMeta};
use crate::app::show_toast;
use crate::app::space_index::ListedSpace;
use crate::commands::effects::Effect;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::ui::UiCommand;
use crate::commands::view::Toast;
use crate::domain::push::PushNotice;
use crate::domain::room::RoomId;
use crate::domain::room_search::TitleQuery;
use crate::domain::thread::Conversation;
use crate::domain::timeline::TimelineFocus;

impl AppService {
    pub(super) async fn jump_to_latest(&mut self, room_id: RoomId, generation: i32) {
        if self.active_timeline.is_live() {
            self.active_timeline.jump_to_latest(&room_id, generation);
        } else if self.active_timeline.is_current(&room_id, generation) {
            self.open_room(room_id, TimelineFocus::Latest).await;
        }
    }

    pub(super) async fn refocus_timeline(
        &mut self,
        room_id: RoomId,
        generation: i32,
        focus: TimelineFocus,
    ) {
        if self.active_timeline.is_current(&room_id, generation) {
            self.open_room(room_id, focus).await;
        }
    }

    pub(super) async fn return_to_live_for_send(&mut self, room_id: RoomId) {
        if !self.active_timeline.is_live() && self.active_timeline.is_active_room(&room_id) {
            self.open_room(room_id, TimelineFocus::Latest).await;
        }
    }

    async fn emit_selected_room(&mut self, room: EmittedRoom, place: Option<String>) {
        let effect = Effect::SelectedRoom {
            id: room.id.clone(),
            name: room.meta.name.clone(),
            avatar_mxc: room.meta.avatar_mxc.clone(),
            member_count: room.meta.member_count,
            encrypted: room.meta.encrypted,
            event_ids: room.meta.event_ids,
            readable_by_anyone: room.meta.readable_by_anyone,
            polls: room.meta.polls,
            messages: room.meta.messages,
            thread: room.thread.clone(),
            place,
            generation: room.generation,
            live: room.live,
        };
        self.last_selected_room = Some(room);
        self.output.emit(effect).await;
    }

    pub(super) fn move_space(&mut self, from: usize, to: usize) {
        let Some(space_order) = self.port(|a| &a.space_order) else {
            return;
        };
        if let Some(write) = self.room_directory.move_space(from, to) {
            RoomDirectory::spawn_order_write(
                &mut self.operations,
                space_order,
                write,
                self.events.clone(),
            );
        }
    }

    pub(super) fn revert_space_orders(&mut self, op: u64, spaces: &[String], error: &str) {
        if !self.room_directory.rollback_space_orders(op, spaces) {
            return;
        }
        tracing::warn!(op, "reverting optimistic space order: {error}");
        show_toast(
            self.output.as_ref(),
            Toast::Error(UserMessage::new(UserMessageKind::SpaceOrderSaveFailed)),
        );
    }

    pub(super) fn handle_select_space(&mut self, space: Option<RoomId>) {
        self.selection.set_space(space);
        self.show_selected_scope();
    }

    pub(super) fn handle_select_direct(&mut self) {
        self.selection.set_direct();
        self.show_selected_scope();
    }

    fn show_selected_scope(&mut self) {
        self.room_directory.emit_listing(&self.selection);
        self.follow_space_index();
    }

    pub(super) fn filter_rooms(&mut self, query: &str) {
        if self.room_directory.search(TitleQuery::new(query)) {
            self.room_directory.emit_listing(&self.selection);
        }
    }

    pub(super) fn fold_invites(&mut self, fold: InvitesFold) {
        if self.room_directory.fold_invites(fold) {
            self.room_directory.emit_listing(&self.selection);
        }
    }

    pub(super) fn open_space(&mut self, space: &RoomId) {
        let Some(path) = self.room_directory.path_to(&self.selection, space) else {
            tracing::debug!(%space, "ignoring an open for a space that is not joined");
            return;
        };
        self.selection.set_path(path);
        self.show_selected_scope();
    }

    pub(super) fn open_parent_space(&mut self) {
        if self.selection.leave_level() {
            self.show_selected_scope();
        }
    }

    pub(super) fn show_level_of(&mut self, room_id: &RoomId) {
        if self.room_directory.lists(&self.selection, room_id) {
            return;
        }
        match self.room_directory.level_holding(&self.selection, room_id) {
            Some(path) => self.selection.set_path(path),
            None => self.selection.set_space(None),
        }
        self.show_selected_scope();
    }

    pub(super) fn listed_space(&self) -> Option<ListedSpace> {
        let path = self.selection.path()?;
        let name_of = |id: &RoomId| self.room_directory.space_name(id).map(str::to_owned);
        Some(ListedSpace {
            id: path.listed().clone(),
            name: name_of(path.listed()).unwrap_or_default(),
            parent: path.parent().and_then(name_of),
        })
    }

    pub(super) async fn select_room(&mut self, room_id: RoomId) {
        self.select_room_at(room_id, TimelineFocus::ReadPosition)
            .await;
    }

    pub(super) async fn select_room_at(&mut self, room_id: RoomId, focus: TimelineFocus) {
        if let Some(removal) = self.room_directory.removal(&room_id) {
            tracing::debug!(%room_id, "you were removed from the room; explaining that instead of opening it");
            self.removals.open(Some(removal));
            return;
        }
        self.space_index.close();
        self.invites.close();
        self.room_previews.close();
        self.invite_people.close();
        self.upgrades.retarget(&room_id);
        self.retarget_room_info(&room_id);
        self.user_info.close();
        self.viewer.close();
        self.event_source.close();
        self.readers.close();
        self.mentions.reset();
        self.sync_selected_room(Some(&room_id));
        self.unseen_mentions.show(Some(&room_id));
        self.follow_pinned(room_id.clone());
        self.follow_threads(room_id.clone());
        self.follow_identity_alerts(room_id.clone());
        self.follow_typing(room_id.clone());
        self.sending_profiles.follow(room_id.clone());
        self.open_room(room_id, focus).await;
        self.follow_presence();
        self.follow_calls();
        self.notifications
            .on_screen(self.active_timeline.on_screen());
    }

    pub(super) async fn open_room_from(&mut self, opening: UiCommand) {
        match opening {
            UiCommand::SelectRoom(room_id) => self.select_room(room_id).await,
            UiCommand::RevealRoom(room_id) => self.reveal_room(room_id).await,
            UiCommand::OpenNotification(room_id) => self.open_notification(room_id).await,
            UiCommand::OpenRoomLink(link) => self.route_room_link(link).await,
            UiCommand::OpenExternalLink(link) => self.open_external_link(link).await,
            UiCommand::FindRoom(entry) => self.find_room(entry).await,
            UiCommand::Thread(command) => self.handle_thread_command(command).await,
            other => tracing::warn!(command = %other, "this command opens no room"),
        }
    }

    async fn reveal_room(&mut self, room_id: RoomId) {
        self.show_level_of(&room_id);
        self.select_room(room_id).await;
    }

    async fn open_notification(&mut self, room_id: RoomId) {
        self.end_identity_confirmation();
        self.notifications.dismiss(&room_id);
        if self.room_directory.invite(&room_id).is_some() {
            self.invites.open(self.room_directory.invite(&room_id));
            return;
        }
        if self.selection.conversation == Some(Conversation::of_room(room_id.clone())) {
            return;
        }
        self.reveal_room(room_id).await;
    }

    pub(super) fn settle_notice(&mut self, session: u64, notice: PushNotice) {
        if !self.lifecycle.runs(session) {
            return;
        }
        if notice.is_call() && self.calls.rings_in(&notice.room_id) {
            tracing::debug!(room_id = %notice.room_id, "the room rings; its call notice shows no message notification");
            return;
        }
        self.notifications.arrived(notice, &self.room_directory);
    }

    fn follow_typing(&mut self, room_id: RoomId) {
        if let Some(typing) = self.port(|a| &a.typing) {
            self.typing.retarget(typing, room_id);
        }
    }

    fn follow_pinned(&mut self, room_id: RoomId) {
        if let Some(pinned) = self.port(|a| &a.pinned) {
            self.pinned.follow(pinned, room_id);
        }
    }

    pub(super) fn open_pinned(&mut self, event_id: String) {
        let Some(room_id) = self.active_timeline.room_id() else {
            return;
        };
        if !self.pinned.contains(room_id, &event_id) {
            return;
        }
        self.active_timeline.jump_to_event(event_id);
    }

    pub(super) fn open_next_mention(&mut self) {
        let Some(room_id) = self.active_timeline.room_id() else {
            return;
        };
        let Some(event_id) = self.unseen_mentions.oldest(room_id) else {
            return;
        };
        tracing::debug!(%room_id, event_id, "jumping to the oldest mention of you not seen yet");
        self.active_timeline.jump_to_event(event_id);
    }

    pub(super) fn saw_mention(&mut self, event_id: &str) {
        self.unseen_mentions.saw(event_id);
        self.follow_seen_mentions();
    }

    pub(super) fn follow_seen_mentions(&mut self) {
        if !self.see_open_room_mentions() {
            return;
        }
        self.room_directory.emit_directory(&self.selection);
        self.notifications.directory_changed(&self.room_directory);
        self.calls.directory_changed(&self.room_directory);
        self.follow_room_info();
    }

    pub(super) fn see_open_room_mentions(&mut self) -> bool {
        let Some(room_id) = self.active_timeline.room_holding_every_unread() else {
            return false;
        };
        let unseen = self.unseen_mentions.unseen_in(room_id);
        self.room_directory.see_mentions(room_id, unseen)
    }

    pub(super) fn step_pinned(&mut self, event_id: &str, direction: PinDirection) {
        let Some(room_id) = self.active_timeline.room_id() else {
            return;
        };
        if let Some(target) = self.pinned.step(room_id, event_id, direction) {
            self.active_timeline.jump_to_event(target);
        }
    }

    pub(super) async fn open_room(&mut self, room_id: RoomId, focus: TimelineFocus) {
        self.audio.abandon_lookup();
        let thread = focus.thread_root().map(str::to_owned);
        let conversation = Conversation {
            room_id: room_id.clone(),
            thread: thread.clone(),
        };
        self.attachments.follow(Some(&conversation));
        self.submissions.offer(Some(&conversation));
        self.selection.conversation = Some(conversation);
        let generation = self.selection.next_generation();
        let meta = self
            .room_directory
            .selected_room_meta(&self.selection)
            .unwrap_or_default();
        let room = EmittedRoom {
            id: room_id.clone(),
            meta,
            thread,
            generation,
            live: focus.is_live(),
        };
        self.emit_selected_room(room, focus.place().map(str::to_owned))
            .await;
        self.refresh_upgrades();
        if let Some(stickers) = self.port(|a| &a.image_packs) {
            self.packs
                .select_room(stickers, room_id.clone(), generation);
        }
        let Some(timeline) = self.port(|a| &a.timeline) else {
            return;
        };
        self.active_timeline
            .select_room(timeline, room_id, generation, focus)
            .await;
        self.event_source.retarget(&self.active_timeline);
        self.readers.retarget(&self.active_timeline);
    }

    pub(super) async fn retry_timeline(&mut self) {
        let Some(Conversation { room_id, thread }) = self.selection.conversation.clone() else {
            return;
        };
        match thread {
            Some(root) => {
                self.open_room(room_id, TimelineFocus::newest_reply_in(root))
                    .await;
            }
            None => self.select_room(room_id).await,
        }
    }

    pub(super) async fn refresh_selected_room(&mut self) {
        let Some(room_id) = self.selection.room().cloned() else {
            return;
        };
        let Some(meta) = self.room_directory.selected_room_meta(&self.selection) else {
            self.drop_selected_room().await;
            self.removals.open(self.room_directory.removal(&room_id));
            return;
        };
        let next = EmittedRoom {
            id: room_id,
            meta,
            thread: self.selection.thread().map(str::to_owned),
            generation: self.selection.generation,
            live: self.active_timeline.is_live(),
        };
        if self.last_selected_room.as_ref() == Some(&next) {
            return;
        }
        let became_encrypted = next.meta.encrypted
            && self
                .last_selected_room
                .as_ref()
                .is_some_and(|last| last.id == next.id && !last.meta.encrypted);
        if became_encrypted {
            self.follow_identity_alerts(next.id.clone());
            self.packs.note_encrypted();
        }
        self.emit_selected_room(next, None).await;
    }

    async fn drop_selected_room(&mut self) {
        self.room_info.close();
        self.user_info.close();
        self.viewer.close();
        self.event_source.close();
        self.readers.close();
        self.mentions.reset();
        self.audio.abandon_lookup();
        self.selection.conversation = None;
        self.submissions.offer(None);
        let generation = self.selection.next_generation();
        let no_room = EmittedRoom {
            id: RoomId::new(String::new()),
            meta: RoomMeta::default(),
            thread: None,
            generation,
            live: true,
        };
        self.emit_selected_room(no_room, None).await;
        self.packs.clear_room();
        self.sync_selected_room(None);
        self.unseen_mentions.show(None);
        self.pinned.clear();
        self.threads.clear();
        self.identity_alerts.clear();
        self.typing.clear();
        self.sending_profiles.clear();
        self.follow_presence();
        self.follow_calls();
        self.refresh_upgrades();
        self.active_timeline.clear_room(generation).await;
    }
}
