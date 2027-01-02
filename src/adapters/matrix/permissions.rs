use matrix_sdk::Room;
use matrix_sdk::ruma::UserId;
use matrix_sdk::ruma::events::room::power_levels::{
    PowerLevelAction, RoomPowerLevels, UserPowerLevel,
};
use matrix_sdk::ruma::events::{MessageLikeEventType, StateEventType, TimelineEventType};

use crate::adapters::room_banner::UNSTABLE_BANNER_TYPE;
use crate::domain::event_size::Encryption;
use crate::domain::message::MessagePermissions;
use crate::domain::poll::PollPermissions;
use crate::domain::room::SpacePowers;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{EditPowers, RoomSetting};
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::{Permission, PermissionLevel, Permissions};
use crate::domain::room_roles::{GivenRole, RoomRoles};
use crate::domain::user_info::{ModerationPowers, UserId as DomainUserId};

pub(super) struct RoomPermissions {
    pub(super) polls: PollPermissions,
    pub(super) messages: MessagePermissions,
    pub(super) invite: bool,
    pub(super) edit: bool,
    pub(super) calls: bool,
    pub(super) roles: RoomRoles,
}

pub(super) struct SpacePermissions {
    pub(super) powers: SpacePowers,
    pub(super) roles: RoomRoles,
}

struct Sending<'a> {
    levels: &'a RoomPowerLevels,
    own: &'a UserId,
    encryption: Encryption,
}

impl<'a> Sending<'a> {
    fn in_room(room: &'a Room, levels: &'a RoomPowerLevels) -> Self {
        Self {
            levels,
            own: room.own_user_id(),
            encryption: Encryption::when(room.encryption_state().is_encrypted()),
        }
    }

    fn allows(&self, event_type: MessageLikeEventType) -> bool {
        let on_the_wire = sent_as(&event_type, self.encryption);
        self.levels.user_can_send_message(self.own, on_the_wire)
            && self.levels.user_can_send_message(self.own, event_type)
    }

    fn polls(&self) -> PollPermissions {
        PollPermissions {
            vote: self.allows(MessageLikeEventType::UnstablePollResponse),
            end: self.allows(MessageLikeEventType::UnstablePollEnd),
            start: self.allows(MessageLikeEventType::UnstablePollStart),
        }
    }

    fn messages(&self) -> MessagePermissions {
        MessagePermissions {
            send_messages: self.allows(MessageLikeEventType::RoomMessage),
            react: self.allows(MessageLikeEventType::Reaction),
            send_stickers: self.allows(MessageLikeEventType::Sticker),
            delete_own: self.levels.user_can_redact_own_event(self.own),
            delete_others: self.levels.user_can_redact_event_of_other(self.own),
            pin: self
                .levels
                .user_can_send_state(self.own, StateEventType::RoomPinnedEvents),
            notify_room: self.levels.user_can_trigger_room_notification(self.own),
        }
    }
}

fn sent_in_the_clear(event_type: &MessageLikeEventType) -> bool {
    matches!(
        event_type,
        MessageLikeEventType::Reaction | MessageLikeEventType::RoomRedaction
    )
}

fn sent_as(event_type: &MessageLikeEventType, encryption: Encryption) -> MessageLikeEventType {
    match encryption {
        Encryption::Megolm if !sent_in_the_clear(event_type) => MessageLikeEventType::RoomEncrypted,
        Encryption::Megolm | Encryption::Plain => event_type.clone(),
    }
}

pub(super) async fn room_permissions(room: &Room) -> RoomPermissions {
    let levels = room.power_levels_or_default().await;
    let own = room.own_user_id();
    let sending = Sending::in_room(room, &levels);
    RoomPermissions {
        polls: sending.polls(),
        messages: sending.messages(),
        invite: levels.user_can_invite(own),
        edit: edit_powers(RoomKind::Room, &levels, own).any() || may_upgrade(&levels, own),
        calls: levels.user_can_send_state(own, StateEventType::CallMember),
        roles: roles_in(&levels, own),
    }
}

pub(super) fn roles_in(levels: &RoomPowerLevels, own: &UserId) -> RoomRoles {
    let creators = levels.rules.privileged_creators.iter().flatten();
    RoomRoles {
        own: DomainUserId::new(own.as_str()),
        owners: creators
            .map(|creator| DomainUserId::new(creator.as_str()))
            .collect(),
        levels: levels
            .users
            .iter()
            .map(|(user, level)| (DomainUserId::new(user.as_str()), i64::from(*level)))
            .collect(),
        everyone_else: levels.users_default.into(),
        permissions: Permissions::of(|permission| level_of(levels, permission)),
    }
}

pub(super) const MESSAGE_TYPES: [TimelineEventType; 3] = [
    TimelineEventType::RoomMessage,
    TimelineEventType::RoomEncrypted,
    TimelineEventType::Sticker,
];

pub(super) fn state_types(permission: Permission) -> Vec<StateEventType> {
    match permission {
        Permission::PinMessages => vec![StateEventType::RoomPinnedEvents],
        Permission::JoinCalls => vec![StateEventType::CallMember],
        Permission::AddRooms => vec![StateEventType::SpaceChild],
        Permission::ChangeDetails => [
            RoomSetting::Name,
            RoomSetting::Topic,
            RoomSetting::Avatar,
            RoomSetting::Banner,
        ]
        .map(written_as)
        .into(),
        Permission::ChangeAddresses => vec![written_as(RoomSetting::Addresses)],
        Permission::ChangeAccess => vec![written_as(RoomSetting::Access)],
        Permission::ChangeHistory => vec![written_as(RoomSetting::History)],
        Permission::TurnOnEncryption => vec![written_as(RoomSetting::Encryption)],
        Permission::ChangeRoles => vec![written_as(RoomSetting::Roles)],
        Permission::Upgrade => vec![StateEventType::RoomTombstone],
        Permission::SendMessages
        | Permission::React
        | Permission::NotifyEveryone
        | Permission::DeleteMessages
        | Permission::Invite
        | Permission::Remove
        | Permission::Ban => Vec::new(),
    }
}

fn level_of(levels: &RoomPowerLevels, permission: Permission) -> PermissionLevel {
    let needed = match permission {
        Permission::SendMessages => {
            let named = MESSAGE_TYPES
                .iter()
                .filter_map(|kind| levels.events.get(kind));
            named.chain([&levels.events_default]).copied().collect()
        }
        Permission::React => vec![levels.for_message(MessageLikeEventType::Reaction)],
        Permission::NotifyEveryone => vec![levels.notifications.room],
        Permission::DeleteMessages => vec![levels.for_action(PowerLevelAction::RedactOther)],
        Permission::Invite => vec![levels.invite],
        Permission::Remove => vec![levels.kick],
        Permission::Ban => vec![levels.ban],
        Permission::PinMessages
        | Permission::JoinCalls
        | Permission::AddRooms
        | Permission::ChangeDetails
        | Permission::ChangeAddresses
        | Permission::ChangeAccess
        | Permission::ChangeHistory
        | Permission::TurnOnEncryption
        | Permission::ChangeRoles
        | Permission::Upgrade => state_types(permission)
            .into_iter()
            .map(|kind| levels.for_state(kind))
            .collect(),
    };
    PermissionLevel::spanning(needed.into_iter().map(i64::from))
}

pub(super) fn written_as(setting: RoomSetting) -> StateEventType {
    match setting {
        RoomSetting::Name => StateEventType::RoomName,
        RoomSetting::Topic => StateEventType::RoomTopic,
        RoomSetting::Avatar => StateEventType::RoomAvatar,
        RoomSetting::Banner => StateEventType::from(UNSTABLE_BANNER_TYPE),
        RoomSetting::Access => StateEventType::RoomJoinRules,
        RoomSetting::Addresses => StateEventType::RoomCanonicalAlias,
        RoomSetting::History => StateEventType::RoomHistoryVisibility,
        RoomSetting::Encryption => StateEventType::RoomEncryption,
        RoomSetting::Roles => StateEventType::RoomPowerLevels,
    }
}

pub(super) fn edit_powers(kind: RoomKind, levels: &RoomPowerLevels, own: &UserId) -> EditPowers {
    EditPowers::of(kind, |setting| {
        levels.user_can_send_state(own, written_as(setting))
    })
}

pub(super) fn may_upgrade(levels: &RoomPowerLevels, own: &UserId) -> bool {
    levels.user_can_send_state(own, StateEventType::RoomTombstone)
}

pub(super) async fn may_change(room: &Room, setting: RoomSetting) -> bool {
    room.power_levels_or_default()
        .await
        .user_can_send_state(room.own_user_id(), written_as(setting))
}

pub(super) async fn space_permissions(space: &Room) -> SpacePermissions {
    let levels = space.power_levels_or_default().await;
    let own = space.own_user_id();
    SpacePermissions {
        powers: SpacePowers {
            invite: levels.user_can_invite(own),
            add_children: levels.user_can_send_state(own, StateEventType::SpaceChild),
            edit: edit_powers(RoomKind::Space, &levels, own).any(),
        },
        roles: roles_in(&levels, own),
    }
}

pub(super) async fn may_give_role(room: &Room, user: &UserId, role: GivenRole) -> bool {
    let levels = room.power_levels_or_default().await;
    let own = room.own_user_id();
    levels.user_can_change_user_power_level(own, user) && roles_in(&levels, own).may_give(role)
}

pub(super) async fn level_to_require(
    room: &Room,
    permission: Permission,
    role: MemberRole,
) -> Option<i64> {
    let levels = room.power_levels_or_default().await;
    let roles = roles_in(&levels, room.own_user_id());
    roles
        .may_require(permission, role)
        .then(|| roles.level_requiring(role))
}

pub(super) async fn may_invite(room: &Room) -> bool {
    room.power_levels_or_default()
        .await
        .user_can_invite(room.own_user_id())
}

pub(super) async fn poll_permissions(room: &Room) -> PollPermissions {
    let levels = room.power_levels_or_default().await;
    Sending::in_room(room, &levels).polls()
}

pub(super) async fn message_permissions(room: &Room) -> MessagePermissions {
    let levels = room.power_levels_or_default().await;
    Sending::in_room(room, &levels).messages()
}

pub(super) async fn may_send(
    room: &Room,
    event_type: MessageLikeEventType,
    encryption: Encryption,
) -> bool {
    let levels = room.power_levels_or_default().await;
    Sending {
        levels: &levels,
        own: room.own_user_id(),
        encryption,
    }
    .allows(event_type)
}

pub(super) fn member_role(level: UserPowerLevel) -> MemberRole {
    match level {
        UserPowerLevel::Infinite => MemberRole::Owner,
        UserPowerLevel::Int(level) => MemberRole::for_level(level.into()),
        _ => MemberRole::Member,
    }
}

pub(super) fn moderation_powers(
    levels: &RoomPowerLevels,
    own: &UserId,
    target: &UserId,
) -> ModerationPowers {
    ModerationPowers {
        kick: levels.user_can_kick_user(own, target),
        ban: levels.user_can_ban_user(own, target),
        unban: levels.user_can_unban_user(own, target),
    }
}
