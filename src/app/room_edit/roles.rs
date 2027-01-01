use std::collections::HashSet;
use std::sync::Arc;

use super::{Form, RoomEdit};
use crate::app::event::{AppEvent, RoomEditEvent};
use crate::app::member_list::{MemberList, MemberLoader, Members, MembersEvent};
use crate::commands::messages::UserMessage;
use crate::commands::view::{RolesForm, RoomEditPage, ShownRoles};
use crate::domain::member_name::MemberName;
use crate::domain::room::RoomId;
use crate::domain::room_info::{RosterMember, RosterSection, sort_roster_by_role};
use crate::domain::room_roles::RoomRoles;
use crate::domain::user_info::UserId;
use crate::ports::matrix::RoomInfoPort;

pub(super) struct RolesPage {
    opened_with: Arc<RoomRoles>,
    roster: Members,
    members: MemberList,
}

impl RolesPage {
    pub(super) fn new(present: &Arc<RoomRoles>) -> Self {
        Self {
            opened_with: Arc::clone(present),
            roster: Members::default(),
            members: MemberList::default(),
        }
    }

    pub(super) fn view(&self, roles: &ShownRoles) -> RolesForm {
        RolesForm {
            roles: roles.clone(),
            members: self.members.view(),
        }
    }

    fn listed(&self, present: &RoomRoles) -> Members {
        let here: HashSet<&str> = self
            .roster
            .iter()
            .map(|member| member.user_id.as_str())
            .collect();
        let absent: HashSet<&UserId> = self
            .opened_with
            .holders()
            .chain(present.holders())
            .filter(|user| !here.contains(user.as_ref()))
            .collect();
        let role_of = |user: &str| self.opened_with.level_of(user).role();
        let absent = absent.into_iter().map(|user| {
            Arc::new(RosterMember {
                user_id: user.to_string(),
                name: MemberName::Unset,
                avatar_mxc: None,
                role: role_of(user),
                section: RosterSection::Absent,
            })
        });
        let mut members: Vec<Arc<RosterMember>> =
            self.roster.iter().map(Arc::clone).chain(absent).collect();
        sort_roster_by_role(&mut members, |member| role_of(&member.user_id));
        members.into()
    }
}

fn members_event(event: MembersEvent) -> AppEvent {
    AppEvent::RoomEdit(RoomEditEvent::Members(event))
}

impl RoomEdit {
    pub(in crate::app) fn page_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.change_members(port, MemberList::page);
    }

    pub(in crate::app) fn filter_members(&mut self, port: Arc<dyn RoomInfoPort>, query: String) {
        self.change_members(port, |members, loader| members.filter(loader, query));
    }

    pub(in crate::app) fn retry_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.change_members(port, MemberList::retry);
    }

    pub(in crate::app) fn members_landed(
        &mut self,
        port: Arc<dyn RoomInfoPort>,
        event: MembersEvent,
    ) {
        let Some(Form {
            roles_page, listed, ..
        }) = self.form_on_roles()
        else {
            return;
        };
        let event = event.arranged(|roster| {
            roles_page.roster = roster;
            roles_page.listed(&listed.roles.present)
        });
        self.change_members(port, |members, loader| members.landed(loader, event));
    }

    pub(in crate::app) fn member_name(&self, room_id: &RoomId, user_id: &UserId) -> Option<String> {
        let form = self
            .form
            .as_ref()
            .filter(|form| form.room_id == *room_id && form.page == RoomEditPage::Roles)?;
        form.roles_page
            .roster
            .iter()
            .find(|member| *member.user_id == **user_id)
            .map(|member| member.name.shown(&member.user_id))
    }

    pub(in crate::app) fn shows_roles_of(&self, room_id: &RoomId) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| form.room_id == *room_id && form.page == RoomEditPage::Roles)
    }

    pub(in crate::app) fn tell_on_roles_page(&mut self, message: UserMessage) {
        let Some(form) = self.form_on_roles() else {
            return;
        };
        if form.page_error != message {
            form.page_error = message;
            self.publish();
        }
    }

    pub(super) fn start_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        if let Some(form) = self.form_on_roles() {
            form.roles_page = RolesPage::new(&form.listed.roles.present);
            self.with_members(port, MemberList::start);
        }
    }

    pub(super) fn leave_members(&mut self) {
        self.listing.cancel_and_detach();
        if let Some(form) = self.form.as_mut() {
            form.roles_page.members.clear();
        }
    }

    pub(super) fn relist_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        let Some(Form {
            roles_page, listed, ..
        }) = self.form_on_roles()
        else {
            return;
        };
        let members = roles_page.listed(&listed.roles.present);
        self.with_members(port, |list, loader| list.replace(loader, members));
    }

    pub(super) fn refetch_members(&mut self, port: Arc<dyn RoomInfoPort>) {
        self.with_members(port, MemberList::refetch);
    }

    fn form_on_roles(&mut self) -> Option<&mut Form> {
        self.form
            .as_mut()
            .filter(|form| form.page == RoomEditPage::Roles)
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
        let form = self
            .form
            .as_mut()
            .filter(|form| form.page == RoomEditPage::Roles)?;
        let loader = MemberLoader {
            tasks: &mut self.listing,
            events: &self.events,
            port,
            room_id: &form.room_id,
            wrap: members_event,
        };
        Some(act(&mut form.roles_page.members, loader))
    }
}
