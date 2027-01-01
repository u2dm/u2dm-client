use std::sync::Arc;

use super::at_once::NewValue;
use super::{Form, RoomEdit};
use crate::commands::view::{HistoryForm, RoomEncryption};
use crate::domain::room::RoomId;
use crate::domain::room_access::HistoryReaders;
use crate::domain::room_edit::{RoomSetting, RoomSettings};
use crate::ports::matrix::RoomEditPort;

impl Form {
    pub(super) fn history(&self, shown: &RoomSettings) -> HistoryForm {
        HistoryForm {
            readers: shown.history,
            busy: self.is_changing(RoomSetting::History),
        }
    }

    pub(super) fn encryption(&self, settings: &RoomSettings) -> RoomEncryption {
        if settings.encrypted {
            RoomEncryption::On
        } else if self.is_changing(RoomSetting::Encryption) {
            RoomEncryption::TurningOn
        } else if self.listed.in_call {
            RoomEncryption::OffDuringCall
        } else {
            RoomEncryption::Off
        }
    }
}

impl RoomEdit {
    pub(in crate::app) fn share_history(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
        readers: HistoryReaders,
    ) {
        self.change_at_once(port, room_id, RoomSetting::History, |_, settings| {
            (readers != settings.history && readers.offered(settings.encrypted))
                .then_some(NewValue::History(readers))
        });
    }

    pub(in crate::app) fn turn_on_encryption(
        &mut self,
        port: Arc<dyn RoomEditPort>,
        room_id: &RoomId,
    ) {
        if self.form.as_ref().is_some_and(|form| form.listed.in_call) {
            tracing::debug!(%room_id, "a call runs in the room, not turning on its encryption");
            return;
        }
        self.change_at_once(port, room_id, RoomSetting::Encryption, |_, settings| {
            (!settings.encrypted).then_some(NewValue::Encrypted(true))
        });
    }
}
