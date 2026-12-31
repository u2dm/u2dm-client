mod sheets;

use u2dm_probe::view::rooms::{
    DirectoryDto, InviteDto, MessagePermissionsDto, OtherLevelsDto, PollPermissionsDto, RemovalDto,
    RoomDto, SpaceDto, SpaceHeadingDto, SpaceRowDto,
};

use self::sheets::{banner, history_visibility};
pub(super) use self::sheets::{
    create_room, invite_people, invite_sheet, leave_space, removal_sheet, room_edit, room_info,
    room_log, room_menu, room_preview, shown_banner, space_index, upgrade,
};
use super::calls::room_call;
use crate::adapters::demo::probe::names;
use crate::commands::view::{
    DirectoryView, InvitesSection, OtherLevels, RoomBannersView, SpaceRow,
};
use crate::domain::departure::Removal;
use crate::domain::invite::Invite;
use crate::domain::member_name::NamedUser;
use crate::domain::room::{Room, Space};

fn room(source: &Room) -> RoomDto {
    RoomDto {
        id: source.id.to_string(),
        name: source.display_name.clone(),
        is_direct: source.is_direct,
        direct_partner: source.direct_partner.as_ref().map(ToString::to_string),
        is_encrypted: source.is_encrypted,
        history_visibility: history_visibility(source.history_visibility).to_owned(),
        poll_permissions: PollPermissionsDto {
            vote: source.poll_permissions.vote,
            end: source.poll_permissions.end,
            start: source.poll_permissions.start,
        },
        message_permissions: MessagePermissionsDto {
            send_messages: source.message_permissions.send_messages,
            react: source.message_permissions.react,
            send_stickers: source.message_permissions.send_stickers,
            delete_own: source.message_permissions.delete_own,
            delete_others: source.message_permissions.delete_others,
            pin: source.message_permissions.pin,
        },
        may_invite: source.may_invite,
        may_join_calls: source.may_join_calls,
        call: source.call.as_deref().map(room_call),
        member_count: source.member_count,
        notifies_besides_mentions: source.notifies_besides_mentions,
        unread_mentions: source.mentions.counted,
        seen_mentions: source.mentions.seen,
        has_activity: source.has_activity,
        muted: source.muted(),
        alert: source.alert(),
        mention: source.mention(),
        hint: source.hint(),
        last_activity_ts: source.last_activity_ts,
        last_message_sender: source.last_message_sender.as_ref().map(NamedUser::shown),
        last_message_profile: source.last_message_profile.clone(),
        last_message_body: source.last_message_body.plain.clone(),
        last_message_is_own: source.last_message_is_own,
        last_message_edited: source.last_message_edited,
        successor: source.successor.as_ref().map(ToString::to_string),
        predecessor: source.predecessor.as_ref().map(ToString::to_string),
    }
}

fn space(source: &Space) -> SpaceDto {
    SpaceDto {
        id: source.id.clone(),
        name: source.name.clone(),
        member_count: source.member_count,
        child_room_ids: source.child_room_ids.clone(),
        child_space_ids: source.child_space_ids.clone(),
        order: source.order.clone(),
        may_invite: source.powers.invite,
        may_add_children: source.powers.add_children,
        may_change_banner: source.powers.change_banner,
        alert: source.alert,
        mention: source.mention,
        hint: source.hint,
    }
}

fn space_row(source: &SpaceRow) -> SpaceRowDto {
    SpaceRowDto {
        id: source.id.clone(),
        name: source.name.clone(),
        parent: source.parent.clone(),
        rooms: source.rooms,
        subspaces: source.subspaces,
        alert: source.flags.alert,
        mention: source.flags.mention,
        hint: source.flags.hint,
    }
}

fn other_levels(source: &OtherLevels) -> OtherLevelsDto {
    OtherLevelsDto {
        behind_alert: source.behind.alert,
        behind_mention: source.behind.mention,
        behind_hint: source.behind.hint,
        unread_room_id: source.unread_room.as_ref().map(|room| room.id.to_string()),
        unread_room_name: source.unread_room.as_ref().map(|room| room.name.clone()),
    }
}

pub(super) fn directory(source: &DirectoryView, banners: &RoomBannersView) -> DirectoryDto {
    DirectoryDto {
        scope: names::room_scope(source.scope).to_owned(),
        space_id: source.space_id.clone(),
        listed_space: SpaceHeadingDto {
            id: source.listed_space.id.clone(),
            name: source.listed_space.name.clone(),
            member_count: source.listed_space.member_count,
            may_invite: source.listed_space.may_invite,
            may_add_children: source.listed_space.may_add_children,
            may_change_banner: source.listed_space.may_change_banner,
            parent: source.listed_space.parent.clone(),
            depth: source.listed_space.depth,
            banner: banner(
                &banners.space,
                Some(source.listed_space.id.as_str()).filter(|id| !id.is_empty()),
            ),
        },
        other_levels: other_levels(&source.other_levels),
        direct_alert: source.direct_flags.alert,
        direct_mention: source.direct_flags.mention,
        direct_hint: source.direct_flags.hint,
        invites_pending: source.invites_pending,
        attention: source.attention,
        invites: source.invites.iter().map(|entry| invite(entry)).collect(),
        invites_section: invites_section_word(source.invites_section).to_owned(),
        removals: source.removals.iter().map(|entry| removal(entry)).collect(),
        rooms: source.rooms.iter().map(|entry| room(entry)).collect(),
        space_rows: source.space_rows.iter().map(space_row).collect(),
        spaces: source.spaces.iter().map(space).collect(),
    }
}

const fn invites_section_word(section: InvitesSection) -> &'static str {
    match section {
        InvitesSection::Folded => "folded",
        InvitesSection::Unfolded => "unfolded",
        InvitesSection::Matches => "matches",
    }
}

fn invite(source: &Invite) -> InviteDto {
    InviteDto {
        id: source.id.to_string(),
        name: source.name.clone(),
        kind: names::invite_kind(source.kind).to_owned(),
        inviter: source
            .inviter
            .as_ref()
            .map(|inviter| inviter.user_id.clone()),
        inviter_name: source.inviter.as_ref().map(NamedUser::shown),
        topic: source.topic.clone(),
        has_avatar_mxc: source.avatar_mxc.is_some(),
        received_ts: source.received_ts,
    }
}

fn removal(source: &Removal) -> RemovalDto {
    RemovalDto {
        id: source.id.to_string(),
        name: source.name.clone(),
        kind: names::removal_kind(source.kind).to_owned(),
        is_space: source.is_space,
        is_direct: source.is_direct,
        by: source.by.user_id.clone(),
        by_name: source.by.shown(),
        reason: source.reason.clone(),
        has_avatar_mxc: source.avatar_mxc.is_some(),
        removed_ts: source.removed_ts,
    }
}
