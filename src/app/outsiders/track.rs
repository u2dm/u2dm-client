use std::sync::Arc;

use super::{Decided, Decisions};
use crate::app::avatars::spawn_avatar_batches;
use crate::app::event::{AppEvent, OutsiderEvent};
use crate::app::input::EventSender;
use crate::app::list_window::{ListWindow, Revealed};
use crate::app::task_group::TaskGroup;
use crate::commands::view::{OutsiderList, OutsiderListView, OutsiderRow, RosterStatus};
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind};
use crate::domain::room::RoomId;
use crate::domain::room_info::MemberQuery;
use crate::domain::room_roles::RoomRoles;
use crate::domain::user_info::UserId;
use crate::error::AppError;
use crate::ports::matrix::OutsiderPort;

const OUTSIDER_CHANNEL_CAP: usize = 4;
const REQUESTS_ABOVE_THE_MEMBERS: usize = 3;

pub(in crate::app) struct Target {
    pub(in crate::app) room_id: RoomId,
    pub(in crate::app) roles: Arc<RoomRoles>,
}

enum Listed {
    Loading,
    Failed,
    Ready(Arc<[Arc<Outsider>]>),
}

impl Listed {
    const fn status(&self) -> RosterStatus {
        match self {
            Self::Loading => RosterStatus::Loading,
            Self::Failed => RosterStatus::Failed,
            Self::Ready(_) => RosterStatus::Ready,
        }
    }

    fn people(&self) -> &[Arc<Outsider>] {
        match self {
            Self::Ready(people) => people,
            Self::Loading | Self::Failed => &[],
        }
    }
}

struct Watched {
    target: Target,
    watch: u64,
    listed: Listed,
    window: ListWindow<Arc<Outsider>>,
}

impl Watched {
    fn row(
        &self,
        kind: OutsiderKind,
        person: &Arc<Outsider>,
        decisions: &Decisions,
    ) -> OutsiderRow {
        let Target { room_id, roles } = &self.target;
        OutsiderRow {
            person: Arc::clone(person),
            by_you: person.by.user_id == *roles.own,
            offers: Decision::ALL
                .into_iter()
                .filter(|decision| {
                    decision.about() == kind && roles.may_decide(&person.user_id, *decision)
                })
                .collect(),
            pending: decisions
                .get(&(room_id.clone(), person.user_id.clone()))
                .filter(|decided| decided.event_id == person.event_id)
                .map(Decided::pending)
                .unwrap_or_default(),
        }
    }
}

fn revealed(
    people: &[Arc<Outsider>],
    query: &MemberQuery,
    shown: usize,
) -> Revealed<Arc<Outsider>> {
    let mut matching = people.iter().filter(|person| person.matches(query));
    Revealed {
        rows: matching.by_ref().take(shown).map(Arc::clone).collect(),
        has_more: matching.next().is_some(),
    }
}

pub(super) struct Track {
    list: OutsiderList,
    watched: Option<Watched>,
    landed_elsewhere: i32,
    tasks: TaskGroup,
}

impl Track {
    pub(super) fn new(list: OutsiderList, name: &'static str) -> Self {
        Self {
            list,
            watched: None,
            landed_elsewhere: 0,
            tasks: TaskGroup::new(name),
        }
    }

    pub(super) fn is(&self, list: OutsiderList) -> bool {
        self.list == list
    }

    pub(super) fn holds(&self, watch: u64) -> bool {
        self.watched
            .as_ref()
            .is_some_and(|watched| watched.watch == watch)
    }

    pub(super) fn follows(&self, room_id: &RoomId, kind: OutsiderKind) -> bool {
        self.followed(room_id, kind).is_some()
    }

    pub(super) fn person(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
        decision: Decision,
    ) -> Option<&Arc<Outsider>> {
        let watched = self.followed(room_id, decision.about())?;
        watched
            .listed
            .people()
            .iter()
            .find(|person| person.user_id == *user_id)
            .filter(|_| watched.target.roles.may_decide(user_id, decision))
    }

    pub(super) fn listed_person(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
    ) -> Option<(OutsiderKind, Arc<Outsider>)> {
        let kind = self.kind();
        let people = self.followed(room_id, kind)?.listed.people();
        let person = people.iter().find(|person| person.user_id == *user_id)?;
        Some((kind, Arc::clone(person)))
    }

    pub(super) fn may_still_list(&self, room_id: &RoomId, kind: OutsiderKind, event: &str) -> bool {
        self.followed(room_id, kind)
            .is_some_and(|watched| match &watched.listed {
                Listed::Ready(people) => people.iter().any(|person| person.event_id == event),
                Listed::Loading | Listed::Failed => true,
            })
    }

    pub(super) fn retarget(&mut self, target: Option<Target>) -> Retargeted {
        match (self.watched.as_mut(), target) {
            (None, None) => Retargeted::Unmoved,
            (Some(watched), Some(target)) if watched.target.room_id == target.room_id => {
                if watched.target.roles == target.roles {
                    return Retargeted::Unmoved;
                }
                watched.target = target;
                Retargeted::RolesMoved
            }
            (_, None) => {
                self.tasks.cancel_and_detach();
                self.let_go();
                Retargeted::Forgotten
            }
            (_, Some(target)) => Retargeted::Elsewhere(target),
        }
    }

    pub(super) fn watch(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        target: Target,
        watch: u64,
    ) {
        self.follow(events, port, target.room_id.clone(), watch);
        self.let_go();
        self.watched = Some(Watched {
            target,
            watch,
            listed: Listed::Loading,
            window: match self.list {
                OutsiderList::RoomRequests => ListWindow::showing(REQUESTS_ABOVE_THE_MEMBERS),
                OutsiderList::SpaceRequests | OutsiderList::Banned => ListWindow::default(),
            },
        });
    }

    pub(super) fn retry(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        watch: u64,
    ) -> bool {
        let Some(watched) = self
            .watched
            .as_mut()
            .filter(|watched| matches!(watched.listed, Listed::Failed))
        else {
            return false;
        };
        watched.listed = Listed::Loading;
        watched.watch = watch;
        let room_id = watched.target.room_id.clone();
        self.follow(events, port, room_id, watch);
        true
    }

    pub(super) fn listed(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        listed: Result<Vec<Outsider>, AppError>,
    ) {
        let kind = self.kind();
        let Some(watched) = self.watched.as_mut() else {
            return;
        };
        let room_id = &watched.target.room_id;
        match listed {
            Ok(people) => {
                tracing::debug!(%room_id, ?kind, people = people.len(), "listed the people outside the room");
                watched.listed = Listed::Ready(people.into_iter().map(Arc::new).collect());
            }
            Err(e) => {
                tracing::warn!(%room_id, ?kind, "failed to list the people outside the room: {e}");
                if matches!(watched.listed, Listed::Loading) {
                    watched.listed = Listed::Failed;
                }
            }
        }
        self.reveal(events, port);
    }

    pub(super) fn avatars_landed(&mut self, ready: usize) {
        if let Some(watched) = self.watched.as_mut() {
            watched.window.avatars_landed(ready);
        }
    }

    pub(super) fn page(&mut self, events: &EventSender, port: Arc<dyn OutsiderPort>) -> bool {
        self.change_window(events, port, ListWindow::page)
    }

    pub(super) fn search(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        query: String,
    ) -> bool {
        self.change_window(events, port, |window| window.search(query))
    }

    pub(super) fn view(&self, decisions: &Decisions) -> OutsiderListView {
        let Some(watched) = self.watched.as_ref() else {
            return OutsiderListView {
                pages_landed: self.landed_elsewhere,
                ..OutsiderListView::default()
            };
        };
        OutsiderListView {
            status: watched.listed.status(),
            total: watched.listed.people().len(),
            rows: watched
                .window
                .rows()
                .iter()
                .map(|person| watched.row(self.kind(), person, decisions))
                .collect(),
            has_more: watched.window.has_more(),
            pages_landed: self
                .landed_elsewhere
                .wrapping_add(watched.window.pages_landed()),
            avatars_ready: watched.window.avatars_ready(),
            may_decide: match self.kind() {
                OutsiderKind::Asking => watched.target.roles.may_answer_requests(),
                OutsiderKind::Banned => watched.target.roles.may_unban(),
            },
        }
    }

    fn let_go(&mut self) {
        if let Some(watched) = self.watched.take() {
            self.landed_elsewhere = self
                .landed_elsewhere
                .wrapping_add(watched.window.pages_landed())
                .wrapping_add(1);
        }
    }

    pub(super) fn event_ids(&self) -> Arc<[String]> {
        self.watched
            .iter()
            .flat_map(|watched| watched.listed.people())
            .map(|person| person.event_id.clone())
            .collect()
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.let_go();
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }

    const fn kind(&self) -> OutsiderKind {
        match self.list {
            OutsiderList::RoomRequests | OutsiderList::SpaceRequests => OutsiderKind::Asking,
            OutsiderList::Banned => OutsiderKind::Banned,
        }
    }

    fn followed(&self, room_id: &RoomId, kind: OutsiderKind) -> Option<&Watched> {
        self.watched
            .as_ref()
            .filter(|watched| self.kind() == kind && watched.target.room_id == *room_id)
    }

    fn follow(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        room_id: RoomId,
        watch: u64,
    ) {
        let kind = self.kind();
        tracing::debug!(%room_id, ?kind, watch, "following the people outside the room");
        self.tasks.cancel_and_detach();
        self.tasks.spawn_follow(
            events,
            OUTSIDER_CHANNEL_CAP,
            move |listed_tx| async move {
                if let Err(e) = port.follow_outsiders(&room_id, kind, listed_tx).await {
                    tracing::warn!(%room_id, ?kind, "stopped following the people outside the room: {e}");
                }
            },
            move |listed| AppEvent::Outsider(OutsiderEvent::Listed { watch, listed }),
        );
    }

    fn change_window(
        &mut self,
        events: &EventSender,
        port: Arc<dyn OutsiderPort>,
        change: impl FnOnce(&mut ListWindow<Arc<Outsider>>) -> bool,
    ) -> bool {
        let changed = self
            .watched
            .as_mut()
            .is_some_and(|watched| change(&mut watched.window));
        if changed {
            self.reveal(events, port);
        }
        changed
    }

    fn reveal(&mut self, events: &EventSender, port: Arc<dyn OutsiderPort>) {
        let Some(Watched {
            watch,
            listed,
            window,
            ..
        }) = self.watched.as_mut()
        else {
            return;
        };
        let watch = *watch;
        let revealed = revealed(listed.people(), &window.query(), window.shown());
        let wanted = window.reveal(revealed, |person| person.avatar_mxc.as_ref());
        spawn_avatar_batches(&mut self.tasks, events, port, wanted, move |ready| {
            AppEvent::Outsider(OutsiderEvent::AvatarsReady { watch, ready })
        });
    }
}

pub(super) enum Retargeted {
    Unmoved,
    RolesMoved,
    Forgotten,
    Elsewhere(Target),
}
