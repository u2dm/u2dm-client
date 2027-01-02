use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::people::{person_name, room_members};
use super::replacements::Replacement;
use super::roles::{roles_at_first, roles_in};
use super::sent::minutes_before;
use super::spaces::{DEMO_VIA, room_link, was_joined};
use super::{data, own_user};
use crate::adapters::demo::dto::{InviteDto, UnjoinedDto, quiet_room};
use crate::adapters::demo::{calls, invite_people, room_edit};
use crate::domain::departure::{Removal, RemovalKind};
use crate::domain::invite::Invite;
use crate::domain::member_name::{MemberName, NamedUser};
use crate::domain::message::{MessagePreviewKind, RichText, ServiceEvent};
use crate::domain::room::{NotifyMode, Room, RoomId, Space, SpacePowers, UnreadMentions};
use crate::domain::room_access::{HistoryReaders, JoinRule};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::RoomSettings;
use crate::domain::room_info::{MemberRole, RoomAbout};
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::domain::room_state::HistoryVisibility;
use crate::domain::user_info::{UserId, localpart};
use crate::util::unix_now_ms;

#[derive(Default, Clone)]
pub struct RoomOverrides {
    pub left: HashSet<String>,
    pub notify: HashMap<String, NotifyMode>,
    pub read: HashSet<String>,
    pub started_chats: HashMap<String, String>,
    pub declined: HashSet<String>,
    pub withdrawn: HashSet<String>,
    pub held_back: HashSet<String>,
    pub arrivals: HashMap<String, Arrived>,
    pub created: Vec<Created>,
    pub created_children: HashMap<String, Vec<String>>,
    pub replacements: Vec<Replacement>,
    pub replaced_children: HashMap<String, HashMap<String, String>>,
    pub removed: HashMap<String, Removed>,
    pub forgotten: HashSet<String>,
    pub edited: HashMap<String, RoomSettings>,
    pub roles: HashMap<String, HashMap<String, GivenRole>>,
    pub required_roles: HashMap<String, HashMap<Permission, MemberRole>>,
}

#[derive(Clone)]
pub struct Removed {
    pub kind: RemovalKind,
    pub by: String,
    pub reason: Option<String>,
    pub at_ms: u64,
}

impl Removed {
    pub fn now(kind: RemovalKind, by: &str, reason: Option<&str>) -> Self {
        Self::ago(kind, by, reason, 0)
    }

    pub fn ago(kind: RemovalKind, by: &str, reason: Option<&str>, minutes: u64) -> Self {
        Self {
            kind,
            by: by.to_owned(),
            reason: reason.map(ToOwned::to_owned),
            at_ms: minutes_before(unix_now_ms(), minutes),
        }
    }
}

#[derive(Clone)]
pub struct Created {
    pub id: String,
    pub space: bool,
    pub name: String,
    pub topic: Option<String>,
    pub alias: Option<String>,
    pub join_rule: JoinRule,
    pub encrypted: bool,
    pub at_ms: u64,
}

#[derive(Clone, Copy)]
pub enum ArrivedFrom {
    Member { highlight: bool },
    You,
}

#[derive(Clone)]
pub struct Arrived {
    pub sender: Option<NamedUser>,
    pub profile: Option<String>,
    pub kind: MessagePreviewKind,
    pub body: RichText,
    pub service: Option<ServiceEvent>,
    pub from: ArrivedFrom,
    pub at_ms: u64,
}

impl Arrived {
    pub fn now(
        sender: Option<NamedUser>,
        kind: MessagePreviewKind,
        body: RichText,
        highlight: bool,
    ) -> Self {
        Self {
            sender,
            profile: None,
            kind,
            body,
            service: None,
            from: ArrivedFrom::Member { highlight },
            at_ms: unix_now_ms(),
        }
    }

    pub fn yours_now(kind: MessagePreviewKind, body: RichText) -> Self {
        Self {
            sender: None,
            profile: None,
            kind,
            body,
            service: None,
            from: ArrivedFrom::You,
            at_ms: unix_now_ms(),
        }
    }
}

pub fn rooms_with(joined: &[RoomId], overrides: &RoomOverrides) -> Vec<Arc<Room>> {
    let now = unix_now_ms();
    let data = data();
    data.rooms
        .iter()
        .map(|room| room.to_room(now, overrides.notify.get(&room.id).copied()))
        .chain(
            data.unjoined
                .iter()
                .filter(|entry| !entry.space && was_joined(joined, &entry.id))
                .map(|entry| {
                    let mut room = entry.to_room(now);
                    if let Some(notify) = overrides.notify.get(&entry.id) {
                        room.notify = *notify;
                    }
                    room
                }),
        )
        .chain(
            overrides
                .started_chats
                .iter()
                .map(|(room_id, user_id)| started_chat(room_id, user_id, now)),
        )
        .chain(
            data.invites
                .iter()
                .filter(|entry| !entry.space && was_joined(joined, &entry.id))
                .map(|entry| entry.to_room(now)),
        )
        .chain(
            overrides
                .created
                .iter()
                .filter(|created| !created.space)
                .map(created_room),
        )
        .map(|room| replaced_when_upgraded(room, &overrides.replacements))
        .chain(overrides.replacements.iter().map(|new| new.room.clone()))
        .filter(|room| !overrides.left.contains(room.id.as_ref()))
        .map(|room| edited_when_saved(room, &overrides.edited))
        .map(|mut room| {
            room.roles = Arc::new(roles_in(&room.id, overrides));
            room
        })
        .map(|room| arrived_when_marked(room, &overrides.arrivals))
        .map(|room| read_when_marked(room, &overrides.read))
        .map(calls::shaped)
        .map(Arc::new)
        .collect()
}

fn started_chat(room_id: &str, user_id: &str, now: u64) -> Room {
    let name = person_name(user_id).unwrap_or_else(|| localpart(user_id).to_owned());
    Room {
        avatar_mxc: Some(user_id.to_owned()),
        is_direct: true,
        direct_partner: Some(UserId::new(user_id)),
        is_encrypted: true,
        member_count: 2,
        ..quiet_room(RoomId::new(room_id), name, now)
    }
}

fn created_room(created: &Created) -> Room {
    Room {
        topic: created.topic.clone(),
        canonical_alias: created.alias.clone(),
        is_encrypted: created.encrypted,
        ..quiet_room(
            RoomId::new(&created.id),
            created.name.clone(),
            created.at_ms,
        )
    }
}

pub(super) fn created_space(created: &Created) -> Space {
    Space {
        id: created.id.clone(),
        name: created.name.clone(),
        avatar_mxc: None,
        member_count: 1,
        child_room_ids: Vec::new(),
        child_space_ids: Vec::new(),
        order: None,
        powers: SpacePowers {
            invite: invite_people::may_invite(),
            add_children: true,
            edit: room_edit::may_edit(RoomKind::Space),
        },
        roles: Arc::new(roles_at_first(&created.id)),
        alert: false,
        mention: false,
        hint: false,
    }
}

pub fn created_room_id(serial: u64) -> String {
    format!("!created-{serial}:{DEMO_VIA}")
}

pub fn created_about(created: &Created) -> RoomAbout {
    RoomAbout {
        joined_at: Some(created.at_ms),
        link: room_link(&RoomId::new(&created.id), created.alias.as_deref()),
        topic: created.topic.clone().map(RichText::plain),
    }
}

pub fn alias_localparts() -> impl Iterator<Item = &'static str> {
    let data = data();
    data.rooms
        .iter()
        .filter_map(|room| room.alias.as_deref())
        .chain(data.unjoined.iter().filter_map(UnjoinedDto::alias))
        .filter_map(|alias| {
            let local = alias.strip_prefix('#')?;
            Some(local.split_once(':').map_or(local, |(local, _)| local))
        })
}

pub fn removals_with(overrides: &RoomOverrides) -> Vec<Arc<Removal>> {
    let data = data();
    let mut removals: Vec<Arc<Removal>> = overrides
        .removed
        .iter()
        .filter(|(room_id, _)| !overrides.forgotten.contains(*room_id))
        .filter_map(|(room_id, removed)| {
            let room = data.rooms.iter().find(|room| room.id == *room_id)?;
            let shown = room.to_room(unix_now_ms(), None);
            Some(Arc::new(Removal {
                id: shown.id,
                name: shown.display_name,
                avatar_mxc: shown.avatar_mxc,
                kind: removed.kind,
                is_space: false,
                is_direct: shown.is_direct,
                by: NamedUser::new(
                    removed.by.as_str(),
                    MemberName::new(person_name(&removed.by).as_deref(), false),
                ),
                reason: removed.reason.clone(),
                removed_ts: removed.at_ms,
            }))
        })
        .collect();
    removals.sort_by(|a, b| {
        b.removed_ts
            .cmp(&a.removed_ts)
            .then_with(|| a.id.as_ref().cmp(b.id.as_ref()))
    });
    removals
}

pub fn invites_with(joined: &[RoomId], overrides: &RoomOverrides) -> Vec<Arc<Invite>> {
    let now = unix_now_ms();
    data()
        .invites
        .iter()
        .filter(|entry| !was_joined(joined, &entry.id))
        .filter(|entry| {
            [
                &overrides.declined,
                &overrides.withdrawn,
                &overrides.held_back,
            ]
            .iter()
            .all(|set| !set.contains(&entry.id))
        })
        .map(|entry| Arc::new(entry.to_invite(now, inviter_of(entry))))
        .collect()
}

fn inviter_of(entry: &InviteDto) -> Option<NamedUser> {
    let user_id = entry.inviter.as_deref()?;
    let name = MemberName::new(person_name(user_id).as_deref(), false);
    Some(NamedUser::new(user_id, name))
}

pub fn started_chat_id(user_id: &str) -> String {
    format!("!chat-{}:{DEMO_VIA}", localpart(user_id))
}

pub(super) fn space_edited_when_saved(
    mut space: Space,
    edited: &HashMap<String, RoomSettings>,
) -> Space {
    if let Some(settings) = edited.get(&space.id) {
        space.name.clone_from(&settings.name);
        space.avatar_mxc.clone_from(&settings.avatar_mxc);
    }
    space
}

const HEROES: usize = 5;

fn edited_when_saved(mut room: Room, edited: &HashMap<String, RoomSettings>) -> Room {
    let Some(settings) = edited.get(room.id.as_ref()) else {
        return room;
    };
    if !settings.name.is_empty() {
        room.display_name.clone_from(&settings.name);
    } else if !room.is_direct {
        room.display_name = name_without_one(&room);
    }
    room.topic = Some(settings.topic.clone()).filter(|topic| !topic.is_empty());
    if settings.avatar_mxc.is_some() || !room.is_direct {
        room.avatar_mxc.clone_from(&settings.avatar_mxc);
    }
    room.canonical_alias = settings.addresses.main().map(str::to_owned);
    room.history_visibility = visible_to(settings.history);
    room.is_encrypted = settings.encrypted;
    room
}

fn replaced_when_upgraded(mut room: Room, replacements: &[Replacement]) -> Room {
    let successor = replacements.iter().find(|new| new.replaces(&room.id));
    if let Some(successor) = successor {
        room.successor = Some(successor.room.id.clone());
        room.canonical_alias = None;
    }
    room
}

fn visible_to(readers: HistoryReaders) -> HistoryVisibility {
    match readers {
        HistoryReaders::Anyone => HistoryVisibility::WorldReadable,
        HistoryReaders::Members => HistoryVisibility::Shared,
        HistoryReaders::SinceInvited => HistoryVisibility::Invited,
        HistoryReaders::SinceJoined => HistoryVisibility::Joined,
    }
}

fn name_without_one(room: &Room) -> String {
    if let Some(alias) = room.canonical_alias.as_deref() {
        return alias
            .trim_start_matches('#')
            .split_once(':')
            .map_or(alias, |(localpart, _)| localpart)
            .to_owned();
    }
    let others: Vec<String> = room_members(&room.id)
        .into_iter()
        .map(|(user_id, _)| user_id)
        .filter(|user_id| user_id != own_user())
        .collect();
    let mut heroes: Vec<String> = others
        .iter()
        .take(HEROES)
        .map(|user_id| person_name(user_id).unwrap_or_else(|| localpart(user_id).to_owned()))
        .collect();
    heroes.sort_unstable();
    let named = heroes.join(", ");
    match others.len().saturating_sub(HEROES) {
        0 => named,
        more => format!("{named}, and {more} others"),
    }
}

fn arrived_when_marked(mut room: Room, arrivals: &HashMap<String, Arrived>) -> Room {
    let Some(arrived) = arrivals.get(room.id.as_ref()) else {
        return room;
    };
    if let ArrivedFrom::Member { highlight } = arrived.from {
        room.has_activity = true;
        room.notifies_besides_mentions |= room.notify == NotifyMode::AllMessages && !highlight;
        room.mentions.counted += u64::from(highlight);
    }
    room.last_message_sender.clone_from(&arrived.sender);
    room.last_message_profile.clone_from(&arrived.profile);
    room.last_message_kind = arrived.kind;
    room.last_message_body = arrived.body.clone();
    room.last_message_service.clone_from(&arrived.service);
    room.last_message_is_own = matches!(arrived.from, ArrivedFrom::You);
    room.last_message_edited = false;
    room.last_activity_ts = arrived.at_ms;
    room
}

fn read_when_marked(mut room: Room, read: &HashSet<String>) -> Room {
    if read.contains(room.id.as_ref()) {
        room.notifies_besides_mentions = false;
        room.mentions = UnreadMentions::default();
        room.has_activity = false;
    }
    room
}
