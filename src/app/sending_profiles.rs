use std::collections::HashSet;
use std::sync::Arc;

use tokio::sync::mpsc;

use super::event::{ActionOutcome, AppEvent, SettingsEvent};
use super::input::EventSender;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{SendingProfilesView, Toast};
use crate::domain::media::AvatarImage;
use crate::domain::message_profile::ProfileAvatar;
use crate::domain::profile_book::{DefaultProfile, ProfileBook, ProfileShelf, SavedProfile};
use crate::domain::room::RoomId;
use crate::ports::matrix::ProfilePort;
use crate::ports::output::AppOutputPort;

const BOOK_CHANNEL_CAP: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Queued,
    Sending,
    AwaitingEcho,
}

struct PendingDefault {
    request: u64,
    room_id: RoomId,
    default: DefaultProfile,
    stage: Stage,
}

pub(super) struct Chosen {
    pub(super) profile: Option<SavedProfile>,
    pub(super) text: String,
}

pub(super) struct ProfileSource {
    shelf: Option<ProfileShelf>,
    global: ProfileBook,
    port: Option<Arc<dyn ProfilePort>>,
}

impl ProfileSource {
    pub(super) async fn chosen(self, room_id: &RoomId, typed: &str) -> Chosen {
        let shelved = self.shelf_for(room_id).await;
        let choice = shelved.choose(typed);
        Chosen {
            profile: choice.profile.cloned(),
            text: choice.text.to_owned(),
        }
    }

    async fn shelf_for(self, room_id: &RoomId) -> ProfileShelf {
        if let Some(shelf) = self.shelf {
            return shelf;
        }
        let room = match &self.port {
            Some(port) => port.room_profiles(room_id).await.unwrap_or_else(|e| {
                tracing::warn!(%room_id, "sending without the room's saved profiles, which failed to load: {e}");
                ProfileBook::default()
            }),
            None => ProfileBook::default(),
        };
        ProfileShelf {
            room,
            global: self.global,
        }
    }
}

pub(super) struct SendingProfiles {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    follow: TaskGroup,
    writes: TaskGroup,
    avatars: TaskGroup,
    port: Option<Arc<dyn ProfilePort>>,
    global: Option<ProfileBook>,
    room_id: Option<RoomId>,
    room: Option<ProfileBook>,
    pending: Vec<PendingDefault>,
    asked_avatars: HashSet<String>,
    avatars_landed: u64,
    watch: u64,
    requests: u64,
}

impl SendingProfiles {
    pub(super) fn new(output: Arc<dyn AppOutputPort>, events: EventSender) -> Self {
        Self {
            output,
            events,
            follow: TaskGroup::new("room-profiles-follow"),
            writes: TaskGroup::new("room-profiles-writes"),
            avatars: TaskGroup::new("room-profiles-avatars"),
            port: None,
            global: None,
            room_id: None,
            room: None,
            pending: Vec::new(),
            asked_avatars: HashSet::new(),
            avatars_landed: 0,
            watch: 0,
            requests: 0,
        }
    }

    pub(super) fn begin(&mut self, port: Arc<dyn ProfilePort>) {
        self.port = Some(port);
        if let Some(room_id) = self.room_id.take() {
            self.follow(room_id);
        }
    }

    pub(super) fn follow(&mut self, room_id: RoomId) {
        if self.room_id.as_ref() == Some(&room_id) {
            return;
        }
        self.follow.cancel_and_detach();
        self.watch = self.watch.wrapping_add(1);
        self.pending
            .retain(|pending| pending.stage != Stage::AwaitingEcho || pending.room_id == room_id);
        self.room_id = Some(room_id.clone());
        self.room = None;
        self.publish();
        let Some(port) = self.port.clone() else {
            return;
        };
        tracing::debug!(%room_id, watch = self.watch, "following the room's saved profiles");
        let watch = self.watch;
        self.follow.spawn_follow(
            &self.events,
            BOOK_CHANNEL_CAP,
            move |book_tx| async move { follow_room(port.as_ref(), &room_id, book_tx).await },
            move |book| {
                AppEvent::Settings(SettingsEvent::RoomProfilesFollowed {
                    watch,
                    book: Box::new(book),
                })
            },
        );
    }

    pub(super) fn clear(&mut self) {
        self.follow.cancel_and_detach();
        self.watch = self.watch.wrapping_add(1);
        self.pending
            .retain(|pending| pending.stage != Stage::AwaitingEcho);
        self.room_id = None;
        self.room = None;
        self.publish();
    }

    pub(super) fn room_followed(&mut self, watch: u64, book: ProfileBook) {
        if watch != self.watch {
            return;
        }
        if let Some(room_id) = &self.room_id {
            tracing::debug!(%room_id, profiles = book.profiles.len(), "the room's saved profiles changed");
            self.pending.retain(|pending| {
                pending.stage != Stage::AwaitingEcho
                    || pending.room_id != *room_id
                    || pending.default != book.default
            });
        }
        self.fetch_avatars(&book);
        self.room = Some(book);
        self.publish();
    }

    pub(super) fn avatars_landed(&mut self) {
        self.avatars_landed = self.avatars_landed.wrapping_add(1);
        self.publish();
    }

    pub(super) fn global_followed(&mut self, book: &ProfileBook) {
        if self.global.as_ref() == Some(book) {
            return;
        }
        self.global = Some(book.clone());
        self.publish();
    }

    pub(super) fn set_default(&mut self, room_id: RoomId, default: DefaultProfile) {
        if self.room_id.as_ref() != Some(&room_id) {
            tracing::debug!(%room_id, "not choosing a profile for a room that is not open");
            return;
        }
        if self.shown_default() == Some(&default) {
            return;
        }
        tracing::debug!(%room_id, ?default, "choosing the room's default profile");
        self.requests = self.requests.wrapping_add(1);
        self.pending.push(PendingDefault {
            request: self.requests,
            room_id,
            default,
            stage: Stage::Queued,
        });
        self.send_next();
        self.publish();
    }

    pub(super) fn default_written(&mut self, request: u64, outcome: ActionOutcome) {
        let Some(position) = self
            .pending
            .iter()
            .position(|pending| pending.request == request)
        else {
            return;
        };
        let awaits_echo = self.pending.get(position).is_some_and(|pending| {
            self.room_id.as_ref() == Some(&pending.room_id)
                && self
                    .room
                    .as_ref()
                    .is_none_or(|book| book.default != pending.default)
        });
        if outcome == ActionOutcome::Failed {
            self.pending.remove(position);
            show_toast(
                self.output.as_ref(),
                Toast::Error(UserMessage::new(UserMessageKind::RoomProfileNotChanged)),
            );
        } else if !awaits_echo {
            self.pending.remove(position);
        } else if let Some(pending) = self.pending.get_mut(position) {
            pending.stage = Stage::AwaitingEcho;
        }
        self.send_next();
        self.publish();
    }

    pub(super) fn source_for(&self, room_id: &RoomId) -> ProfileSource {
        let opened = self
            .shelf()
            .filter(|_| self.room_id.as_ref() == Some(room_id));
        ProfileSource {
            shelf: opened,
            global: self.global.clone().unwrap_or_default(),
            port: self.port.clone(),
        }
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(
            self.follow.restart(),
            self.writes.restart(),
            self.avatars.restart()
        );
        self.forget();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.follow.shutdown(),
            self.writes.shutdown(),
            self.avatars.shutdown()
        );
    }

    fn forget(&mut self) {
        self.watch = self.watch.wrapping_add(1);
        self.port = None;
        self.global = None;
        self.room_id = None;
        self.room = None;
        self.pending.clear();
        self.asked_avatars.clear();
        self.publish();
    }

    fn shown_default(&self) -> Option<&DefaultProfile> {
        let room_id = self.room_id.as_ref()?;
        self.pending
            .iter()
            .rev()
            .find(|pending| pending.room_id == *room_id)
            .map(|pending| &pending.default)
            .or_else(|| self.room.as_ref().map(|book| &book.default))
    }

    fn shelf(&self) -> Option<ProfileShelf> {
        let mut room = self.room.clone()?;
        if let Some(default) = self.shown_default() {
            room.default = default.clone();
        }
        Some(ProfileShelf {
            room,
            global: self.global.clone().unwrap_or_default(),
        })
    }

    fn send_next(&mut self) {
        if self
            .pending
            .iter()
            .any(|pending| pending.stage == Stage::Sending)
        {
            return;
        }
        let Some(port) = self.port.clone() else {
            return;
        };
        let Some(next) = self
            .pending
            .iter_mut()
            .find(|pending| pending.stage == Stage::Queued)
        else {
            return;
        };
        next.stage = Stage::Sending;
        let request = next.request;
        let room_id = next.room_id.clone();
        let default = next.default.clone();
        self.writes.spawn_reporting(&self.events, async move {
            let outcome = match port.set_room_default(&room_id, &default).await {
                Ok(()) => ActionOutcome::Done,
                Err(e) => {
                    tracing::warn!(%room_id, "the room's default profile was not changed: {e}");
                    ActionOutcome::Failed
                }
            };
            AppEvent::Settings(SettingsEvent::RoomDefaultWritten { request, outcome })
        });
    }

    fn fetch_avatars(&mut self, book: &ProfileBook) {
        let Some(port) = self.port.clone() else {
            return;
        };
        let wanted: Vec<String> = book
            .profiles
            .iter()
            .filter_map(|profile| match &profile.avatar {
                ProfileAvatar::Image(AvatarImage::Mxc(mxc)) => Some(mxc.clone()),
                ProfileAvatar::Image(AvatarImage::Encrypted(_))
                | ProfileAvatar::Member
                | ProfileAvatar::Cleared => None,
            })
            .filter(|mxc| self.asked_avatars.insert(mxc.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        self.avatars.spawn_reporting(&self.events, async move {
            let ready = port.fetch_avatars(&wanted).await;
            (ready > 0).then_some(AppEvent::Settings(SettingsEvent::RoomProfileAvatarsLanded))
        });
    }

    fn publish(&self) {
        let view = SendingProfilesView {
            room_id: self.room_id.clone(),
            shelf: self.shelf(),
            avatars_landed: self.avatars_landed,
        };
        self.output
            .publish(Box::new(move |state| state.sending_profiles = view));
    }
}

async fn follow_room(port: &dyn ProfilePort, room_id: &RoomId, book_tx: mpsc::Sender<ProfileBook>) {
    if let Err(e) = port.follow_room_profiles(room_id, book_tx).await {
        tracing::warn!(%room_id, "failed to follow the room's saved profiles: {e}");
    }
}
