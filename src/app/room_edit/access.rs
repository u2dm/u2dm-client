use std::sync::Arc;

use super::RoomEdit;
use super::at_once::NewValue;
use crate::commands::view::{AccessForm, AdmittedSpace};
use crate::domain::room::RoomId;
use crate::domain::room_access::{JoinPolicy, JoinRule};
use crate::domain::room_edit::{RoomSetting, RoomSettings};
use crate::ports::matrix::RoomEditPort;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::app) struct OfferedSpace {
    pub(in crate::app) id: RoomId,
    pub(in crate::app) name: Option<String>,
}

#[derive(Default)]
pub(super) struct Access {
    choosing_spaces: bool,
    named: Vec<RoomId>,
    offered: Vec<OfferedSpace>,
}

impl Access {
    pub(super) fn follow(&mut self, rule: &JoinRule) {
        for space in rule.admitted() {
            if !self.named.contains(space) {
                self.named.push(space.clone());
            }
        }
    }

    pub(super) fn stop_choosing(&mut self) {
        self.choosing_spaces = false;
    }

    pub(super) fn named(&self) -> &[RoomId] {
        &self.named
    }

    pub(super) fn view(&self, rule: &JoinRule, busy: bool) -> AccessForm {
        let policy = if self.choosing_spaces {
            JoinPolicy::Spaces
        } else {
            rule.policy()
        };
        let settled_on_spaces = policy == JoinPolicy::Spaces && !self.choosing_spaces;
        AccessForm {
            policy,
            busy,
            others_ask: settled_on_spaces.then(|| rule.lets_people_ask()),
            spaces: self
                .offered
                .iter()
                .map(|space| AdmittedSpace {
                    id: space.id.clone(),
                    name: space.name.clone(),
                    admitted: rule.admitted().contains(&space.id),
                })
                .collect(),
        }
    }

    fn picked(&mut self, settings: &RoomSettings, policy: JoinPolicy) -> Option<JoinRule> {
        self.stop_choosing();
        let rule = &settings.join_rule;
        if rule.policy() == policy {
            return None;
        }
        match policy {
            JoinPolicy::Invited => Some(JoinRule::Invite),
            JoinPolicy::Anyone => Some(JoinRule::Public),
            JoinPolicy::Asking => settings.version.admits_requests.then_some(JoinRule::Knock),
            JoinPolicy::Spaces if !settings.version.admits_spaces => None,
            JoinPolicy::Spaces => match self.offered.as_slice() {
                [only] => Some(rule.admitting(vec![only.id.clone()])),
                offered => {
                    self.choosing_spaces = !offered.is_empty();
                    None
                }
            },
            JoinPolicy::Other => None,
        }
    }

    fn with_space(rule: &JoinRule, space: &RoomId, admitted: bool) -> Option<JoinRule> {
        let mut allowed = rule.admitted().to_vec();
        allowed.retain(|other| other != space);
        if admitted {
            allowed.push(space.clone());
        }
        (!allowed.is_empty() && allowed.as_slice() != rule.admitted())
            .then(|| rule.admitting(allowed))
    }
}

impl RoomEdit {
    pub(in crate::app) fn edited_access(&self) -> Option<(&RoomId, &[RoomId])> {
        self.form
            .as_ref()
            .map(|form| (&form.room_id, form.access.named()))
    }

    pub(in crate::app) fn offer_spaces(&mut self, mut offered: Vec<OfferedSpace>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        offered.sort_by_cached_key(|space| {
            (
                space.name.is_none(),
                space.name.as_deref().map(str::to_lowercase),
                space.id.to_string(),
            )
        });
        if form.access.offered != offered {
            form.access.offered = offered;
            self.publish();
        }
    }

    pub(in crate::app) fn admit(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        policy: JoinPolicy,
    ) {
        self.change_at_once(port, room_id, RoomSetting::Access, |access, settings| {
            access.picked(settings, policy).map(NewValue::Rule)
        });
    }

    pub(in crate::app) fn admit_space(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        space_id: &RoomId,
        admitted: bool,
    ) {
        self.change_at_once(port, room_id, RoomSetting::Access, |access, settings| {
            let rule = Access::with_space(&settings.join_rule, space_id, admitted)
                .filter(|_| settings.version.admits_spaces)?;
            access.stop_choosing();
            Some(NewValue::Rule(rule))
        });
    }

    pub(in crate::app) fn let_others_ask(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        others_ask: bool,
    ) {
        self.change_at_once(port, room_id, RoomSetting::Access, |_, settings| {
            settings
                .join_rule
                .letting_others_ask(others_ask)
                .filter(|_| !others_ask || settings.version.admits_requests_beside_spaces)
                .map(NewValue::Rule)
        });
    }
}
