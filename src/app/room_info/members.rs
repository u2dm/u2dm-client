use std::sync::Arc;

use super::{OpenSheet, RoomInfo};
use crate::app::event::{AppEvent, RoomInfoEvent};
use crate::app::member_list::{MemberList, MemberLoader, MembersEvent};
use crate::domain::room::RoomId;
use crate::domain::room_info::RoomAbout;
use crate::ports::matrix::RoomInfoPort;

fn members_event(event: MembersEvent) -> AppEvent {
    AppEvent::RoomInfo(RoomInfoEvent::Members(event))
}

impl RoomInfo {
    pub(in crate::app) fn members_changed(
        &mut self,
        port: Arc<dyn RoomInfoPort>,
        room_id: &RoomId,
    ) {
        if self.shows(room_id) {
            tracing::debug!(%room_id, "the room's members changed, refetching them");
            self.refetch_members(port);
        }
    }

    pub(in crate::app) fn page(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.change_members(port, MemberList::page);
    }

    pub(in crate::app) fn filter(&mut self, port: Arc<dyn RoomInfoPort>, query: String) {
        self.change_members(port, |members, loader| members.filter(loader, query));
    }

    pub(in crate::app) fn retry(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.change_members(port, MemberList::retry);
    }

    pub(in crate::app) fn members_landed(
        &mut self,
        port: Arc<dyn RoomInfoPort>,
        event: MembersEvent,
    ) {
        self.change_members(port, |members, loader| members.landed(loader, event));
    }

    pub(super) fn start_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.with_members(port, MemberList::start);
    }

    pub(super) fn refetch_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.with_members(port, MemberList::refetch);
    }

    fn change_members(
        &mut self,
        port: Arc<dyn RoomInfoPort>,
        change: impl FnOnce(&mut MemberList, MemberLoader<'_>) -> bool,
    ) {
        if self.with_members(port, change).unwrap_or_default() {
            self.publish();
        }
    }

    fn with_members<T>(
        &mut self,
        port: Arc<dyn RoomInfoPort>,
        act: impl FnOnce(&mut MemberList, MemberLoader<'_>) -> T,
    ) -> Option<T> {
        let OpenSheet { card, .. } = self.open.as_ref()?;
        let loader = MemberLoader {
            tasks: &mut self.tasks,
            events: &self.events,
            port,
            room_id: &card.id,
            wrap: members_event,
        };
        Some(act(&mut self.members, loader))
    }

    pub(in crate::app) fn about_fetched(&mut self, generation: u64, about: Option<RoomAbout>) {
        let Some(open) = self
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
        else {
            return;
        };
        open.about = about;
        self.publish();
    }

    pub(super) fn fetch_about(&mut self, port: Arc<dyn RoomInfoPort>) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        let (room_id, generation) = (open.card.id.clone(), open.generation);
        self.tasks.spawn_reporting(&self.events, async move {
            let about = port
                .about(&room_id)
                .await
                .inspect_err(|e| tracing::warn!(%room_id, "failed to read the room's details: {e}"))
                .ok();
            AppEvent::RoomInfo(RoomInfoEvent::AboutFetched { generation, about })
        });
    }
}
