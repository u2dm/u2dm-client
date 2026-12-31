use slint::SharedString;

use crate::commands::view::{AddressRow, AddressStanding, AdmittedSpace};

pub struct AdmittedSpaceDto {
    pub id: SharedString,
    pub name: SharedString,
    pub admitted: bool,
}

pub struct RoomAddressDto {
    pub alias: SharedString,
    pub standing: AddressStanding,
    pub busy: bool,
}

pub fn admitted_space_to_dto(space: &AdmittedSpace) -> AdmittedSpaceDto {
    AdmittedSpaceDto {
        id: SharedString::from(space.id.as_ref()),
        name: SharedString::from(space.name.as_deref().unwrap_or_default()),
        admitted: space.admitted,
    }
}

pub fn room_address_to_dto(address: &AddressRow) -> RoomAddressDto {
    RoomAddressDto {
        alias: SharedString::from(&address.alias),
        standing: address.standing,
        busy: address.busy,
    }
}
