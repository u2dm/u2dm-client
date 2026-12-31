use std::sync::Arc;

use super::RoomEdit;
use super::at_once::AtOnce;
use crate::app::event::{AppEvent, RoomEditEvent};
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{
    AddressForm, AddressRow, AddressStanding, AddressesStatus, DirectoryListing, RoomEditPage,
};
use crate::domain::room::RoomId;
use crate::domain::room_addresses::{
    AddressChange, AddressFailure, ListingFailure, RoomAddresses, ServerAddresses,
};
use crate::domain::room_creation::AliasLocalpart;
use crate::domain::room_edit::RoomSetting;
use crate::domain::user_info::server_part;
use crate::ports::matrix::RoomAddressPort;

struct Work {
    change: AddressChange,
    published: AtOnce<RoomAddresses>,
}

struct Listing {
    request: u64,
    listed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lookup {
    Unasked,
    Asked(u64),
    Overtaken(u64),
    Landed,
    Failed,
}

pub(super) struct Addresses {
    server: String,
    known: Option<ServerAddresses>,
    lookup: Lookup,
    order: Vec<String>,
    work: Option<Work>,
    listing: Option<Listing>,
    added: i32,
}

enum LocalChange {
    None,
    Gained,
    Lost,
}

pub(in crate::app) struct AddressOutcome {
    published: Option<RoomAddresses>,
    local: LocalChange,
    failure: Option<UserMessage>,
}

impl AddressOutcome {
    fn done(published: Option<RoomAddresses>, local: LocalChange) -> Self {
        Self {
            published,
            local,
            failure: None,
        }
    }

    fn failed(failure: UserMessage) -> Self {
        Self::failed_after(LocalChange::None, failure)
    }

    fn failed_after(local: LocalChange, failure: UserMessage) -> Self {
        Self {
            published: None,
            local,
            failure: Some(failure),
        }
    }
}

impl Addresses {
    pub(super) fn new(server: String) -> Self {
        Self {
            server,
            known: None,
            lookup: Lookup::Unasked,
            order: Vec::new(),
            work: None,
            listing: None,
            added: 0,
        }
    }

    pub(super) fn follow(&mut self, published: &RoomAddresses) {
        if self
            .work
            .as_ref()
            .is_some_and(|work| work.published.is_shown_by(published))
        {
            self.work = None;
        }
        self.keep_order(published);
    }

    pub(super) fn put_in_order(&mut self, published: &RoomAddresses) {
        self.order.clear();
        self.keep_order(published);
    }

    pub(super) fn view(&self, published: &RoomAddresses) -> AddressForm {
        let shown = self.shown(published);
        AddressForm {
            rows: self
                .order
                .iter()
                .filter_map(|alias| self.row(shown, alias))
                .collect(),
            server: self.server.clone(),
            status: match (&self.known, self.lookup) {
                (Some(_), _) => AddressesStatus::Ready,
                (None, Lookup::Failed) => AddressesStatus::Failed,
                (None, _) => AddressesStatus::Loading,
            },
            busy: self.work.is_some(),
            adding: self
                .work
                .as_ref()
                .is_some_and(|work| matches!(work.change, AddressChange::Add(_))),
            added: self.added,
            listing: DirectoryListing {
                listed: self.listing.as_ref().map_or_else(
                    || self.known.as_ref().is_some_and(|known| known.listed),
                    |change| change.listed,
                ),
                busy: self.listing.is_some(),
            },
        }
    }

    fn row(&self, shown: &RoomAddresses, alias: &str) -> Option<AddressRow> {
        let standing = if shown.main() == Some(alias) {
            AddressStanding::Main
        } else if shown.publishes(alias) {
            AddressStanding::Published
        } else if self.is_local(alias) {
            AddressStanding::Unpublished
        } else {
            return None;
        };
        Some(AddressRow {
            alias: alias.to_owned(),
            standing,
            busy: self
                .work
                .as_ref()
                .is_some_and(|work| work.change.alias() == alias),
        })
    }

    fn shown<'a>(&'a self, published: &'a RoomAddresses) -> &'a RoomAddresses {
        self.work
            .as_ref()
            .filter(|work| match work.change {
                AddressChange::MakeMain(_) | AddressChange::Publish(_) => true,
                AddressChange::Add(_) => work.published.is_accepted(),
                AddressChange::Remove(_) => false,
            })
            .map_or(published, |work| work.published.target())
    }

    fn is_local(&self, alias: &str) -> bool {
        self.known
            .as_ref()
            .is_some_and(|known| known.local.iter().any(|local| local == alias))
    }

    fn keep_order(&mut self, published: &RoomAddresses) {
        let shown = self.shown(published).clone();
        let local = self.known.iter().flat_map(|known| &known.local);
        let present: Vec<&str> = shown
            .all()
            .chain(published.all())
            .chain(local.map(String::as_str))
            .collect();
        let mut order: Vec<String> = self
            .order
            .iter()
            .filter(|alias| present.contains(&alias.as_str()))
            .cloned()
            .collect();
        for alias in present {
            if !order.iter().any(|kept| kept == alias) {
                order.push(alias.to_owned());
            }
        }
        self.order = order;
    }

    fn overtake_lookup(&mut self) {
        if let Lookup::Asked(request) = self.lookup {
            self.lookup = Lookup::Overtaken(request);
        }
    }

    fn note_local(&mut self, alias: &str, change: &LocalChange) {
        self.overtake_lookup();
        let Some(known) = self.known.as_mut() else {
            return;
        };
        known.local.retain(|local| local != alias);
        if matches!(change, LocalChange::Gained) {
            known.local.push(alias.to_owned());
        }
    }

    fn listing_answered(&mut self, request: u64, accepted: bool) {
        let Some(change) = self.listing.take_if(|listing| listing.request == request) else {
            return;
        };
        if !accepted {
            return;
        }
        self.overtake_lookup();
        if let Some(known) = self.known.as_mut() {
            known.listed = change.listed;
        }
    }

    fn settle(&mut self, request: u64, outcome: &AddressOutcome, published: &RoomAddresses) {
        let Some(mut work) = self.work.take_if(|work| work.published.is(request)) else {
            return;
        };
        let created = matches!(work.change, AddressChange::Add(_))
            && matches!(outcome.local, LocalChange::Gained);
        if created {
            self.added = self.added.wrapping_add(1);
        }
        if !matches!(outcome.local, LocalChange::None) {
            self.note_local(work.change.alias(), &outcome.local);
        }
        if outcome.failure.is_none() {
            let target = outcome.published.as_ref().unwrap_or(published);
            work.published.accept_as(target.clone());
            self.work = Some(work);
        }
        self.follow(published);
    }
}

fn creation_failure(failure: AddressFailure, alias: &str) -> UserMessage {
    match failure {
        AddressFailure::Taken => UserMessage::about(UserMessageKind::RoomAddressTaken, &alias),
        AddressFailure::Unusable => UserMessage::new(UserMessageKind::RoomAddressUnusable),
        AddressFailure::Refused => UserMessage::about(UserMessageKind::RoomAddressRefused, &alias),
        AddressFailure::Failed => UserMessage::about(UserMessageKind::RoomAddressAddFailed, &alias),
    }
}

struct Asked {
    port: Arc<dyn RoomAddressPort>,
    room_id: RoomId,
    change: AddressChange,
    published: bool,
    own: bool,
}

impl Asked {
    async fn answer(self) -> AddressOutcome {
        match &self.change {
            AddressChange::Add(alias) => self.add(alias).await,
            AddressChange::Publish(alias) => {
                self.republish(UserMessageKind::RoomAddressPublishFailed, alias)
                    .await
            }
            AddressChange::MakeMain(alias) => {
                self.republish(UserMessageKind::MainAddressChangeFailed, alias)
                    .await
            }
            AddressChange::Remove(alias) => self.remove(alias).await,
        }
    }

    async fn republish(&self, failed: UserMessageKind, alias: &str) -> AddressOutcome {
        match self.publish().await {
            Some(target) => AddressOutcome::done(Some(target), LocalChange::None),
            None => AddressOutcome::failed(UserMessage::about(failed, &alias)),
        }
    }

    async fn publish(&self) -> Option<RoomAddresses> {
        self.port
            .publish_address(&self.room_id, &self.change)
            .await
            .inspect_err(|e| {
                tracing::warn!(
                    room_id = %self.room_id,
                    change = ?self.change,
                    "failed to change the addresses the room publishes: {e}"
                );
            })
            .ok()
    }

    async fn add(&self, alias: &str) -> AddressOutcome {
        if let Err(failure) = self.port.create_address(&self.room_id, alias).await {
            return AddressOutcome::failed(creation_failure(failure, alias));
        }
        match self.publish().await {
            Some(target) => AddressOutcome::done(Some(target), LocalChange::Gained),
            None => AddressOutcome::failed_after(
                LocalChange::Gained,
                UserMessage::about(UserMessageKind::RoomAddressPublishFailed, &alias),
            ),
        }
    }

    async fn remove(&self, alias: &str) -> AddressOutcome {
        let failure = || UserMessage::about(UserMessageKind::RoomAddressRemoveFailed, &alias);
        let published = if self.published {
            let Some(target) = self.publish().await else {
                return AddressOutcome::failed(failure());
            };
            Some(target)
        } else {
            None
        };
        if self.own
            && let Err(e) = self.port.delete_address(alias).await
        {
            tracing::warn!(room_id = %self.room_id, alias, "failed to delete an address: {e}");
            return AddressOutcome::failed(failure());
        }
        AddressOutcome::done(published, LocalChange::Lost)
    }
}

impl RoomEdit {
    pub(in crate::app) fn load_addresses(&mut self, port: Arc<dyn RoomAddressPort>) {
        self.requests = self.requests.wrapping_add(1);
        let request = self.requests;
        let Some(form) = self.form.as_mut() else {
            return;
        };
        form.addresses.lookup = Lookup::Asked(request);
        let serial = form.serial;
        let room_id = form.room_id.clone();
        self.watching.spawn_reporting(&self.events, async move {
            let found = port
                .server_addresses(&room_id)
                .await
                .inspect_err(|e| {
                    tracing::warn!(%room_id, "failed to load the room's addresses: {e}");
                })
                .ok();
            AppEvent::RoomEdit(RoomEditEvent::AddressesFound {
                form: serial,
                request,
                found,
            })
        });
        self.publish();
    }

    pub(in crate::app) fn addresses_found(
        &mut self,
        port: Arc<dyn RoomAddressPort>,
        form: i32,
        request: u64,
        found: Option<ServerAddresses>,
    ) {
        let Some(form) = self.form_of(form) else {
            return;
        };
        if form.addresses.lookup == Lookup::Overtaken(request) {
            tracing::debug!(room = %form.room_id, "the addresses changed while they loaded, asking again");
            self.load_addresses(port);
            return;
        }
        if form.addresses.lookup != Lookup::Asked(request) {
            return;
        }
        form.addresses.lookup = if found.is_some() {
            Lookup::Landed
        } else {
            Lookup::Failed
        };
        if let Some(found) = found {
            tracing::debug!(room = %form.room_id, ?found, "the homeserver's addresses of the room");
            form.addresses.known = Some(found);
        }
        if let Some(settings) = &form.settings {
            form.addresses.keep_order(&settings.addresses);
        }
        self.publish();
    }

    pub(in crate::app) fn add_address(
        &mut self,
        port: Arc<dyn RoomAddressPort>,
        room_id: &RoomId,
        typed: &str,
    ) {
        let Some(form) = self.form.as_mut().filter(|form| form.room_id == *room_id) else {
            return;
        };
        let server = &form.addresses.server;
        match AliasLocalpart::parse(typed, server).map(|localpart| localpart.alias_on(server)) {
            Ok(alias) => self.change_address(port, room_id, AddressChange::Add(alias)),
            Err(problem) => {
                tracing::debug!(%room_id, ?problem, "not an address to add");
                form.page_error = UserMessage::new(UserMessageKind::RoomAddressUnusable);
                self.publish();
            }
        }
    }

    pub(in crate::app) fn change_address(
        &mut self,
        port: Arc<dyn RoomAddressPort>,
        room_id: &RoomId,
        change: AddressChange,
    ) {
        let request = self.requests.wrapping_add(1);
        let Some(form) = self.form.as_mut().filter(|form| form.room_id == *room_id) else {
            tracing::debug!(%room_id, "the room is not being edited, keeping its addresses");
            return;
        };
        let Some(settings) = form
            .settings
            .as_ref()
            .filter(|settings| settings.powers.allow(RoomSetting::Addresses))
        else {
            tracing::debug!(%room_id, "the room's addresses are not yours to change");
            return;
        };
        if form.addresses.work.is_some() {
            tracing::debug!(%room_id, "the room's addresses are already being changed");
            return;
        }
        self.requests = request;
        let published = &settings.addresses;
        let asked = Asked {
            port,
            room_id: room_id.clone(),
            published: published.publishes(change.alias()),
            own: server_part(change.alias()) == form.addresses.server,
            change: change.clone(),
        };
        form.page_error = UserMessage::default();
        form.addresses.work = Some(Work {
            published: AtOnce::new(request, published.clone(), published.after(&change)),
            change,
        });
        let serial = form.serial;
        self.writing.spawn_reporting(&self.events, async move {
            AppEvent::RoomEdit(RoomEditEvent::AddressChanged {
                form: serial,
                request,
                outcome: asked.answer().await,
            })
        });
        self.publish();
    }

    pub(in crate::app) fn address_changed(
        &mut self,
        form: i32,
        request: u64,
        outcome: AddressOutcome,
    ) {
        if let Some(shown) = self.form_of(form)
            && let Some(settings) = &shown.settings
        {
            shown
                .addresses
                .settle(request, &outcome, &settings.addresses);
        }
        if let Some(failure) = outcome.failure {
            self.tell_failure(form, RoomEditPage::Addresses, failure);
        }
        self.publish();
    }

    pub(in crate::app) fn list_in_directory(
        &mut self,
        port: Arc<dyn RoomAddressPort>,
        room_id: &RoomId,
        listed: bool,
    ) {
        let request = self.requests.wrapping_add(1);
        let Some(form) = self
            .form
            .as_mut()
            .filter(|form| form.room_id == *room_id && form.may_change(RoomSetting::Addresses))
        else {
            tracing::debug!(%room_id, "where the room is listed is not yours to change");
            return;
        };
        if form.addresses.listing.is_some() || form.addresses.known.is_none() {
            tracing::debug!(%room_id, "the directory listing is not known, or is being changed");
            return;
        }
        self.requests = request;
        form.page_error = UserMessage::default();
        form.addresses.listing = Some(Listing { request, listed });
        let serial = form.serial;
        let name = form.listed.name.clone();
        let room_id = room_id.clone();
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = port.set_listed(&room_id, listed).await.map_err(|failure| {
                let failed = match failure {
                    ListingFailure::Refused if listed => UserMessageKind::DirectoryListingRefused,
                    ListingFailure::Refused | ListingFailure::Failed => {
                        UserMessageKind::DirectoryListingFailed
                    }
                };
                UserMessage::about(failed, &name)
            });
            AppEvent::RoomEdit(RoomEditEvent::ListingChanged {
                form: serial,
                request,
                outcome,
            })
        });
        self.publish();
    }

    pub(in crate::app) fn listing_changed(
        &mut self,
        form: i32,
        request: u64,
        outcome: Result<(), UserMessage>,
    ) {
        if let Some(shown) = self.form_of(form) {
            shown.addresses.listing_answered(request, outcome.is_ok());
        }
        if let Err(message) = outcome {
            self.tell_failure(form, RoomEditPage::Addresses, message);
        }
        self.publish();
    }
}
