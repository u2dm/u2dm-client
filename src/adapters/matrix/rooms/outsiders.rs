use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::ruma::api::client::membership::get_member_events::v3::Request as MembersRequest;
use matrix_sdk::ruma::events::room::member::MembershipState;
use matrix_sdk::ruma::room::JoinRule as RoomJoinRule;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{OwnedRoomId, OwnedUserId, UserId as MatrixUserId};
use matrix_sdk::sync::{JoinedRoomUpdate, RoomUpdate, State};
use matrix_sdk::{Room, RoomMemberships};
use serde::Deserialize;
use serde_json::{Map, Value};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc};
use tokio::time::sleep;

use super::invite_people::{invite, invite_failure};
use crate::adapters::matrix::member_name::{member_names, named_member};
use crate::adapters::matrix::permissions::moderation_powers;
use crate::adapters::matrix::session::ClientHandle;
use crate::adapters::matrix::user_info::{parse_user, send_moderation};
use crate::domain::departure::membership_reason;
use crate::domain::invite_people::{InviteFailure, InviteResult};
use crate::domain::member_name::NamedUser;
use crate::domain::outsiders::{Decision, Outsider, OutsiderKind, put_in_order};
use crate::domain::room::RoomId;
use crate::domain::user_info::{Moderation, UserId};
use crate::error::{AppError, Result};
use crate::ports::matrix::OutsiderPort;

const MEMBERS_WAIT: Duration = Duration::from_mins(1);
const MEMBERS_TRIES: usize = 3;
const AFTER_A_FAILURE: Duration = Duration::from_secs(30);
const DECIDED_CAP: usize = 8;
const MEMBER_EVENT: &str = "m.room.member";
const AVATAR_SCHEME: &str = "mxc://";

const fn membership_of(kind: OutsiderKind) -> MembershipState {
    match kind {
        OutsiderKind::Asking => MembershipState::Knock,
        OutsiderKind::Banned => MembershipState::Ban,
    }
}

#[derive(Deserialize)]
struct MemberContent {
    membership: Option<String>,
}

#[derive(Deserialize)]
struct StateTouch {
    #[serde(rename = "type")]
    event_type: String,
    state_key: Option<String>,
    content: MemberContent,
}

#[derive(Default, Deserialize)]
struct Unsigned {
    #[serde(default)]
    prev_content: Map<String, Value>,
}

#[derive(Deserialize)]
struct MemberJson {
    event_id: String,
    sender: OwnedUserId,
    state_key: OwnedUserId,
    origin_server_ts: u64,
    content: Map<String, Value>,
    #[serde(default)]
    unsigned: Unsigned,
}

fn text_in(content: &Map<String, Value>, field: &str) -> Option<String> {
    let text = content.get(field)?.as_str()?;
    (!text.trim().is_empty()).then(|| text.to_owned())
}

impl MemberJson {
    fn is(&self, membership: &MembershipState) -> bool {
        self.content.get("membership").and_then(Value::as_str) == Some(membership.as_str())
    }

    fn profile_text(&self, field: &str) -> Option<String> {
        text_in(&self.content, field).or_else(|| text_in(&self.unsigned.prev_content, field))
    }
}

async fn member_events(room: &Room, membership: MembershipState) -> Result<Vec<MemberJson>> {
    let mut request = MembersRequest::new(room.room_id().to_owned());
    request.membership = Some(membership.clone());
    let config = RequestConfig::new()
        .timeout(MEMBERS_WAIT)
        .retry_limit(MEMBERS_TRIES);
    let response = room
        .client()
        .send(request)
        .with_request_config(config)
        .await
        .map_err(AppError::other)?;
    let read = |event: &Raw<_>| match event.deserialize_as_unchecked::<MemberJson>() {
        Ok(member) => Some(member),
        Err(e) => {
            tracing::debug!(room = %room.room_id(), "skipping a membership that does not parse: {e}");
            None
        }
    };
    Ok(response
        .chunk
        .iter()
        .filter_map(read)
        .filter(|member| member.is(&membership))
        .collect())
}

struct Profile {
    name: Option<String>,
    avatar_mxc: Option<String>,
}

impl Profile {
    fn written_in(member: &MemberJson) -> Self {
        Self {
            name: member.profile_text("displayname"),
            avatar_mxc: member
                .profile_text("avatar_url")
                .filter(|mxc| mxc.starts_with(AVATAR_SCHEME)),
        }
    }

    fn or(self, other: Self) -> Self {
        Self {
            name: self.name.or(other.name),
            avatar_mxc: self.avatar_mxc.or(other.avatar_mxc),
        }
    }
}

async fn kept_profiles(room: &Room, members: &[MemberJson]) -> HashMap<OwnedUserId, Profile> {
    let users: Vec<OwnedUserId> = members
        .iter()
        .map(|member| member.state_key.clone())
        .collect();
    let client = room.client();
    match client
        .state_store()
        .get_profiles(room.room_id(), &users)
        .await
    {
        Ok(kept) => kept
            .into_iter()
            .map(|(user, profile)| {
                let profile = Profile {
                    name: profile.content.displayname,
                    avatar_mxc: profile.content.avatar_url.map(|mxc| mxc.to_string()),
                };
                (user.to_owned(), profile)
            })
            .collect(),
        Err(e) => {
            tracing::debug!(room = %room.room_id(), "could not read the profiles kept: {e}");
            HashMap::new()
        }
    }
}

async fn profiles_of(room: &Room, members: &[MemberJson]) -> Vec<Profile> {
    let mut kept = kept_profiles(room, members).await;
    members
        .iter()
        .map(|member| {
            let written = Profile::written_in(member);
            let Some(kept) = kept.remove(&member.state_key) else {
                return written;
            };
            if member.sender == member.state_key {
                written.or(kept)
            } else {
                kept.or(written)
            }
        })
        .collect()
}

async fn senders_named(room: &Room, members: &[MemberJson]) -> HashMap<OwnedUserId, NamedUser> {
    let senders: HashSet<&OwnedUserId> = members.iter().map(|member| &member.sender).collect();
    let mut named = HashMap::with_capacity(senders.len());
    for sender in senders {
        named.insert(sender.clone(), named_member(room, sender).await);
    }
    named
}

async fn outsiders_of(room: &Room, kind: OutsiderKind) -> Result<Vec<Outsider>> {
    let members = member_events(room, membership_of(kind)).await?;
    let profiles = profiles_of(room, &members).await;
    let names: Vec<(&MatrixUserId, Option<&str>)> = members
        .iter()
        .zip(&profiles)
        .map(|(member, profile)| (member.state_key.as_ref(), profile.name.as_deref()))
        .collect();
    let names = member_names(room, &names).await;
    let senders = senders_named(room, &members).await;
    let mut outsiders: Vec<Outsider> = members
        .into_iter()
        .zip(profiles)
        .zip(names)
        .map(|((member, profile), name)| Outsider {
            by: senders
                .get(&member.sender)
                .cloned()
                .unwrap_or_else(|| NamedUser::unnamed(member.sender.as_str())),
            reason: text_in(&member.content, "reason").and_then(membership_reason),
            user_id: UserId::new(member.state_key.as_str()),
            name,
            avatar_mxc: profile.avatar_mxc,
            event_id: member.event_id,
            since_ms: member.origin_server_ts,
        })
        .collect();
    put_in_order(kind, &mut outsiders);
    Ok(outsiders)
}

async fn anyone_may_be_asking(room: &Room) -> bool {
    let asks = matches!(
        room.join_rule(),
        Some(RoomJoinRule::Knock | RoomJoinRule::KnockRestricted(_))
    );
    asks || room
        .members_no_sync(RoomMemberships::KNOCK)
        .await
        .is_ok_and(|asking| !asking.is_empty())
}

async fn listed_in(room: &Room, kind: OutsiderKind) -> Result<Vec<Outsider>> {
    match kind {
        OutsiderKind::Asking if !anyone_may_be_asking(room).await => Ok(Vec::new()),
        OutsiderKind::Asking | OutsiderKind::Banned => outsiders_of(room, kind).await,
    }
}

struct Follow<'a> {
    room: &'a Room,
    kind: OutsiderKind,
    listed: HashSet<String>,
    join_rule: Option<RoomJoinRule>,
    failed: bool,
}

impl Follow<'_> {
    fn is_moved_by(&self, event: &StateTouch) -> bool {
        event.event_type == MEMBER_EVENT
            && event.state_key.as_ref().is_some_and(|user| {
                event.content.membership.as_deref() == Some(membership_of(self.kind).as_str())
                    || self.listed.contains(user)
            })
    }

    fn is_moved_by_sync(&self, update: &JoinedRoomUpdate) -> bool {
        let (State::Before(state) | State::After(state)) = &update.state;
        let in_state = state
            .iter()
            .filter_map(|event| event.deserialize_as_unchecked::<StateTouch>().ok());
        let in_timeline = update
            .timeline
            .events
            .iter()
            .filter_map(|event| event.raw().deserialize_as_unchecked::<StateTouch>().ok());
        self.failed
            || update.timeline.limited
            || (self.kind == OutsiderKind::Asking && self.room.join_rule() != self.join_rule)
            || in_state
                .chain(in_timeline)
                .any(|event| self.is_moved_by(&event))
    }

    async fn read(&mut self) -> Result<Vec<Outsider>> {
        self.join_rule = self.room.join_rule();
        let listed = listed_in(self.room, self.kind).await;
        self.failed = listed.is_err();
        if let Ok(people) = &listed {
            self.listed = people
                .iter()
                .map(|person| person.user_id.to_string())
                .collect();
        }
        listed
    }

    async fn moved(
        &self,
        updates: &mut broadcast::Receiver<RoomUpdate>,
        decided: &mut broadcast::Receiver<OwnedRoomId>,
    ) -> bool {
        if self.failed {
            sleep(AFTER_A_FAILURE).await;
        }
        loop {
            tokio::select! {
                update = updates.recv() => match update {
                    Ok(RoomUpdate::Joined { updates, .. }) if self.is_moved_by_sync(&updates) => {
                        return true;
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => return true,
                    Err(RecvError::Closed) => return false,
                },
                told = decided.recv() => match told {
                    Ok(room_id) if *room_id != *self.room.room_id() => {}
                    Ok(_) | Err(RecvError::Lagged(_)) => return true,
                    Err(RecvError::Closed) => return false,
                },
            }
        }
    }
}

async fn follow(
    room: &Room,
    kind: OutsiderKind,
    listed_tx: mpsc::Sender<Result<Vec<Outsider>>>,
    mut decided: broadcast::Receiver<OwnedRoomId>,
) {
    let mut updates = room.subscribe_to_updates();
    let mut follow = Follow {
        room,
        kind,
        listed: HashSet::new(),
        join_rule: None,
        failed: false,
    };
    let mut sent = None;
    loop {
        match follow.read().await {
            Ok(people) if sent.as_ref() == Some(&people) => {}
            Ok(people) => {
                sent = Some(people.clone());
                if listed_tx.send(Ok(people)).await.is_err() {
                    return;
                }
            }
            Err(e) => {
                if listed_tx.send(Err(e)).await.is_err() {
                    return;
                }
            }
        }
        let moved = tokio::select! {
            () = listed_tx.closed() => false,
            moved = follow.moved(&mut updates, &mut decided) => moved,
        };
        if !moved {
            return;
        }
    }
}

pub(in crate::adapters::matrix) struct MatrixOutsiders {
    matrix: Arc<ClientHandle>,
    decided: broadcast::Sender<OwnedRoomId>,
}

impl MatrixOutsiders {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self {
            matrix,
            decided: broadcast::channel(DECIDED_CAP).0,
        }
    }
}

async fn moderate(room: &Room, user: OwnedUserId, action: Moderation) -> InviteResult {
    let levels = room.power_levels_or_default().await;
    let powers = moderation_powers(&levels, room.own_user_id(), &user);
    if !powers.allow(action) {
        return Err(InviteFailure::Refused);
    }
    send_moderation(room, user, action, None)
        .await
        .map_err(|e| invite_failure(&e))
}

#[async_trait]
impl OutsiderPort for MatrixOutsiders {
    async fn follow_outsiders(
        &self,
        room_id: &RoomId,
        kind: OutsiderKind,
        listed_tx: mpsc::Sender<Result<Vec<Outsider>>>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        follow(&room, kind, listed_tx, self.decided.subscribe()).await;
        Ok(())
    }

    async fn decide(&self, room_id: &RoomId, user_id: &UserId, decision: Decision) -> InviteResult {
        let room = self
            .matrix
            .room(room_id)
            .await
            .map_err(|_| InviteFailure::Failed)?;
        let user = parse_user(user_id).map_err(|_| InviteFailure::Failed)?;
        let outcome = match decision {
            Decision::Accept => invite(&room, user, None, RequestConfig::short_retry()).await,
            Decision::Decline => moderate(&room, user, Moderation::Kick).await,
            Decision::Unban => moderate(&room, user, Moderation::Unban).await,
        };
        match outcome {
            Ok(()) => {
                tracing::info!(%room_id, %user_id, ?decision, "decided about someone outside the room");
                drop(self.decided.send(room.room_id().to_owned()));
            }
            Err(failure) => {
                tracing::warn!(%room_id, %user_id, ?decision, ?failure, "the decision did not go through");
            }
        }
        outcome
    }

    async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        self.matrix.fetch_avatars(mxcs).await
    }
}
