use crate::adapters::ui::props::{BoolProp, UiProps};
use crate::commands::view::{HistoryForm, RoomForm};
use crate::domain::room_edit::RoomSetting;

pub(super) fn show_privacy(w: &impl UiProps, form: &RoomForm) {
    let powers = &form.settings.powers;
    let HistoryForm { readers, busy } = form.history;
    w.set_bool(
        BoolProp::RoomEditMayChangeHistory,
        powers.allow(RoomSetting::History),
    );
    w.set_room_edit_history(readers);
    w.set_bool(BoolProp::RoomEditHistoryBusy, busy);
    w.set_bool(
        BoolProp::RoomEditMayTurnOnEncryption,
        powers.allow(RoomSetting::Encryption),
    );
    w.set_room_edit_encryption(form.encryption);
}
