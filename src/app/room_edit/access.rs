use std::sync::Arc;

use super::RoomEdit;
use super::at_once::AtOnce;
use crate::app::event::{AppEvent, RoomEditEvent};
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{AccessForm, AdmittedSpace, RoomEditPage};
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
    change: Option<AtOnce<JoinRule>>,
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
        if self
            .change
            .as_ref()
            .is_some_and(|change| change.is_shown_by(rule))
        {
            self.change = None;
        }
    }

    pub(super) fn stop_choosing(&mut self) {
        self.choosing_spaces = false;
    }

    pub(super) fn named(&self) -> &[RoomId] {
        &self.named
    }

    pub(super) fn view(&self, listed: &JoinRule) -> AccessForm {
        let rule = self.change.as_ref().map_or(listed, AtOnce::target);
        AccessForm {
            policy: if self.choosing_spaces {
                JoinPolicy::Spaces
            } else {
                rule.policy()
            },
            busy: self.change.is_some(),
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

    fn answered(&mut self, request: u64, accepted: bool) {
        let Some(change) = self.change.as_mut().filter(|change| change.is(request)) else {
            return;
        };
        if accepted {
            change.accept();
        } else {
            self.change = None;
        }
    }

    fn picked(&mut self, settings: &RoomSettings, policy: JoinPolicy) -> Option<JoinRule> {
        let rule = &settings.join_rule;
        if rule.policy() == policy {
            self.choosing_spaces = false;
            return None;
        }
        match policy {
            JoinPolicy::Invited => Some(JoinRule::Invite),
            JoinPolicy::Anyone => Some(JoinRule::Public),
            JoinPolicy::Spaces if !settings.version.admits_spaces => None,
            JoinPolicy::Spaces => match self.offered.as_slice() {
                [only] => Some(rule.admitting(vec![only.id.clone()])),
                offered => {
                    self.choosing_spaces = !offered.is_empty();
                    None
                }
            },
            JoinPolicy::Asking | JoinPolicy::Other => None,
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
        self.change_rule(port, room_id, |access, settings| {
            access.picked(settings, policy)
        });
    }

    pub(in crate::app) fn admit_space(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        space_id: &RoomId,
        admitted: bool,
    ) {
        self.change_rule(port, room_id, |_, settings| {
            Access::with_space(&settings.join_rule, space_id, admitted)
                .filter(|_| settings.version.admits_spaces)
        });
    }

    pub(in crate::app) fn rule_written(
        &mut self,
        form: i32,
        request: u64,
        outcome: Result<(), UserMessage>,
    ) {
        if let Some(shown) = self.form_of(form) {
            shown.access.answered(request, outcome.is_ok());
            if let Some(settings) = &shown.settings {
                shown.access.follow(&settings.join_rule);
            }
        }
        if let Err(message) = outcome {
            self.tell_failure(form, RoomEditPage::Access, message);
        }
        self.publish();
    }

    fn change_rule(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        target: impl FnOnce(&mut Access, &RoomSettings) -> Option<JoinRule>,
    ) {
        let request = self.requests.wrapping_add(1);
        let Some(form) = self.form.as_mut().filter(|form| form.room_id == *room_id) else {
            tracing::debug!(%room_id, "the room is not being edited, keeping who can join it");
            return;
        };
        let Some(settings) = form
            .settings
            .as_ref()
            .filter(|settings| settings.powers.allow(RoomSetting::Access))
        else {
            tracing::debug!(%room_id, "who can join the room is not yours to change");
            return;
        };
        if form.access.change.is_some() {
            tracing::debug!(%room_id, "who can join the room is already being changed");
            return;
        }
        let Some(target) = target(&mut form.access, settings) else {
            self.publish();
            return;
        };
        self.requests = request;
        let before = settings.join_rule.clone();
        form.page_error = UserMessage::default();
        form.access.stop_choosing();
        form.access.change = Some(AtOnce::new(request, before, target.clone()));
        let serial = form.serial;
        let name = form.listed.name.clone();
        let room_id = room_id.clone();
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = port.set_join_rule(&room_id, &target).await.map_err(|e| {
                tracing::warn!(%room_id, ?target, "failed to change who can join the room: {e}");
                UserMessage::about(UserMessageKind::RoomAccessChangeFailed, &name)
            });
            AppEvent::RoomEdit(RoomEditEvent::RuleWritten {
                form: serial,
                request,
                outcome,
            })
        });
        self.publish();
    }
}
