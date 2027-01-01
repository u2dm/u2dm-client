use std::sync::Arc;

use super::access::Access;
use super::{Form, RoomEdit};
use crate::app::event::{AppEvent, RoomEditEvent};
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::RoomEditPage;
use crate::domain::room::RoomId;
use crate::domain::room_access::{HistoryReaders, JoinRule};
use crate::domain::room_edit::{RoomSetting, RoomSettings};
use crate::error::AppError;
use crate::ports::matrix::RoomEditPort;

pub(super) struct AtOnce<T> {
    request: u64,
    before: T,
    target: T,
    accepted: bool,
}

impl<T: PartialEq> AtOnce<T> {
    pub(super) const fn new(request: u64, before: T, target: T) -> Self {
        Self {
            request,
            before,
            target,
            accepted: false,
        }
    }

    pub(super) const fn is(&self, request: u64) -> bool {
        self.request == request
    }

    pub(super) const fn target(&self) -> &T {
        &self.target
    }

    pub(super) const fn is_accepted(&self) -> bool {
        self.accepted
    }

    pub(super) fn accept(&mut self) {
        self.accepted = true;
    }

    pub(super) fn accept_as(&mut self, target: T) {
        self.target = target;
        self.accept();
    }

    pub(super) fn is_shown_by(&self, now: &T) -> bool {
        self.accepted && (*now == self.target || *now != self.before)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NewValue {
    Rule(JoinRule),
    History(HistoryReaders),
    Encrypted(bool),
}

impl NewValue {
    fn present_in(&self, settings: &RoomSettings) -> Self {
        match self {
            Self::Rule(_) => Self::Rule(settings.join_rule.clone()),
            Self::History(_) => Self::History(settings.history),
            Self::Encrypted(_) => Self::Encrypted(settings.encrypted),
        }
    }

    fn put_in(&self, settings: &mut RoomSettings) {
        match self {
            Self::Rule(rule) => settings.join_rule.clone_from(rule),
            Self::History(readers) => settings.history = *readers,
            Self::Encrypted(encrypted) => settings.encrypted = *encrypted,
        }
    }

    const fn failure(&self) -> UserMessageKind {
        match self {
            Self::Rule(_) => UserMessageKind::RoomAccessChangeFailed,
            Self::History(_) => UserMessageKind::RoomHistoryChangeFailed,
            Self::Encrypted(_) => UserMessageKind::RoomEncryptionFailed,
        }
    }

    async fn write(&self, port: &dyn RoomEditPort, room_id: &RoomId) -> Result<(), AppError> {
        match self {
            Self::Rule(rule) => port.set_join_rule(room_id, rule).await,
            Self::History(readers) => port.set_history_readers(room_id, *readers).await,
            Self::Encrypted(_) => port.turn_on_encryption(room_id).await,
        }
    }
}

const fn page_of(setting: RoomSetting) -> RoomEditPage {
    match setting {
        RoomSetting::Name | RoomSetting::Topic | RoomSetting::Avatar | RoomSetting::Banner => {
            RoomEditPage::Form
        }
        RoomSetting::Access => RoomEditPage::Access,
        RoomSetting::Addresses => RoomEditPage::Addresses,
        RoomSetting::History => RoomEditPage::History,
        RoomSetting::Encryption => RoomEditPage::Encryption,
        RoomSetting::Roles => RoomEditPage::Roles,
    }
}

impl Form {
    pub(super) fn is_changing(&self, setting: RoomSetting) -> bool {
        self.at_once.contains_key(&setting)
    }

    pub(super) fn with_new_values(&self, mut settings: RoomSettings) -> RoomSettings {
        for change in self.at_once.values() {
            change.target().put_in(&mut settings);
        }
        settings
    }

    pub(super) fn settle_at_once(&mut self) {
        let Some(settings) = &self.settings else {
            return;
        };
        self.at_once
            .retain(|_, change| !change.is_shown_by(&change.target().present_in(settings)));
    }

    fn answered_at_once(&mut self, setting: RoomSetting, request: u64, accepted: bool) {
        let Some(change) = self
            .at_once
            .get_mut(&setting)
            .filter(|change| change.is(request))
        else {
            return;
        };
        if accepted {
            change.accept();
        } else {
            self.at_once.remove(&setting);
        }
        self.settle_at_once();
    }
}

impl RoomEdit {
    pub(super) fn change_at_once(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        setting: RoomSetting,
        pick: impl FnOnce(&mut Access, &RoomSettings) -> Option<NewValue>,
    ) {
        let request = self.requests.wrapping_add(1);
        let Some(form) = self.form.as_mut().filter(|form| form.room_id == *room_id) else {
            tracing::debug!(%room_id, ?setting, "the room is not being edited, not changing it");
            return;
        };
        if form.is_changing(setting) {
            tracing::debug!(%room_id, ?setting, "the setting is already being changed");
            return;
        }
        let Some(settings) = form
            .settings
            .as_ref()
            .filter(|settings| settings.powers.allow(setting))
        else {
            tracing::debug!(%room_id, ?setting, "the setting is not yours to change");
            return;
        };
        let Some(value) = pick(&mut form.access, settings) else {
            self.publish();
            return;
        };
        self.requests = request;
        form.page_error = UserMessage::default();
        let change = AtOnce::new(request, value.present_in(settings), value.clone());
        form.at_once.insert(setting, change);
        let serial = form.serial;
        let name = form.listed.name.clone();
        let room_id = room_id.clone();
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = value.write(port.as_ref(), &room_id).await.map_err(|e| {
                tracing::warn!(%room_id, ?value, "failed to change the room at once: {e}");
                UserMessage::about(value.failure(), &name)
            });
            AppEvent::RoomEdit(RoomEditEvent::ChangedAtOnce {
                form: serial,
                request,
                setting,
                outcome,
            })
        });
        self.publish();
    }

    pub(in crate::app) fn changed_at_once(
        &mut self,
        form: i32,
        request: u64,
        setting: RoomSetting,
        outcome: Result<(), UserMessage>,
    ) {
        if let Some(shown) = self.form_of(form) {
            shown.answered_at_once(setting, request, outcome.is_ok());
        }
        if let Err(message) = outcome {
            self.tell_failure(form, page_of(setting), message);
        }
        self.publish();
    }
}
