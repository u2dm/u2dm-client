mod banner;
mod direct_chat;
mod moderation;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use self::banner::{BannerFile, OwnBanner};
use self::direct_chat::{DmStart, direct_with};
use self::moderation::{pending_moderation, settle_accepted_ignore, settle_accepted_membership};
use super::event::{AppEvent, UserInfoEvent};
use super::input::EventSender;
use super::report_in;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{
    CardStatus, DirectChat, PendingModeration, PictureRole, ShownRoles, UserCard, UserInfoView,
    VerifyOffer, ViewedPicture,
};
use crate::domain::outsiders::{Outsider, OutsiderKind};
use crate::domain::room::{Room, RoomId};
use crate::domain::room_creation::RoomKind;
use crate::domain::user_info::{
    GlobalProfile, IdentityTrust, IgnoreChange, Moderation, ProfileBanner, RoomMembership, UserId,
    UserProfile, UserTrust,
};
use crate::ports::matrix::UserInfoPort;
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;

const TRUST_CHANNEL_CAP: usize = 8;

pub(super) enum ReadOutcome {
    Loaded(Box<UserProfile>),
    Failed,
}

pub(super) enum DmOutcome {
    Started(RoomId),
    Failed,
}

#[derive(Clone, Copy)]
pub(super) enum VerifyOutcome {
    Sent,
    PartnerLeft,
    Failed,
}

pub(super) enum ChatReady {
    Open(RoomId),
    Verify(UserId),
}

enum Card {
    Reading,
    Loaded(UserProfile),
    Failed,
    Retrying,
}

type Seat = (RoomId, UserId);

pub(super) struct SheetRoom {
    pub(super) id: RoomId,
    pub(super) kind: RoomKind,
    pub(super) roles: Option<ShownRoles>,
    pub(super) outsider: Option<(OutsiderKind, Arc<Outsider>)>,
}

#[derive(Clone, Copy)]
struct SheetActions {
    direct: DirectChat,
    verify: VerifyOffer,
    ignore_busy: bool,
    moderating: PendingModeration,
    may_change_banner: bool,
    banner_busy: bool,
}

struct OpenSheet {
    room: Option<SheetRoom>,
    user_id: UserId,
    generation: u64,
    card: Card,
    direct_listed: bool,
    trust: Option<UserTrust>,
    following_trust: bool,
    avatars_ready: usize,
    banner_file: BannerFile,
    error: UserMessage,
}

impl OpenSheet {
    fn room_id(&self) -> Option<&RoomId> {
        self.room.as_ref().map(|room| &room.id)
    }

    fn shows(&self, room_id: Option<&RoomId>, user_id: &UserId) -> bool {
        self.room_id() == room_id && self.user_id == *user_id
    }

    fn seat(&self) -> Option<Seat> {
        let room_id = self.room_id()?.clone();
        Some((room_id, self.user_id.clone()))
    }

    fn profile(&self) -> Option<&UserProfile> {
        match &self.card {
            Card::Loaded(profile) => Some(profile),
            Card::Reading | Card::Failed | Card::Retrying => None,
        }
    }

    fn loaded_mut(&mut self) -> Option<&mut UserProfile> {
        match &mut self.card {
            Card::Loaded(profile) => Some(profile),
            Card::Reading | Card::Failed | Card::Retrying => None,
        }
    }

    fn direct_room(&self) -> Option<&RoomId> {
        self.profile()?.direct_room.as_ref()
    }

    fn card(&self) -> Option<UserCard> {
        let (profile, status) = match &self.card {
            Card::Reading => return None,
            Card::Loaded(profile) => (profile.clone(), CardStatus::Loaded),
            Card::Failed => (self.placeholder(), CardStatus::ReadFailed),
            Card::Retrying => (self.placeholder(), CardStatus::Retrying),
        };
        let room = self.room.as_ref();
        Some(UserCard {
            room_id: room.map(|room| room.id.clone()),
            kind: room.map(|room| room.kind).unwrap_or_default(),
            roles: room.and_then(|room| room.roles.clone()),
            profile,
            status,
        })
    }

    fn view(&self, actions: SheetActions) -> UserInfoView {
        let Some(card) = self.card() else {
            return UserInfoView::default();
        };
        let banner = banner::shown(&card.profile.banner, self.banner_file);
        UserInfoView {
            card: Some(card),
            direct: actions.direct,
            verify: actions.verify,
            sessions: self
                .trust
                .as_ref()
                .map(|trust| Arc::from(trust.devices.as_slice())),
            ignore_busy: actions.ignore_busy,
            moderating: actions.moderating,
            avatars_ready: self.avatars_ready,
            banner,
            banner_busy: actions.banner_busy,
            may_change_banner: actions.may_change_banner,
            error: self.error.clone(),
        }
    }

    fn placeholder(&self) -> UserProfile {
        UserProfile::placeholder(self.user_id.clone())
    }

    fn identity(&self) -> Option<IdentityTrust> {
        self.trust.as_ref().map(|trust| trust.identity)
    }

    fn chat_holds_requests(&self, rooms: &[Arc<Room>]) -> bool {
        self.direct_room().is_some() || direct_with(rooms, &self.user_id).is_some()
    }
}

pub(super) struct UserInfo {
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    files: Arc<dyn MediaFilePort>,
    tasks: TaskGroup,
    actions: TaskGroup,
    generation: u64,
    open: Option<OpenSheet>,
    starting: HashMap<UserId, DmStart>,
    verifying: HashSet<UserId>,
    session_verified: bool,
    ignoring: HashMap<UserId, IgnoreChange>,
    accepted_ignores: HashMap<UserId, bool>,
    moderating: HashMap<Seat, Moderation>,
    accepted_moderation: HashMap<Seat, RoomMembership>,
    own_banner: OwnBanner,
}

impl UserInfo {
    pub(super) fn new(
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
        files: Arc<dyn MediaFilePort>,
    ) -> Self {
        Self {
            output,
            events,
            files,
            tasks: TaskGroup::new("user-info"),
            actions: TaskGroup::new("user-actions"),
            generation: 0,
            open: None,
            starting: HashMap::new(),
            verifying: HashSet::new(),
            session_verified: false,
            ignoring: HashMap::new(),
            accepted_ignores: HashMap::new(),
            moderating: HashMap::new(),
            accepted_moderation: HashMap::new(),
            own_banner: OwnBanner::default(),
        }
    }

    pub(super) fn open(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        room: Option<SheetRoom>,
        user_id: UserId,
        own: &UserId,
    ) {
        let room_id = room.as_ref().map(|room| room.id.clone());
        if room_id.is_none() && user_id != *own {
            tracing::debug!(%user_id, "no room is selected, not opening the user info");
            return;
        }
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.shows(room_id.as_ref(), &user_id))
        {
            return;
        }
        self.tasks.cancel_and_detach();
        self.forget_awaited_chats();
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        tracing::debug!(%user_id, room = room_id.as_deref(), "opening the user info");
        self.open = Some(OpenSheet {
            room,
            user_id: user_id.clone(),
            generation,
            card: Card::Reading,
            direct_listed: false,
            trust: None,
            following_trust: false,
            avatars_ready: 0,
            banner_file: BannerFile::Fetching,
            error: UserMessage::default(),
        });
        self.settle_banner_write();
        self.publish();
        self.spawn_read(port, room_id, user_id, generation);
    }

    pub(super) fn person(&self) -> Option<&UserId> {
        self.open.as_ref().map(|open| &open.user_id)
    }

    pub(super) fn shown_room(&self) -> Option<&RoomId> {
        self.open.as_ref()?.room_id()
    }

    pub(super) fn follow_roles(&mut self, roles: Option<ShownRoles>) {
        let Some(room) = self.open.as_mut().and_then(|open| open.room.as_mut()) else {
            return;
        };
        if room.roles == roles {
            return;
        }
        if roles.is_none() {
            tracing::debug!(room = %room.id, "the room of the user info is no longer listed");
            self.close();
            return;
        }
        room.roles = roles;
        self.publish();
    }

    pub(super) fn member_name(&self, room_id: &RoomId, user_id: &UserId) -> Option<String> {
        self.open
            .as_ref()
            .filter(|open| open.shows(Some(room_id), user_id))
            .and_then(OpenSheet::profile)
            .map(UserProfile::shown)
    }

    pub(super) fn shows_member(&self, room_id: &RoomId, user_id: &UserId) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.shows(Some(room_id), user_id))
    }

    pub(super) fn tell(&mut self, message: UserMessage) {
        let Some(open) = self.open.as_mut().filter(|open| open.error != message) else {
            return;
        };
        open.error = message;
        self.publish();
    }

    pub(super) fn viewed_avatar(&self) -> Option<ViewedPicture> {
        let profile = self.open.as_ref()?.profile()?;
        Some(ViewedPicture {
            role: PictureRole::Avatar,
            name: profile.shown(),
            mxc: profile.avatar_mxc.clone()?,
        })
    }

    pub(super) fn viewed_banner(&self) -> Option<ViewedPicture> {
        let profile = self.open.as_ref()?.profile()?;
        Some(ViewedPicture {
            role: PictureRole::Banner,
            name: profile.shown(),
            mxc: profile.banner()?.mxc.clone(),
        })
    }

    pub(super) fn close(&mut self) {
        if self.open.take().is_none() {
            return;
        }
        self.tasks.cancel_and_detach();
        self.forget_awaited_chats();
        self.settle_banner_write();
        self.publish();
    }

    pub(super) fn retry(&mut self, port: Arc<dyn UserInfoPort>) {
        let Some(open) = self
            .open
            .as_mut()
            .filter(|open| matches!(open.card, Card::Failed))
        else {
            return;
        };
        open.card = Card::Retrying;
        let (room_id, user_id, generation) = (
            open.room_id().cloned(),
            open.user_id.clone(),
            open.generation,
        );
        self.publish();
        self.spawn_read(port, room_id, user_id, generation);
    }

    pub(super) fn read_landed(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        generation: u64,
        outcome: ReadOutcome,
        rooms: &[Arc<Room>],
    ) {
        let Some(open) = self
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
        else {
            tracing::debug!(generation, "dropping a superseded profile read");
            return;
        };
        let ReadOutcome::Loaded(profile) = outcome else {
            open.card = Card::Failed;
            open.error = UserMessage::about(UserMessageKind::UserInfoFailed, &open.user_id);
            self.publish();
            return;
        };
        let mut profile = *profile;
        settle_accepted_ignore(&mut self.accepted_ignores, &mut profile);
        if let Some(room) = &open.room {
            if let Some((kind, outsider)) = &room.outsider {
                outsider.complete(*kind, &mut profile);
            }
            settle_accepted_membership(&mut self.accepted_moderation, &room.id, &mut profile);
        }
        let avatar = profile.avatar_mxc.clone();
        let banner = profile.banner().cloned();
        let user_id = open.user_id.clone();
        open.direct_listed = profile
            .direct_room
            .as_ref()
            .is_some_and(|room_id| listed(rooms, room_id));
        if let Some(identity) = open.identity() {
            profile.trust = identity;
        }
        let is_self = profile.is_self;
        let follows_trust = !is_self && !open.following_trust;
        open.following_trust |= follows_trust;
        open.card = Card::Loaded(profile);
        open.error = UserMessage::default();
        self.settle_banner_write();
        self.publish();
        if is_self {
            self.ask_banner_permission(Arc::clone(&port));
        }
        if follows_trust {
            self.spawn_trust_follow(Arc::clone(&port), user_id.clone(), generation);
        }
        self.spawn_global_profile(Arc::clone(&port), user_id, generation);
        if let Some(banner) = banner {
            self.spawn_banner_fetch(Arc::clone(&port), banner, generation);
        }
        if let Some(mxc) = avatar {
            self.spawn_avatar(port, mxc, generation);
        }
    }

    pub(super) fn profile_landed(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        generation: u64,
        banner_writes: u64,
        global: Option<GlobalProfile>,
    ) {
        let writes = self.own_banner.writes();
        let Some(open) = self.current(generation) else {
            return;
        };
        let user_id = open.user_id.clone();
        let Some(profile) = open.loaded_mut() else {
            return;
        };
        let Some(mut global) = global else {
            if profile.banner == ProfileBanner::Unknown {
                profile.banner = ProfileBanner::Known(None);
                self.settle_banner_write();
                self.publish();
            }
            return;
        };
        if profile.is_self && banner_writes != writes {
            global.banner = profile.banner().cloned();
        }
        let had_avatar = profile.avatar_mxc.is_some();
        let had_banner = profile.banner.clone();
        profile.adopt_global(global);
        let fresh_avatar = profile.avatar_mxc.clone().filter(|_| !had_avatar);
        let fresh_banner = profile
            .banner()
            .filter(|_| profile.banner != had_banner)
            .cloned();
        if let Some(banner) = &fresh_banner {
            tracing::debug!(user = %user_id, mxc = banner.mxc, "showing the person's banner");
            open.banner_file = BannerFile::Fetching;
        }
        self.settle_banner_write();
        self.publish();
        if let Some(mxc) = fresh_avatar {
            self.spawn_avatar(Arc::clone(&port), mxc, generation);
        }
        if let Some(banner) = fresh_banner {
            self.spawn_banner_fetch(port, banner, generation);
        }
    }

    pub(super) fn trust_changed(&mut self, generation: u64, trust: UserTrust) {
        let Some(open) = self.current(generation) else {
            tracing::debug!(generation, "dropping a superseded identity read");
            return;
        };
        if let Some(profile) = open.loaded_mut() {
            profile.trust = trust.identity;
        }
        open.trust = Some(trust);
        self.publish();
    }

    pub(super) fn session_trust_changed(&mut self, verified: bool) {
        if self.session_verified == verified {
            return;
        }
        self.session_verified = verified;
        self.publish();
    }

    pub(super) fn avatar_ready(&mut self, generation: u64) {
        let Some(open) = self.current(generation) else {
            return;
        };
        open.avatars_ready = open.avatars_ready.saturating_add(1);
        self.publish();
    }

    pub(super) async fn restart(&mut self) {
        tokio::join!(self.tasks.restart(), self.actions.restart());
        self.open = None;
        self.starting.clear();
        self.verifying.clear();
        self.session_verified = false;
        self.ignoring.clear();
        self.accepted_ignores.clear();
        self.moderating.clear();
        self.accepted_moderation.clear();
        self.own_banner = OwnBanner::default();
    }

    pub(super) async fn shutdown(&mut self) {
        tokio::join!(self.tasks.shutdown(), self.actions.shutdown());
    }

    fn shown_name(&self, user_id: &UserId) -> String {
        self.open
            .as_ref()
            .filter(|open| open.user_id == *user_id)
            .and_then(OpenSheet::profile)
            .map_or_else(|| user_id.to_string(), UserProfile::shown)
    }

    fn clear_error(&mut self, user_id: &UserId) {
        if let Some(open) = self.open.as_mut().filter(|open| open.user_id == *user_id) {
            open.error = UserMessage::default();
        }
    }

    fn report(&mut self, user_id: &UserId, message: UserMessage) {
        let shown = self.open.as_mut().filter(|open| open.user_id == *user_id);
        report_in(
            self.output.as_ref(),
            shown.map(|open| &mut open.error),
            message,
        );
    }

    fn spawn_read(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        room_id: Option<RoomId>,
        user_id: UserId,
        generation: u64,
    ) {
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = match port.profile(room_id.as_ref(), &user_id).await {
                    Ok(profile) => ReadOutcome::Loaded(Box::new(profile)),
                    Err(e) => {
                        tracing::warn!(%user_id, room = room_id.as_deref(), "failed to read the user's profile: {e}");
                        ReadOutcome::Failed
                    }
                };
            AppEvent::UserInfo(UserInfoEvent::Read {
                generation,
                outcome,
            })
        });
    }

    fn spawn_global_profile(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        user_id: UserId,
        generation: u64,
    ) {
        let banner_writes = self.own_banner.writes();
        self.tasks.spawn_reporting(&self.events, async move {
            let profile = port
                .global_profile(&user_id)
                .await
                .inspect_err(
                    |e| tracing::debug!(%user_id, "could not fetch the global profile: {e}"),
                )
                .ok();
            AppEvent::UserInfo(UserInfoEvent::ProfileFetched {
                generation,
                banner_writes,
                profile,
            })
        });
    }

    fn spawn_trust_follow(
        &mut self,
        port: Arc<dyn UserInfoPort>,
        user_id: UserId,
        generation: u64,
    ) {
        self.tasks.spawn_follow(
            &self.events,
            TRUST_CHANNEL_CAP,
            move |trust_tx| async move {
                if let Err(e) = port.follow_trust(&user_id, trust_tx).await {
                    tracing::debug!(%user_id, "stopped following the user's sessions: {e}");
                }
            },
            move |trust| AppEvent::UserInfo(UserInfoEvent::TrustChanged { generation, trust }),
        );
    }

    fn spawn_avatar(&mut self, port: Arc<dyn UserInfoPort>, mxc: String, generation: u64) {
        self.tasks.spawn_reporting(&self.events, async move {
            let ready = port.fetch_avatars(&[mxc]).await;
            (ready > 0).then_some(AppEvent::UserInfo(UserInfoEvent::AvatarReady {
                generation,
            }))
        });
    }

    fn current(&mut self, generation: u64) -> Option<&mut OpenSheet> {
        self.open
            .as_mut()
            .filter(|open| open.generation == generation)
    }

    fn publish(&self) {
        let view = self
            .open
            .as_ref()
            .map_or_else(UserInfoView::default, |open| {
                let own = open.profile().is_some_and(|profile| profile.is_self);
                open.view(SheetActions {
                    direct: self.direct_chat(open),
                    verify: self.verify_offer(open),
                    ignore_busy: self.ignoring.contains_key(&open.user_id),
                    moderating: pending_moderation(
                        open.seat().and_then(|seat| self.moderating.get(&seat)),
                    ),
                    may_change_banner: own && self.own_banner.may_change(),
                    banner_busy: own && self.own_banner.busy(),
                })
            });
        self.output
            .publish(Box::new(move |state| state.user_info = view));
    }
}

fn listed(rooms: &[Arc<Room>], room_id: &RoomId) -> bool {
    rooms.iter().any(|room| room.id == *room_id)
}
