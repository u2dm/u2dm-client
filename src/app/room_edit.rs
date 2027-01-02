mod access;
mod addresses;
mod at_once;
mod changes;
mod privacy;
mod roles;
mod version;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use self::access::Access;
pub(super) use self::access::OfferedSpace;
pub(super) use self::addresses::AddressOutcome;
use self::addresses::Addresses;
use self::at_once::{AtOnce, NewValue};
use self::changes::{Change, PictureEdit, failure_message};
pub(super) use self::changes::{Detail, EditPorts};
use self::roles::RolesPage;
use self::version::{DefaultVersion, Replacement};
use super::event::{AppEvent, RoomEditEvent};
use super::input::EventSender;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{
    BannerShown, EditedAvatar, EditedBanner, RoomEditPage, RoomForm, ShownRoles, Toast,
};
use crate::domain::media::{AttachmentPick, PickedAttachment};
use crate::domain::room::{Room, RoomId, Space};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{RoomPicture, RoomSetting, RoomSettings};
use crate::ports::matrix::{RoomAddressPort, RoomEditPort, RoomInfoPort, UpgradePort};
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;

const SETTINGS_CHANNEL_CAP: usize = 4;

pub(super) struct FormPorts {
    pub(super) settings: Arc<dyn RoomEditPort>,
    pub(super) upgrades: Arc<dyn UpgradePort>,
}

pub(super) struct PagePorts {
    pub(super) addresses: Arc<dyn RoomAddressPort>,
    pub(super) members: Arc<dyn RoomInfoPort>,
}

#[derive(PartialEq, Eq)]
pub(super) struct ListedRoom {
    kind: RoomKind,
    name: String,
    topic: Option<String>,
    avatar_mxc: Option<String>,
    member_count: u64,
    may_edit: bool,
    in_call: bool,
    replacement: Replacement,
    roles: ShownRoles,
}

impl ListedRoom {
    pub(super) fn of_room(room: &Room, roles: ShownRoles) -> Self {
        Self {
            kind: RoomKind::Room,
            name: room.display_name.clone(),
            topic: room.topic.clone(),
            avatar_mxc: room.avatar_mxc.clone(),
            member_count: room.member_count,
            may_edit: room.may_edit,
            in_call: room.call.is_some(),
            replacement: Replacement::of(room),
            roles,
        }
    }

    pub(super) fn of_space(space: &Space, roles: ShownRoles) -> Self {
        Self {
            kind: RoomKind::Space,
            name: space.name.clone(),
            topic: None,
            avatar_mxc: space.avatar_mxc.clone(),
            member_count: space.member_count,
            may_edit: space.powers.edit,
            in_call: false,
            replacement: Replacement::None,
            roles,
        }
    }

    pub(super) const fn may_edit(&self) -> bool {
        self.may_edit
    }

    pub(super) fn or_in_your_call(self, joined: bool) -> Self {
        Self {
            in_call: self.in_call || joined,
            ..self
        }
    }

    fn caught_up_with(&self, settings: &RoomSettings) -> bool {
        let name = settings.name.trim();
        (name.is_empty() || self.name.trim() == name)
            && self.topic_caught_up_with(settings.topic.trim())
            && (settings.avatar_mxc.is_none() || self.avatar_mxc == settings.avatar_mxc)
    }

    fn topic_caught_up_with(&self, topic: &str) -> bool {
        match self.kind {
            RoomKind::Room => self.topic.as_deref().unwrap_or_default().trim() == topic,
            RoomKind::Space => true,
        }
    }
}

struct Form {
    serial: i32,
    room_id: RoomId,
    listed: ListedRoom,
    settings: Option<RoomSettings>,
    shown_banner: BannerShown,
    avatar: PictureEdit,
    banner: PictureEdit,
    picking: Option<RoomPicture>,
    errors: BTreeMap<RoomSetting, UserMessage>,
    page: RoomEditPage,
    page_error: UserMessage,
    at_once: BTreeMap<RoomSetting, AtOnce<NewValue>>,
    access: Access,
    addresses: Addresses,
    roles_page: RolesPage,
}

impl Form {
    fn may_change(&self, setting: RoomSetting) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|settings| settings.powers.allow(setting))
    }

    fn detail(&self, setting: RoomSetting) -> Option<Detail> {
        Detail::in_room(setting, self.settings.as_ref()?, &self.shown_banner)
    }

    fn changes(&self, name: &str, topic: &str) -> Vec<Change> {
        let Some(settings) = &self.settings else {
            return Vec::new();
        };
        [
            Change::of_text(name, &settings.name, Change::Name),
            Change::of_text(topic, &settings.topic, Change::Topic),
            self.avatar.change(RoomPicture::Avatar),
            self.banner.change(RoomPicture::Banner),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn shows(&self, write: &Write) -> bool {
        let Some(target) = &write.target else {
            return false;
        };
        let caught_up = self
            .settings
            .as_ref()
            .is_some_and(|settings| self.listed.caught_up_with(settings));
        caught_up
            && self
                .detail(write.setting)
                .is_some_and(|now| now == *target || write.before.as_ref() != Some(&now))
    }

    fn lacks_a_name(&self, typed: &str) -> bool {
        self.listed.kind == RoomKind::Space
            && typed.trim().is_empty()
            && self.may_change(RoomSetting::Name)
    }

    fn picture_mut(&mut self, picture: RoomPicture) -> &mut PictureEdit {
        match picture {
            RoomPicture::Avatar => &mut self.avatar,
            RoomPicture::Banner => &mut self.banner,
        }
    }

    fn has_own(&self, picture: RoomPicture) -> bool {
        match picture {
            RoomPicture::Avatar => self
                .settings
                .as_ref()
                .is_some_and(|settings| settings.avatar_mxc.is_some()),
            RoomPicture::Banner => self.shown_banner.is_set(),
        }
    }

    fn forget_edit(&mut self, setting: RoomSetting) {
        match setting {
            RoomSetting::Avatar => self.avatar = PictureEdit::Kept,
            RoomSetting::Banner => self.banner = PictureEdit::Kept,
            RoomSetting::Name
            | RoomSetting::Topic
            | RoomSetting::Access
            | RoomSetting::Addresses
            | RoomSetting::History
            | RoomSetting::Encryption
            | RoomSetting::Roles => {}
        }
    }

    fn view(&self, saving: bool, default_version: &DefaultVersion) -> Option<RoomForm> {
        let settings = self.settings.clone()?;
        let shown = self.with_new_values(settings.clone());
        Some(RoomForm {
            serial: self.serial,
            room_id: self.room_id.clone(),
            kind: self.listed.kind,
            shown_name: self.listed.name.clone(),
            avatar: match &self.avatar {
                PictureEdit::Kept => EditedAvatar::Kept {
                    mxc: self.listed.avatar_mxc.clone(),
                    own: settings.avatar_mxc.is_some(),
                },
                PictureEdit::Picked(picked) => EditedAvatar::Picked(picked.path.clone()),
                PictureEdit::Removed => EditedAvatar::Removed,
            },
            banner: match &self.banner {
                PictureEdit::Kept => EditedBanner::Kept(self.shown_banner.clone()),
                PictureEdit::Picked(picked) => EditedBanner::Picked(picked.path.clone()),
                PictureEdit::Removed => EditedBanner::Removed,
            },
            access: self
                .access
                .view(&shown.join_rule, self.is_changing(RoomSetting::Access)),
            addresses: self.addresses.view(&settings.addresses),
            history: self.history(&shown),
            encryption: self.encryption(&settings),
            version: self.version(&settings, default_version),
            roles: self.roles_page.view(&self.listed.roles),
            settings,
            picking: self.picking,
            saving,
            errors: self.errors.values().cloned().collect(),
            page: self.page,
            page_error: self.page_error.clone(),
        })
    }
}

struct Write {
    form: i32,
    setting: RoomSetting,
    before: Option<Detail>,
    target: Option<Detail>,
}

pub(super) struct RoomEdit {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    files: Arc<dyn MediaFilePort>,
    watching: TaskGroup,
    picking: TaskGroup,
    writing: TaskGroup,
    listing: TaskGroup,
    form: Option<Form>,
    serial: i32,
    writes: HashMap<u64, Write>,
    requests: u64,
    default_version: DefaultVersion,
}

impl RoomEdit {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        files: Arc<dyn MediaFilePort>,
    ) -> Self {
        Self {
            output,
            events,
            files,
            watching: TaskGroup::new("room-edit"),
            picking: TaskGroup::new("room-edit-picks"),
            writing: TaskGroup::new("room-edit-writes"),
            listing: TaskGroup::new("room-edit-members"),
            form: None,
            serial: 0,
            writes: HashMap::new(),
            requests: 0,
            default_version: DefaultVersion::Unread,
        }
    }

    pub(super) fn edited_room(&self) -> Option<&RoomId> {
        self.form.as_ref().map(|form| &form.room_id)
    }

    pub(super) fn open(
        &mut self,
        ports: FormPorts,
        room_id: &RoomId,
        listed: ListedRoom,
        server: String,
    ) {
        let shown = self
            .form
            .as_ref()
            .is_some_and(|form| form.room_id == *room_id && form.settings.is_some());
        if shown {
            tracing::debug!(%room_id, "the room is already being edited");
            return;
        }
        self.drop_form();
        self.serial = self.serial.wrapping_add(1);
        let form = self.serial;
        tracing::debug!(%room_id, form, "editing the room");
        self.form = Some(Form {
            serial: form,
            room_id: room_id.clone(),
            roles_page: RolesPage::new(&listed.roles.present),
            listed,
            settings: None,
            shown_banner: BannerShown::Unknown,
            avatar: PictureEdit::Kept,
            banner: PictureEdit::Kept,
            picking: None,
            errors: BTreeMap::new(),
            page: RoomEditPage::Form,
            page_error: UserMessage::default(),
            at_once: BTreeMap::new(),
            access: Access::default(),
            addresses: Addresses::new(server),
        });
        self.publish();
        self.read_default_version(ports.upgrades);
        let port = ports.settings;
        let room_id = room_id.clone();
        self.watching.spawn_follow(
            &self.events,
            SETTINGS_CHANNEL_CAP,
            move |settings_tx| async move {
                if let Err(e) = port.follow_room(&room_id, settings_tx).await {
                    tracing::warn!(%room_id, "failed to follow the settings of the room: {e}");
                }
            },
            move |settings| AppEvent::RoomEdit(RoomEditEvent::Followed { form, settings }),
        );
    }

    pub(super) fn close(&mut self) {
        if self.form.is_some() {
            self.drop_form();
            self.publish();
        }
    }

    pub(super) fn show_page(&mut self, ports: PagePorts, page: RoomEditPage) {
        if self.saving() {
            tracing::debug!(?page, "the room is being saved, staying on its form");
            return;
        }
        let Some(form) = self.form.as_mut().filter(|form| form.page != page) else {
            return;
        };
        let Some(settings) = &form.settings else {
            return;
        };
        form.page = page;
        form.page_error = UserMessage::default();
        form.access.stop_choosing();
        if page == RoomEditPage::Addresses {
            form.addresses.put_in_order(&settings.addresses);
        }
        self.leave_members();
        match page {
            RoomEditPage::Addresses => self.load_addresses(ports.addresses),
            RoomEditPage::Roles => self.start_members(ports.members),
            RoomEditPage::Form
            | RoomEditPage::Access
            | RoomEditPage::History
            | RoomEditPage::Encryption
            | RoomEditPage::Permissions
            | RoomEditPage::Requests
            | RoomEditPage::Banned
            | RoomEditPage::Version => {}
        }
        self.publish();
    }

    pub(super) fn followed(&mut self, serial: i32, settings: RoomSettings) {
        let Some(form) = self.form_of(serial) else {
            return;
        };
        form.settings = Some(settings);
        self.settle();
        self.publish();
    }

    pub(super) fn follow_room(
        &mut self,
        port: Option<Arc<dyn RoomInfoPort>>,
        listed: Option<ListedRoom>,
    ) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Some(listed) = listed else {
            tracing::debug!(room = %form.room_id, "the room being edited is no longer listed");
            self.close();
            return;
        };
        if form.listed == listed {
            return;
        }
        let members_moved = form.listed.member_count != listed.member_count;
        let roles_moved = form.listed.roles.present != listed.roles.present;
        form.listed = listed;
        if let Some(port) = port {
            if roles_moved {
                self.relist_members(Arc::clone(&port));
            }
            if members_moved {
                self.refetch_members(port);
            }
        }
        self.settle();
        self.publish();
    }

    pub(super) fn follow_banner(&mut self, shown: BannerShown) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        if form.shown_banner == shown {
            return;
        }
        form.shown_banner = shown;
        self.settle();
        self.publish();
    }

    pub(super) fn pick(&mut self, picture: RoomPicture) {
        if self.saving() {
            return;
        }
        let Some(form) = self.form.as_mut().filter(|form| form.picking.is_none()) else {
            return;
        };
        form.picking = Some(picture);
        let serial = form.serial;
        self.publish();
        let files = Arc::clone(&self.files);
        self.picking.spawn_reporting(&self.events, async move {
            let picked = match files.pick_attachment(AttachmentPick::Image).await {
                Ok(picked) => picked.filter(PickedAttachment::is_image),
                Err(e) => {
                    tracing::warn!(?picture, "no image was picked for the room: {e}");
                    None
                }
            };
            AppEvent::RoomEdit(RoomEditEvent::Picked {
                form: serial,
                picture,
                picked: picked.map(Box::new),
            })
        });
    }

    pub(super) fn picked(
        &mut self,
        serial: i32,
        picture: RoomPicture,
        picked: Option<Box<PickedAttachment>>,
    ) {
        let Some(form) = self.form_of(serial) else {
            return;
        };
        form.picking = None;
        if let Some(picked) = picked {
            *form.picture_mut(picture) = PictureEdit::Picked(picked);
            form.errors.remove(&picture.setting());
        }
        self.publish();
    }

    pub(super) fn remove(&mut self, picture: RoomPicture) {
        if self.saving() {
            return;
        }
        let Some(form) = self.form.as_mut() else {
            return;
        };
        *form.picture_mut(picture) = if form.has_own(picture) {
            PictureEdit::Removed
        } else {
            PictureEdit::Kept
        };
        form.errors.remove(&picture.setting());
        self.publish();
    }

    pub(super) fn save(&mut self, ports: &EditPorts, room_id: &RoomId, name: &str, topic: &str) {
        if self.saving() {
            tracing::debug!(%room_id, "the room is already being saved");
            return;
        }
        let Some(changes) = self.changes_to_save(room_id, name, topic) else {
            return;
        };
        if changes.is_empty() {
            tracing::debug!(%room_id, "nothing about the room was changed");
            self.close();
            return;
        }
        for change in changes {
            self.write(ports.clone(), change);
        }
        self.publish();
    }

    pub(super) fn written(&mut self, request: u64, outcome: Result<Detail, UserMessage>) {
        let Some(mut write) = self.writes.remove(&request) else {
            return;
        };
        let form = self.form.as_mut().filter(|form| form.serial == write.form);
        match (form, outcome) {
            (Some(_), Ok(detail)) => {
                write.target = Some(detail);
                self.writes.insert(request, write);
                self.settle();
            }
            (Some(form), Err(message)) => {
                form.errors.insert(write.setting, message);
            }
            (None, Ok(_)) => {}
            (None, Err(message)) => show_toast(self.output.as_ref(), Toast::Error(message)),
        }
        self.publish();
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(
            self.watching.restart(),
            self.picking.restart(),
            self.writing.restart(),
            self.listing.restart()
        );
        self.form = None;
        self.writes.clear();
        self.default_version = DefaultVersion::Unread;
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.watching.shutdown(),
            self.picking.shutdown(),
            self.writing.shutdown(),
            self.listing.shutdown()
        );
    }

    fn form_of(&mut self, serial: i32) -> Option<&mut Form> {
        self.form.as_mut().filter(|form| form.serial == serial)
    }

    fn tell_failure(&mut self, serial: i32, page: RoomEditPage, message: UserMessage) {
        match self.form_of(serial).filter(|form| form.page == page) {
            Some(form) => form.page_error = message,
            None => show_toast(self.output.as_ref(), Toast::Error(message)),
        }
    }

    fn saving(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| self.writes.values().any(|write| write.form == form.serial))
    }

    fn drop_form(&mut self) {
        self.watching.cancel_and_detach();
        self.picking.cancel_and_detach();
        self.listing.cancel_and_detach();
        self.form = None;
        self.writes.retain(|_, write| write.target.is_none());
    }

    fn changes_to_save(
        &mut self,
        room_id: &RoomId,
        name: &str,
        topic: &str,
    ) -> Option<Vec<Change>> {
        let Some(form) = self
            .form
            .as_mut()
            .filter(|form| form.room_id == *room_id && form.settings.is_some())
        else {
            tracing::debug!(%room_id, "the room is not being edited, not saving it");
            return None;
        };
        form.errors.clear();
        if form.lacks_a_name(name) {
            tracing::debug!(%room_id, "a space needs a name, not saving it without one");
            let missing = UserMessage::new(UserMessageKind::RoomNameMissing);
            form.errors.insert(RoomSetting::Name, missing);
            self.publish();
            return None;
        }
        Some(form.changes(name, topic))
    }

    fn write(&mut self, ports: EditPorts, change: Change) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let setting = change.setting();
        self.requests = self.requests.wrapping_add(1);
        let request = self.requests;
        self.writes.insert(
            request,
            Write {
                form: form.serial,
                setting,
                before: form.detail(setting),
                target: None,
            },
        );
        let room_id = form.room_id.clone();
        let name = form.listed.name.clone();
        let failed = change.failure(form.listed.kind);
        self.writing.spawn_reporting(&self.events, async move {
            let outcome = change.write(&ports, &room_id).await.map_err(|e| {
                tracing::warn!(%room_id, ?setting, "failed to change the room: {e}");
                failure_message(failed, &e, &name)
            });
            AppEvent::RoomEdit(RoomEditEvent::Written {
                request,
                room_id,
                outcome,
            })
        });
    }

    fn settle(&mut self) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        if let Some(settings) = &form.settings {
            form.access.follow(&settings.join_rule);
            form.addresses.follow(&settings.addresses);
        }
        form.settle_at_once();
        let waiting = self.writes.len();
        self.writes.retain(|_, write| {
            if write.form != form.serial || !form.shows(write) {
                return true;
            }
            form.forget_edit(write.setting);
            false
        });
        let settled = self.writes.len() < waiting;
        if settled
            && !self.saving()
            && self
                .form
                .as_ref()
                .is_some_and(|form| form.errors.is_empty())
        {
            tracing::debug!("the room shows every change, closing its form");
            self.drop_form();
        }
    }

    fn publish(&self) {
        let view = self
            .form
            .as_ref()
            .and_then(|form| form.view(self.saving(), &self.default_version));
        self.output
            .publish(Box::new(move |state| state.room_edit = view));
    }
}
