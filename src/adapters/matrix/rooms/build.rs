use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures_util::{StreamExt, stream};
use matrix_sdk::deserialized_responses::SyncOrStrippedState;
use matrix_sdk::latest_events::LatestEventValue;
use matrix_sdk::notification_settings::{
    IsEncrypted, IsOneToOne, NotificationSettings, RoomNotificationMode,
};
use matrix_sdk::ruma::events::poll::unstable_start::SyncUnstablePollStartEvent;
use matrix_sdk::ruma::events::room::member::MembershipState;
use matrix_sdk::ruma::events::room::message::{Relation, RoomMessageEventContent};
use matrix_sdk::ruma::events::rtc::notification::CallIntent;
use matrix_sdk::ruma::events::space::child::{
    OriginalSyncSpaceChildEvent, SpaceChildEventContent, SpaceChildOrd,
};
use matrix_sdk::ruma::events::space_order::SpaceOrderEventContent;
use matrix_sdk::ruma::events::{
    AnyMessageLikeEventContent, AnySyncMessageLikeEvent, AnySyncStateEvent, AnySyncTimelineEvent,
    SyncMessageLikeEvent, SyncStateEvent,
};
use matrix_sdk::ruma::{OwnedDirectUserIdentifier, OwnedUserId};
use matrix_sdk::{Client, Room};
use tracing::Instrument;

use crate::adapters::matrix::member_name::named_member;
use crate::adapters::matrix::message_profile::{profile_of_content, profile_of_event};
use crate::adapters::matrix::permissions::{room_permissions, space_permissions};
use crate::adapters::matrix::preview::{self, MessagePreview};
use crate::adapters::matrix::room_state::{event_ids, history_visibility};
use crate::adapters::matrix::rtc::room_call;
use crate::adapters::matrix::server_notices::previews_ignored_notice;
use crate::domain::member_name::NamedUser;
use crate::domain::message::{MessagePreviewKind, RichText, ServiceEvent};
use crate::domain::message_profile::MessageProfile;
use crate::domain::room::{
    NotifyMode, Room as DomainRoom, RoomId, Space as DomainSpace, UnreadMentions,
};
use crate::domain::user_info::UserId;
use crate::util::unix_now_ms;

const SEED_INFLIGHT: usize = 16;

pub(super) async fn room_avatar_mxc(room: &Room, is_direct: bool) -> Option<String> {
    if let Some(mxc) = room.avatar_url() {
        return Some(mxc.to_string());
    }
    if !is_direct {
        return None;
    }
    room.heroes()
        .await
        .first()
        .and_then(|hero| hero.avatar_url.as_ref())
        .map(ToString::to_string)
}

pub(super) struct UnreadFlags {
    pub(super) notifies_besides_mentions: bool,
    pub(super) mentions: u64,
    pub(super) has_activity: bool,
    pub(super) notify: NotifyMode,
}

pub(super) async fn default_notification_mode(
    room: &Room,
    settings: &NotificationSettings,
) -> RoomNotificationMode {
    settings
        .get_default_room_notification_mode(
            IsEncrypted::from(room.encryption_state().is_encrypted()),
            IsOneToOne::from(room.active_members_count() == 2),
        )
        .await
}

async fn notify_mode(room: &Room, settings: &NotificationSettings) -> NotifyMode {
    let mode = match settings
        .get_user_defined_room_notification_mode(room.room_id())
        .await
    {
        Some(mode) => mode,
        None => default_notification_mode(room, settings).await,
    };
    match mode {
        RoomNotificationMode::AllMessages => NotifyMode::AllMessages,
        RoomNotificationMode::MentionsAndKeywordsOnly => NotifyMode::MentionsOnly,
        RoomNotificationMode::Mute => NotifyMode::Muted,
    }
}

pub(super) fn notification_mode_for(mode: NotifyMode) -> RoomNotificationMode {
    match mode {
        NotifyMode::AllMessages => RoomNotificationMode::AllMessages,
        NotifyMode::MentionsOnly => RoomNotificationMode::MentionsAndKeywordsOnly,
        NotifyMode::Muted => RoomNotificationMode::Mute,
    }
}

pub(super) async fn unread_flags(room: &Room, settings: &NotificationSettings) -> UnreadFlags {
    let messages = room.num_unread_messages();
    let notifications = room.num_unread_notifications();
    let mentions = room.num_unread_mentions();
    let notify = notify_mode(room, settings).await;

    tracing::debug!(
        room = %room.room_id(),
        messages,
        notifications,
        mentions,
        ?notify,
        "unread flags"
    );
    UnreadFlags {
        notifies_besides_mentions: notifications > mentions,
        mentions,
        has_activity: messages > 0,
        notify,
    }
}

pub(super) async fn build_single_room(room: &Room, settings: &NotificationSettings) -> DomainRoom {
    build_room(room, settings)
        .instrument(tracing::debug_span!("room_build", room_id = %room.room_id()))
        .await
}

async fn build_room(room: &Room, settings: &NotificationSettings) -> DomainRoom {
    let display_name = room
        .cached_display_name()
        .map(|dn| dn.to_string())
        .unwrap_or_default();
    let flags = unread_flags(room, settings).await;
    let is_direct = room.is_direct().await.unwrap_or_default();
    let member_count = room.joined_members_count();
    let last_activity_ts: u64 = room.latest_event_timestamp().map_or(0, |ts| ts.0.into());
    let last_message = build_last_message(room, is_direct).await;
    let permissions = room_permissions(room).await;
    DomainRoom {
        id: RoomId::new(room.room_id().to_string()),
        display_name,
        avatar_mxc: room_avatar_mxc(room, is_direct).await,
        topic: room.topic().filter(|topic| !topic.trim().is_empty()),
        canonical_alias: room.canonical_alias().map(|alias| alias.to_string()),
        is_direct,
        direct_partner: direct_partner(room),
        is_encrypted: room.encryption_state().is_encrypted(),
        event_ids: event_ids(room.version().as_ref()),
        history_visibility: history_visibility(&room.history_visibility_or_default()),
        poll_permissions: permissions.polls,
        message_permissions: permissions.messages,
        may_invite: permissions.invite,
        may_edit: permissions.edit,
        may_join_calls: permissions.calls,
        roles: Arc::new(permissions.roles),
        call: room_call(room, unix_now_ms()).await,
        member_count,
        notifies_besides_mentions: flags.notifies_besides_mentions,
        mentions: UnreadMentions::new(flags.mentions),
        has_activity: flags.has_activity,
        notify: flags.notify,
        last_activity_ts,
        last_message_sender: last_message.sender,
        last_message_profile: last_message.profile,
        last_message_kind: last_message.kind,
        last_message_body: last_message.body,
        last_message_service: last_message.service,
        last_message_is_own: last_message.is_own,
        last_message_edited: last_message.edited,
        successor: room
            .successor_room()
            .map(|successor| RoomId::new(successor.room_id.to_string())),
        predecessor: room
            .predecessor_room()
            .map(|predecessor| RoomId::new(predecessor.room_id.to_string())),
    }
}

fn direct_partner(room: &Room) -> Option<UserId> {
    let own = room.own_user_id();
    let mut partners = room
        .direct_targets()
        .into_iter()
        .filter_map(OwnedDirectUserIdentifier::into_user_id)
        .filter(|user_id| &**user_id != own);
    let partner = partners.next()?;
    partners
        .next()
        .is_none()
        .then(|| UserId::new(partner.to_string()))
}

#[derive(Default)]
struct LastMessage {
    sender: Option<NamedUser>,
    profile: Option<String>,
    kind: MessagePreviewKind,
    body: RichText,
    service: Option<ServiceEvent>,
    is_own: bool,
    edited: bool,
}

async fn build_last_message(room: &Room, is_direct: bool) -> LastMessage {
    let Some((preview, sender_id)) = latest_message_preview(&room.latest_event()) else {
        return LastMessage::default();
    };
    if previews_ignored_notice(room, &preview).await {
        return LastMessage::default();
    }

    let is_own = sender_id
        .as_ref()
        .is_none_or(|sender| sender == room.own_user_id());

    let names_the_sender = preview.service.is_some() || preview.profile.is_some();
    let sender = if is_own || (is_direct && !names_the_sender) {
        None
    } else {
        match &sender_id {
            Some(sender) => Some(named_member(room, sender).await),
            None => None,
        }
    };

    LastMessage {
        sender,
        profile: preview.profile,
        kind: preview.kind,
        body: preview.body,
        service: preview.service,
        is_own,
        edited: preview.edited,
    }
}

fn latest_message_preview(
    value: &LatestEventValue,
) -> Option<(MessagePreview, Option<OwnedUserId>)> {
    match value {
        LatestEventValue::Remote(event) => {
            let profile = profile_of_event(event.raw());
            let preview = preview_from_event(&event.raw().deserialize().ok()?, profile.as_ref())?;
            Some((preview, event.sender()))
        }
        LatestEventValue::LocalIsSending(local)
        | LatestEventValue::LocalHasBeenSent { value: local, .. }
        | LatestEventValue::LocalCannotBeSent(local) => match local.content.deserialize().ok()? {
            AnyMessageLikeEventContent::RoomMessage(message) => {
                let (content, _) = local.content.raw();
                let profile = profile_of_content(content);
                Some((
                    preview_from_message_content(&message, profile.as_ref()),
                    None,
                ))
            }
            AnyMessageLikeEventContent::UnstablePollStart(poll) => {
                Some((preview::poll_start(&poll), None))
            }
            _ => None,
        },
        LatestEventValue::None | LatestEventValue::RemoteInvite { .. } => None,
    }
}

pub(super) fn preview_from_event(
    event: &AnySyncTimelineEvent,
    profile: Option<&MessageProfile>,
) -> Option<MessagePreview> {
    match event {
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
            SyncMessageLikeEvent::Original(message),
        )) => Some(preview_from_message_content(&message.content, profile)),
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomEncrypted(_)) => {
            Some(MessagePreview::labelled(MessagePreviewKind::Encrypted))
        }
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::Sticker(_)) => {
            Some(MessagePreview::labelled(MessagePreviewKind::Sticker).named_by(profile))
        }
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::UnstablePollStart(
            SyncUnstablePollStartEvent::Original(poll),
        )) => Some(preview::poll_start(&poll.content)),
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::CallInvite(_)) => {
            Some(MessagePreview::service(ServiceEvent::CallStarted))
        }
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RtcNotification(
            notification,
        )) => Some(MessagePreview::service(ServiceEvent::CallNotification {
            video: notification.as_original().is_some_and(|original| {
                matches!(original.content.call_intent, Some(CallIntent::Video))
            }),
            declined_by: None,
        })),
        AnySyncTimelineEvent::State(AnySyncStateEvent::RoomMember(member))
            if matches!(member.membership(), MembershipState::Knock) =>
        {
            Some(MessagePreview::service(ServiceEvent::Knocked))
        }
        _ => None,
    }
}

fn preview_from_message_content(
    content: &RoomMessageEventContent,
    profile: Option<&MessageProfile>,
) -> MessagePreview {
    if let Some(Relation::Replacement(replacement)) = &content.relates_to {
        let mut preview = preview::from_msgtype(&replacement.new_content.msgtype, profile);
        preview.edited = true;
        preview
    } else {
        preview::from_msgtype(&content.msgtype, profile)
    }
}

pub(super) async fn build_rooms(
    client: &Client,
    settings: &NotificationSettings,
) -> HashMap<String, Arc<DomainRoom>> {
    let joined = client
        .joined_rooms()
        .into_iter()
        .filter(|room| !room.is_space());
    stream::iter(joined)
        .map(|room| async move { build_single_room(&room, settings).await })
        .buffer_unordered(SEED_INFLIGHT)
        .map(|room| (room.id.to_string(), Arc::new(room)))
        .collect()
        .await
}

pub(super) async fn space_child_vias(space: &Room) -> Vec<(String, Vec<String>)> {
    let events = match space
        .get_state_events_static::<SpaceChildEventContent>()
        .await
    {
        Ok(events) => events,
        Err(e) => {
            tracing::debug!(space = %space.room_id(), "failed to read space children: {e}");
            return Vec::new();
        }
    };
    let events: Vec<_> = events
        .iter()
        .filter_map(|raw| raw.deserialize().ok())
        .collect();
    let mut children: Vec<&OriginalSyncSpaceChildEvent> = events
        .iter()
        .filter_map(|event| match event {
            SyncOrStrippedState::Sync(SyncStateEvent::Original(child))
                if !child.content.via.is_empty() =>
            {
                Some(child)
            }
            _ => None,
        })
        .collect();
    children.sort_by(SpaceChildOrd::cmp_space_child);
    children
        .into_iter()
        .map(|child| {
            let via = child.content.via.iter().map(ToString::to_string).collect();
            (child.state_key.to_string(), via)
        })
        .collect()
}

async fn space_child_ids(space: &Room) -> Vec<String> {
    space_child_vias(space)
        .await
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

async fn space_order(space: &Room) -> Option<String> {
    let raw = space
        .account_data_static::<SpaceOrderEventContent>()
        .await
        .ok()??;
    let event = raw.deserialize().ok()?;
    Some(event.content.order.to_string())
}

pub(super) async fn build_spaces_meta(client: &Client) -> Vec<DomainSpace> {
    let joined_spaces = client.joined_space_rooms();
    let space_ids: HashSet<String> = joined_spaces
        .iter()
        .map(|space| space.room_id().to_string())
        .collect();

    let space_ids = &space_ids;
    stream::iter(joined_spaces)
        .map(|space| async move {
            let name = space
                .cached_display_name()
                .map(|dn| dn.to_string())
                .unwrap_or_default();
            let (child_space_ids, child_room_ids) = space_child_ids(&space)
                .await
                .into_iter()
                .partition(|child| space_ids.contains(child));
            let avatar_mxc = space.avatar_url().map(|mxc| mxc.to_string());
            let order = space_order(&space).await;
            let permissions = space_permissions(&space).await;
            DomainSpace {
                id: space.room_id().to_string(),
                name,
                avatar_mxc,
                member_count: space.joined_members_count(),
                child_room_ids,
                child_space_ids,
                order,
                powers: permissions.powers,
                roles: Arc::new(permissions.roles),
                alert: false,
                mention: false,
                hint: false,
            }
        })
        .buffered(SEED_INFLIGHT)
        .collect()
        .await
}
