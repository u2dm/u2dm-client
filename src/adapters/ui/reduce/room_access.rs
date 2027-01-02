use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::{admitted_space_to_dto, room_address_to_dto};
use crate::adapters::ui::fields::{AdmittedSpaceFields, RoomAddressFields};
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::apply_reconcile;
use crate::commands::view::{AccessForm, AddressForm, AdmittedSpace, RoomForm};
use crate::domain::room_edit::RoomSetting;
use crate::util::saturating_i32;

pub(super) fn show_access<B: UiBackend>(
    w: &B::Window,
    shown: Option<&RoomForm>,
    form: &RoomForm,
    ctx: &UiEventContext<'_, B>,
) {
    let AccessForm {
        policy,
        busy,
        spaces,
        others_ask,
    } = &form.access;
    w.set_bool(
        BoolProp::RoomEditMayChangeAccess,
        form.settings.powers.allow(RoomSetting::Access),
    );
    w.set_bool(
        BoolProp::RoomEditAdmitsSpaces,
        form.settings.version.admits_spaces,
    );
    w.set_bool(
        BoolProp::RoomEditAdmitsRequests,
        form.settings.version.admits_requests,
    );
    w.set_bool(
        BoolProp::RoomEditAdmitsRequestsBesideSpaces,
        form.settings.version.admits_requests_beside_spaces,
    );
    w.set_bool(BoolProp::RoomEditOffersRequests, others_ask.is_some());
    w.set_bool(BoolProp::RoomEditOthersAsk, others_ask.unwrap_or_default());
    w.set_text(StringProp::RoomEditVersion, &form.settings.version.id);
    w.set_room_edit_access(*policy);
    w.set_bool(BoolProp::RoomEditAccessBusy, *busy);
    let admitted: Vec<&AdmittedSpace> = spaces.iter().filter(|space| space.admitted).collect();
    w.set_int(
        IntProp::RoomEditAdmittedSpaces,
        saturating_i32(admitted.len()),
    );
    w.set_text(
        StringProp::RoomEditAdmittedSpace,
        match admitted.as_slice() {
            [only] => only.name.as_deref().unwrap_or_default(),
            _ => "",
        },
    );
    apply_reconcile(
        &ctx.models.admitted_spaces,
        spaces,
        shown.map_or(&[] as &[_], |shown| shown.access.spaces.as_slice()),
        &|space| space.id.as_ref(),
        &|space| B::AdmittedSpace::from(admitted_space_to_dto(space)),
        &B::AdmittedSpace::id,
    );
}

pub(super) fn show_addresses<B: UiBackend>(
    w: &B::Window,
    shown: Option<&RoomForm>,
    form: &RoomForm,
    ctx: &UiEventContext<'_, B>,
) {
    let AddressForm {
        rows,
        server,
        status,
        busy,
        adding,
        added,
        listing,
    } = &form.addresses;
    w.set_bool(
        BoolProp::RoomEditMayChangeAddresses,
        form.settings.powers.allow(RoomSetting::Addresses),
    );
    w.set_int(
        IntProp::RoomEditAddressCount,
        saturating_i32(form.settings.addresses.all().count()),
    );
    w.set_text(StringProp::RoomEditServer, server);
    w.set_room_edit_addresses_status(*status);
    w.set_bool(BoolProp::RoomEditAddressesBusy, *busy);
    w.set_bool(BoolProp::RoomEditAddingAddress, *adding);
    w.set_int(IntProp::RoomEditAddressesAdded, *added);
    w.set_bool(BoolProp::RoomEditListed, listing.listed);
    w.set_bool(BoolProp::RoomEditListingBusy, listing.busy);
    apply_reconcile(
        &ctx.models.room_addresses,
        rows,
        shown.map_or(&[] as &[_], |shown| shown.addresses.rows.as_slice()),
        &|row| row.alias.as_str(),
        &|row| B::RoomAddress::from(room_address_to_dto(row)),
        &B::RoomAddress::alias,
    );
}
