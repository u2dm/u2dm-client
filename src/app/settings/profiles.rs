use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc;

use crate::app::event::{ActionOutcome, AppEvent, SettingsEvent};
use crate::app::input::EventSender;
use crate::app::task_group::TaskGroup;
use crate::commands::messages::UserMessageKind;
use crate::commands::view::{SavedProfileRow, SavedProfilesView};
use crate::domain::media::{AttachmentPick, AvatarImage, PickedAttachment};
use crate::domain::message_profile::ProfileAvatar;
use crate::domain::profile_book::{
    AvatarChoice, AvatarWrite, ProfileBook, ProfileEdit, ProfileWrite, new_profile_id,
};
use crate::ports::matrix::ProfilePort;
use crate::ports::media::MediaFilePort;

const BOOK_CHANNEL_CAP: usize = 4;

enum Write {
    Save {
        profile: ProfileWrite,
        picked: Option<Box<PickedAttachment>>,
    },
    Remove(String),
}

impl Write {
    fn id(&self) -> &str {
        match self {
            Self::Save { profile, .. } => &profile.id,
            Self::Remove(id) => id,
        }
    }

    fn shows_in(&self, book: &ProfileBook) -> bool {
        match self {
            Self::Save { profile, .. } => profile.shows_in(book),
            Self::Remove(id) => book.profile(id).is_none(),
        }
    }

    const fn failure(&self) -> UserMessageKind {
        match self {
            Self::Save { .. } => UserMessageKind::ProfileNotSaved,
            Self::Remove(_) => UserMessageKind::ProfileNotRemoved,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Queued,
    Sending,
    AwaitingEcho,
}

struct Pending {
    request: u64,
    write: Write,
    stage: Stage,
}

pub(super) struct SavedProfiles {
    events: EventSender,
    files: Arc<dyn MediaFilePort>,
    follow: TaskGroup,
    writes: TaskGroup,
    avatars: TaskGroup,
    picks: TaskGroup,
    port: Option<Arc<dyn ProfilePort>>,
    book: Option<ProfileBook>,
    pending: VecDeque<Pending>,
    failed: UserMessageKind,
    picked: Option<Box<PickedAttachment>>,
    picking: bool,
    asked_avatars: HashSet<String>,
    avatars_landed: u64,
    generation: u64,
    requests: u64,
}

impl SavedProfiles {
    pub(super) fn new(events: EventSender, files: Arc<dyn MediaFilePort>) -> Self {
        Self {
            events,
            files,
            follow: TaskGroup::new("saved-profiles-follow"),
            writes: TaskGroup::new("saved-profiles-writes"),
            avatars: TaskGroup::new("saved-profiles-avatars"),
            picks: TaskGroup::new("saved-profiles-picks"),
            port: None,
            book: None,
            pending: VecDeque::new(),
            failed: UserMessageKind::None,
            picked: None,
            picking: false,
            asked_avatars: HashSet::new(),
            avatars_landed: 0,
            generation: 0,
            requests: 0,
        }
    }

    pub(super) fn begin(&mut self, port: Arc<dyn ProfilePort>) {
        self.forget_session();
        let follower = Arc::clone(&port);
        let generation = self.generation;
        self.follow.spawn_follow(
            &self.events,
            BOOK_CHANNEL_CAP,
            move |book_tx| async move { follow_book(follower.as_ref(), book_tx).await },
            move |book| {
                AppEvent::Settings(SettingsEvent::ProfilesFollowed {
                    generation,
                    book: Box::new(book),
                })
            },
        );
        self.port = Some(port);
    }

    pub(super) fn forget_session(&mut self) {
        self.follow.cancel_and_detach();
        self.writes.cancel_and_detach();
        self.avatars.cancel_and_detach();
        self.picks.cancel_and_detach();
        self.generation = self.generation.wrapping_add(1);
        self.port = None;
        self.book = None;
        self.pending.clear();
        self.failed = UserMessageKind::None;
        self.picked = None;
        self.picking = false;
        self.asked_avatars.clear();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(
            self.follow.shutdown(),
            self.writes.shutdown(),
            self.avatars.shutdown(),
            self.picks.shutdown()
        );
    }

    pub(super) fn followed(&mut self, generation: u64, book: ProfileBook) {
        if generation != self.generation {
            return;
        }
        tracing::debug!(profiles = book.profiles.len(), "the saved profiles changed");
        self.pending.retain(|pending| {
            pending.stage != Stage::AwaitingEcho || !pending.write.shows_in(&book)
        });
        self.fetch_avatars(&book);
        self.book = Some(book);
    }

    pub(super) fn book(&self) -> Option<&ProfileBook> {
        self.book.as_ref()
    }

    pub(super) fn save(&mut self, edit: ProfileEdit) {
        if let Some(refusal) = edit.refusal() {
            tracing::debug!(?refusal, "not saving a profile the router should have refused");
            return;
        }
        let picked = match edit.avatar {
            AvatarChoice::Picked => self.picked.take(),
            AvatarChoice::Keep | AvatarChoice::Remove => None,
        };
        let avatar = match edit.avatar {
            AvatarChoice::Remove => AvatarWrite::Remove,
            AvatarChoice::Keep | AvatarChoice::Picked => AvatarWrite::Keep,
        };
        let profile = ProfileWrite {
            id: edit.id.unwrap_or_else(new_profile_id),
            name: edit.name,
            avatar,
            triggers: edit.triggers,
            by_default: edit.by_default,
        };
        tracing::debug!(id = %profile.id, picked = picked.is_some(), "saving a profile");
        self.queue(Write::Save { profile, picked });
    }

    pub(super) fn remove(&mut self, id: String) {
        if self.book.as_ref().and_then(|book| book.profile(&id)).is_none() {
            tracing::debug!(%id, "not removing a profile the list does not show");
            return;
        }
        tracing::debug!(%id, "removing a profile");
        self.queue(Write::Remove(id));
    }

    pub(super) fn written(
        &mut self,
        generation: u64,
        request: u64,
        outcome: ActionOutcome,
        avatar: Option<String>,
        page_shown: bool,
    ) -> Option<UserMessageKind> {
        if generation != self.generation {
            return None;
        }
        let position = self
            .pending
            .iter()
            .position(|pending| pending.request == request)?;
        let pending = self.pending.get_mut(position)?;
        if let (Write::Save { profile, .. }, Some(mxc)) = (&mut pending.write, avatar) {
            profile.avatar = AvatarWrite::Set(mxc);
        }
        pending.stage = Stage::AwaitingEcho;
        let echoed = self
            .book
            .as_ref()
            .is_some_and(|book| pending.write.shows_in(book));
        let failed = outcome == ActionOutcome::Failed;
        let failure = (failed || echoed)
            .then(|| self.pending.remove(position))
            .flatten()
            .filter(|_| failed)
            .map(|gone| gone.write.failure());
        self.send_next();
        match failure {
            Some(failure) if page_shown => {
                self.failed = failure;
                None
            }
            unshown => unshown,
        }
    }

    pub(super) fn leave_page(&mut self) {
        self.failed = UserMessageKind::None;
        self.picked = None;
    }

    pub(super) fn pick_avatar(&mut self) {
        if self.picking {
            return;
        }
        self.picking = true;
        let files = Arc::clone(&self.files);
        let generation = self.generation;
        self.picks.spawn_reporting(&self.events, async move {
            let picked = match files.pick_attachment(AttachmentPick::Image).await {
                Ok(picked) => picked.filter(PickedAttachment::is_image),
                Err(e) => {
                    tracing::warn!("no image was picked for a profile: {e}");
                    None
                }
            };
            AppEvent::Settings(SettingsEvent::ProfileAvatarPicked {
                generation,
                picked: picked.map(Box::new),
            })
        });
    }

    pub(super) fn avatar_picked(
        &mut self,
        generation: u64,
        picked: Option<Box<PickedAttachment>>,
    ) {
        if generation != self.generation {
            return;
        }
        self.picking = false;
        if picked.is_some() {
            self.picked = picked;
        }
    }

    pub(super) fn drop_picked_avatar(&mut self) {
        self.picked = None;
    }

    pub(super) fn avatars_landed(&mut self, generation: u64) {
        if generation == self.generation {
            self.avatars_landed = self.avatars_landed.wrapping_add(1);
        }
    }

    pub(super) fn view(&self) -> SavedProfilesView {
        let Some(followed) = &self.book else {
            return SavedProfilesView {
                failed: self.failed,
                picked: self.picked_path(),
                picking: self.picking,
                ..SavedProfilesView::default()
            };
        };
        let mut shown = followed.clone();
        for pending in &self.pending {
            if let Write::Save { profile, .. } = &pending.write {
                profile.applied_to(&mut shown);
            }
        }
        SavedProfilesView {
            known: true,
            rows: shown
                .profiles
                .iter()
                .map(|profile| SavedProfileRow {
                    by_default: shown.default.is(&profile.id),
                    busy: self
                        .pending
                        .iter()
                        .any(|pending| pending.write.id() == profile.id),
                    room_only: false,
                    profile: profile.clone(),
                })
                .collect(),
            failed: self.failed,
            picked: self.picked_path(),
            picking: self.picking,
            avatars_landed: self.avatars_landed,
        }
    }

    fn picked_path(&self) -> Option<PathBuf> {
        self.picked.as_ref().map(|picked| picked.path.clone())
    }

    fn queue(&mut self, write: Write) {
        self.failed = UserMessageKind::None;
        self.requests = self.requests.wrapping_add(1);
        self.pending.push_back(Pending {
            request: self.requests,
            write,
            stage: Stage::Queued,
        });
        self.send_next();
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
        let generation = self.generation;
        let work = match &mut next.write {
            Write::Save { profile, picked } => Work::Save(profile.clone(), picked.take()),
            Write::Remove(id) => Work::Remove(id.clone()),
        };
        self.writes.spawn_reporting(&self.events, async move {
            let (outcome, avatar) = work.done_by(port.as_ref()).await;
            AppEvent::Settings(SettingsEvent::ProfileWritten {
                generation,
                request,
                outcome,
                avatar,
            })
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
        let generation = self.generation;
        self.avatars.spawn_reporting(&self.events, async move {
            let ready = port.fetch_avatars(&wanted).await;
            (ready > 0).then_some(AppEvent::Settings(SettingsEvent::ProfileAvatarsLanded {
                generation,
            }))
        });
    }
}

enum Work {
    Save(ProfileWrite, Option<Box<PickedAttachment>>),
    Remove(String),
}

impl Work {
    async fn done_by(self, port: &dyn ProfilePort) -> (ActionOutcome, Option<String>) {
        match self {
            Self::Save(mut profile, picked) => {
                let avatar = match picked {
                    Some(picked) => match port.upload_avatar(&picked).await {
                        Ok(mxc) => Some(mxc),
                        Err(e) => {
                            tracing::warn!("a profile's image could not be uploaded: {e}");
                            return (ActionOutcome::Failed, None);
                        }
                    },
                    None => None,
                };
                if let Some(mxc) = &avatar {
                    profile.avatar = AvatarWrite::Set(mxc.clone());
                }
                let outcome = ActionOutcome::of(port.save_profile(&profile).await, |e| {
                    tracing::warn!(id = %profile.id, "a profile could not be saved: {e}");
                });
                (outcome, avatar)
            }
            Self::Remove(id) => {
                let outcome = ActionOutcome::of(port.remove_profile(&id).await, |e| {
                    tracing::warn!(%id, "a profile could not be removed: {e}");
                });
                (outcome, None)
            }
        }
    }
}

async fn follow_book(port: &dyn ProfilePort, book_tx: mpsc::Sender<ProfileBook>) {
    if let Err(e) = port.follow_profiles(book_tx).await {
        tracing::warn!("failed to follow the saved profiles: {e}");
    }
}
