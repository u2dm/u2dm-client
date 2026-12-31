use async_trait::async_trait;

use super::{DemoAuthed, unavailable, unavailable_if};
use crate::adapters::demo::room_edit;
use crate::domain::room::RoomId;
use crate::domain::room_addresses::{
    AddressChange, AddressFailure, AddressResult, ListingFailure, ListingResult, RoomAddresses,
    ServerAddresses,
};
use crate::error::Result;
use crate::ports::matrix::RoomAddressPort;

#[async_trait]
impl RoomAddressPort for DemoAuthed {
    async fn server_addresses(&self, room_id: &RoomId) -> Result<ServerAddresses> {
        let found = self.with_server_addresses(room_id, |addresses| addresses.clone());
        room_edit::pause_loading_addresses().await;
        unavailable_if(
            room_edit::addresses_fail_to_load_now(),
            "listing a room's addresses",
        )?;
        found.ok_or_else(|| unavailable("listing a room's addresses"))
    }

    async fn create_address(&self, room_id: &RoomId, alias: &str) -> AddressResult {
        room_edit::pause().await;
        if room_edit::scenario().address_refused {
            return Err(AddressFailure::Refused);
        }
        let leads_here = self
            .with_server_addresses(room_id, |addresses| {
                addresses.local.iter().any(|local| local == alias)
            })
            .unwrap_or_default();
        if leads_here {
            return Ok(());
        }
        if self.address_taken(alias_localpart(alias)) {
            return Err(AddressFailure::Taken);
        }
        tracing::info!(%room_id, alias, "demo: the address is created");
        self.with_server_addresses(room_id, |addresses| addresses.local.push(alias.to_owned()));
        Ok(())
    }

    async fn delete_address(&self, alias: &str) -> Result<()> {
        room_edit::pause().await;
        unavailable_if(room_edit::scenario().removal_fails, "deleting an address")?;
        tracing::info!(alias, "demo: the address is deleted");
        if let Ok(mut rooms) = self.server_addresses.lock() {
            for addresses in rooms.values_mut() {
                addresses.local.retain(|local| local != alias);
            }
        }
        Ok(())
    }

    async fn publish_address(
        &self,
        room_id: &RoomId,
        change: &AddressChange,
    ) -> Result<RoomAddresses> {
        room_edit::pause().await;
        unavailable_if(
            room_edit::scenario().publish_fails,
            "publishing a room's addresses",
        )?;
        let addresses = self
            .settings_board(room_id)
            .map(|board| board.borrow().addresses.after(change))
            .ok_or_else(|| unavailable("publishing a room's addresses"))?;
        tracing::info!(%room_id, ?addresses, "demo: the room's published addresses are changed");
        let published = addresses.clone();
        self.echo_setting(room_id, move |settings| settings.addresses = published);
        Ok(addresses)
    }

    async fn set_listed(&self, room_id: &RoomId, listed: bool) -> ListingResult {
        room_edit::pause().await;
        if room_edit::scenario().listing_refused {
            return Err(ListingFailure::Refused);
        }
        tracing::info!(%room_id, listed, "demo: the room's directory listing is changed");
        self.with_server_addresses(room_id, |addresses| addresses.listed = listed)
            .ok_or(ListingFailure::Failed)
    }
}

impl DemoAuthed {
    fn with_server_addresses<T>(
        &self,
        room_id: &RoomId,
        act: impl FnOnce(&mut ServerAddresses) -> T,
    ) -> Option<T> {
        let at_first = self.access_at_first(room_id).on_server;
        let mut rooms = self.server_addresses.lock().ok()?;
        Some(act(rooms.entry(room_id.clone()).or_insert(at_first)))
    }
}

fn alias_localpart(alias: &str) -> &str {
    let name = alias.trim_start_matches('#');
    name.split_once(':')
        .map_or(name, |(localpart, _)| localpart)
}
