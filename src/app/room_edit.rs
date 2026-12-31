mod changes;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use self::changes::{Change, PictureEdit, failure_message};
pub(super) use self::changes::{Detail, EditPorts};
use super::event::{AppEvent, RoomEditEvent};
use super::input::EventSender;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::UserMessage;
use crate::commands::view::{BannerShown, EditedAvatar, EditedBanner, RoomForm, Toast};
use crate::domain::media::{AttachmentPick, PickedAttachment};
use crate::domain::room::{Room, RoomId};
use crate::domain::room_edit::{RoomPicture, RoomSetting, RoomSettings};
use crate::ports::matrix::RoomEditPort;
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;

const SETTINGS_CHANNEL_CAP: usize = 4;

#[derive(PartialEq, Eq)]
struct ListedRoom {
    name: String,
    topic: Option<String>,
    avatar_mxc: Option<String>,
}

impl ListedRoom {
    fn of(room: &Room) -> Self {
        Self {
            name: room.display_name.clone(),
            topic: room.topic.clone(),
            avatar_mxc: room.avatar_mxc.clone(),
        }
    }

    fn caught_up_with(&self, settings: &RoomSettings) -> bool {
        let name = settings.name.trim();
        let topic = self.topic.as_deref().unwrap_or_default();
        (name.is_empty() || self.name.trim() == name)
            && topic.trim() == settings.topic.trim()
            && (settings.avatar_mxc.is_none() || self.avatar_mxc == settings.avatar_mxc)
    }
}

struct Form {
    serial: i32,
    room_id: RoomId,
    listed: ListedRoom,
    settings: Option<RoomSettings>,
    shown_banner: Option<BannerShown>,
    avatar: PictureEdit,
    banner: PictureEdit,
    picking: Option<RoomPicture>,
    errors: BTreeMap<RoomSetting, UserMessage>,
}

impl Form {
    fn detail(&self, setting: RoomSetting) -> Option<Detail> {
        Detail::in_room(setting, self.settings.as_ref()?, self.shown_banner.as_ref())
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
        if write.setting == RoomSetting::Banner && self.shown_banner.is_none() {
            return true;
        }
        let caught_up = self
            .settings
            .as_ref()
            .is_some_and(|settings| self.listed.caught_up_with(settings));
        caught_up
            && self
                .detail(write.setting)
                .is_some_and(|now| now == *target || write.before.as_ref() != Some(&now))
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
            RoomPicture::Banner => self.shown_banner.as_ref().is_some_and(BannerShown::is_set),
        }
    }

    fn forget_edit(&mut self, setting: RoomSetting) {
        match setting {
            RoomSetting::Avatar => self.avatar = PictureEdit::Kept,
            RoomSetting::Banner => self.banner = PictureEdit::Kept,
            RoomSetting::Name | RoomSetting::Topic => {}
        }
    }

    fn view(&self, saving: bool) -> Option<RoomForm> {
        let settings = self.settings.clone()?;
        Some(RoomForm {
            serial: self.serial,
            room_id: self.room_id.clone(),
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
                PictureEdit::Kept => {
                    EditedBanner::Kept(self.shown_banner.clone().unwrap_or(BannerShown::Unknown))
                }
                PictureEdit::Picked(picked) => EditedBanner::Picked(picked.path.clone()),
                PictureEdit::Removed => EditedBanner::Removed,
            },
            settings,
            picking: self.picking,
            saving,
            errors: self.errors.values().cloned().collect(),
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
    form: Option<Form>,
    serial: i32,
    writes: HashMap<u64, Write>,
    requests: u64,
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
            form: None,
            serial: 0,
            writes: HashMap::new(),
            requests: 0,
        }
    }

    pub(super) fn edited_room(&self) -> Option<&RoomId> {
        self.form.as_ref().map(|form| &form.room_id)
    }

    pub(super) fn open(&mut self, port: Arc<dyn RoomEditPort>, room: &Room) {
        let shown = self
            .form
            .as_ref()
            .is_some_and(|form| form.room_id == room.id && form.settings.is_some());
        if shown {
            tracing::debug!(room = %room.id, "the room is already being edited");
            return;
        }
        self.drop_form();
        self.serial = self.serial.wrapping_add(1);
        let form = self.serial;
        tracing::debug!(room = %room.id, form, "editing the room");
        self.form = Some(Form {
            serial: form,
            room_id: room.id.clone(),
            listed: ListedRoom::of(room),
            settings: None,
            shown_banner: None,
            avatar: PictureEdit::Kept,
            banner: PictureEdit::Kept,
            picking: None,
            errors: BTreeMap::new(),
        });
        self.publish();
        let room_id = room.id.clone();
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

    pub(super) fn followed(&mut self, serial: i32, settings: RoomSettings) {
        let Some(form) = self.form_of(serial) else {
            return;
        };
        form.settings = Some(settings);
        self.settle();
        self.publish();
    }

    pub(super) fn follow_room(&mut self, room: Option<&Room>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Some(room) = room else {
            tracing::debug!(room = %form.room_id, "the room being edited is no longer listed");
            self.close();
            return;
        };
        let listed = ListedRoom::of(room);
        if form.listed == listed {
            return;
        }
        form.listed = listed;
        self.settle();
        self.publish();
    }

    pub(super) fn follow_banner(&mut self, shown: Option<BannerShown>) {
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
        let Some(form) = self
            .form
            .as_mut()
            .filter(|form| form.room_id == *room_id && form.settings.is_some())
        else {
            tracing::debug!(%room_id, "the room is not being edited, not saving it");
            return;
        };
        form.errors.clear();
        let changes = form.changes(name, topic);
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
            self.writing.restart()
        );
        self.form = None;
        self.writes.clear();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.watching.shutdown(),
            self.picking.shutdown(),
            self.writing.shutdown()
        );
    }

    fn form_of(&mut self, serial: i32) -> Option<&mut Form> {
        self.form.as_mut().filter(|form| form.serial == serial)
    }

    fn saving(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|form| self.writes.values().any(|write| write.form == form.serial))
    }

    fn drop_form(&mut self) {
        self.watching.cancel_and_detach();
        self.picking.cancel_and_detach();
        self.form = None;
        self.writes.retain(|_, write| write.target.is_none());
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
        self.writing.spawn_reporting(&self.events, async move {
            let failed = change.failure();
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
        let view = self.form.as_ref().and_then(|form| form.view(self.saving()));
        self.output
            .publish(Box::new(move |state| state.room_edit = view));
    }
}
