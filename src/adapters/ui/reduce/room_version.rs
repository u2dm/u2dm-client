use crate::adapters::ui::props::{BoolProp, StringProp, UiProps};
use crate::commands::view::{RoomForm, RoomUpgrade, VersionForm};

pub(super) fn show_version(w: &impl UiProps, form: &RoomForm) {
    let VersionForm { default, upgrade } = &form.version;
    w.set_text(
        StringProp::RoomEditDefaultVersion,
        default.as_deref().unwrap_or_default(),
    );
    w.set_bool(
        BoolProp::RoomEditUpgradeMakesYouTheOnlyOwner,
        matches!(upgrade, RoomUpgrade::Offered(offered) if offered.makes_you_the_only_owner),
    );
    w.set_room_edit_upgrade(upgrade);
}
