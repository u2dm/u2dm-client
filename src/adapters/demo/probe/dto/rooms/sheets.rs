use u2dm_probe::view::rooms::sheets::{
    AccessFormDto, AddressFormDto, AddressRowDto, AdmittedSpaceDto, BannerDto, CreateRoomDto,
    EditedPictureDto, HistoryFormDto, InvitePeopleDto, InviteSheetDto, InviteeDto, LeaveSpaceDto,
    ListingDto, MemberRowDto, OutsiderDto, OutsiderListDto, OutsidersDto, PermissionRowDto,
    PermissionsFormDto, PreviewedRoomDto, RemovalSheetDto, RoleMenuDto, RoleRowDto, RolesFormDto,
    RoomEditDto, RoomInfoDto, RoomLogDto, RoomMenuDto, RoomPreviewDto, SpaceChildDto,
    SpaceIndexDto, UpgradeDto, UpgradeInvitesDto, VersionFormDto,
};

use super::{invite, removal};
use crate::adapters::demo::probe::dto::message;
use crate::adapters::demo::probe::names;
use crate::commands::messages::UserMessageKind;
use crate::commands::view::{
    BannerShown, BannerView, CreateRoomView, EditedAvatar, EditedBanner, InvitePeopleView,
    InviteView, InviteeRow, LeaveSpaceView, OnlyAdminCheck, OutsiderListView, OutsiderRow,
    OutsidersView, PendingDecision, PermissionRow, RemovalView, RoleMenuTarget, RolesForm,
    RoomBannersView, RoomForm, RoomInfoView, RoomLogView, RoomMenuTarget, RoomPreviewSheet,
    RoomPreviewView, RoomUpgrade, RosterRow, ShownRoles, SpaceIndexRow, SpaceIndexView,
    UpgradeInvitesView, UpgradeView, VersionForm,
};
use crate::domain::departure::AdminStanding;
use crate::domain::room_access::JoinRule;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::RoomSetting;
use crate::domain::room_info::RosterSection;
use crate::domain::room_permissions::RequiredRole;
use crate::domain::room_preview::{PreviewMembership, RoomPreview};
use crate::domain::room_roles::{GivenRole, PowerLevel};
use crate::domain::room_state::HistoryVisibility;
use crate::domain::space_index::ChildKind;

pub(in crate::adapters::demo::probe::dto) fn create_room(source: &CreateRoomView) -> CreateRoomDto {
    CreateRoomDto {
        status: names::create_room_status(source.status).to_owned(),
        kind: names::room_kind(source.kind).to_owned(),
        parent: (!source.parent_name.is_empty()).then(|| source.parent_name.clone()),
        server: source.server_name.clone(),
        error: message(&source.error),
    }
}

pub(in crate::adapters::demo::probe::dto) fn invite_people(
    source: &InvitePeopleView,
) -> InvitePeopleDto {
    let target = source.target.as_ref();
    InvitePeopleDto {
        open: target.is_some(),
        room_id: target.map(|target| target.room_id.to_string()),
        room_name: target.map(|target| target.name.clone()),
        is_space: target.is_some_and(|target| target.space),
        search: names::people_search_status(source.search).to_owned(),
        limited: source.limited,
        sending: source.sending,
        error: message(&source.error),
        avatars_ready: source.avatars_ready,
        results: source.results.iter().map(invitee).collect(),
        picked: source.picked.iter().map(invitee).collect(),
    }
}

fn invitee(source: &InviteeRow) -> InviteeDto {
    InviteeDto {
        user_id: source.person.user_id.to_string(),
        shown: source.person.shown(),
        has_avatar_mxc: source.person.avatar_mxc.is_some(),
        membership: names::room_membership(source.person.membership).to_owned(),
        state: names::invitee_state(source.state).to_owned(),
        failure: (source.failure.kind != UserMessageKind::None).then(|| message(&source.failure)),
    }
}

pub(in crate::adapters::demo::probe::dto) fn upgrade_invites(
    source: &UpgradeInvitesView,
) -> UpgradeInvitesDto {
    UpgradeInvitesDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        stage: names::upgrade_invites_stage(source.stage).to_owned(),
        done: source.done,
        total: source.total,
        uninvited: source.uninvited,
        names: source.names.clone(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn upgrade(source: &UpgradeView) -> UpgradeDto {
    UpgradeDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        successor: names::upgrade_link(&source.successor).to_owned(),
        successor_id: source.successor.room_id().map(ToString::to_string),
        predecessor: names::upgrade_link(&source.predecessor).to_owned(),
        predecessor_id: source.predecessor.room_id().map(ToString::to_string),
    }
}

const NEWEST_LOG_LINES: usize = 12;

pub(in crate::adapters::demo::probe::dto) fn room_log(source: &RoomLogView) -> RoomLogDto {
    let lines = &source.log.lines;
    RoomLogDto {
        room_id: source.room_id.to_string(),
        name: source.name.clone(),
        lines: lines.len(),
        dropped: source.log.dropped,
        lines_landed: source.lines_landed,
        newest: lines
            .iter()
            .skip(lines.len().saturating_sub(NEWEST_LOG_LINES))
            .map(|line| {
                format!(
                    "{} {}: {}",
                    names::log_level(line.level),
                    line.target,
                    line.text
                )
            })
            .collect(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn room_menu(source: &RoomMenuTarget) -> RoomMenuDto {
    RoomMenuDto {
        room_id: source.room_id.to_string(),
        name: source.name.clone(),
        is_space: source.is_space,
        unread: source.unread,
        notify: names::notify_mode(source.notify).to_owned(),
        notify_busy: source.notify_busy,
        leaving: source.leaving,
        may_invite: source.may_invite,
        may_edit: source.may_edit,
        may_add_children: source.may_add_children,
        has_call: source.has_call,
    }
}

pub(in crate::adapters::demo::probe::dto) fn removal_sheet(
    source: &RemovalView,
) -> RemovalSheetDto {
    RemovalSheetDto {
        open: source.removal.is_some(),
        removal: source.removal.as_deref().map(removal),
        forgetting: source.forgetting,
        error: message(&source.error),
    }
}

pub(in crate::adapters::demo::probe::dto) fn leave_space(source: &LeaveSpaceView) -> LeaveSpaceDto {
    let space = source.space.as_ref();
    LeaveSpaceDto {
        open: space.is_some(),
        space_id: space.map(|space| space.id.to_string()),
        name: space.map(|space| space.name.clone()),
        rooms: space.map_or(0, |space| space.rooms),
        spaces: space.map_or(0, |space| space.spaces),
        standing: source.standing.map(|standing| {
            match standing {
                AdminStanding::OnlyAdmin => "only-admin",
                AdminStanding::NotOnlyAdmin => "not-only-admin",
            }
            .to_owned()
        }),
        leaving: source.leaving,
        error: message(&source.error),
    }
}

pub(in crate::adapters::demo::probe::dto) fn invite_sheet(source: &InviteView) -> InviteSheetDto {
    InviteSheetDto {
        open: source.invite.is_some(),
        invite: source.invite.as_deref().map(invite),
        answer: names::pending_answer(source.answer).to_owned(),
        error: message(&source.error),
    }
}

pub(in crate::adapters::demo::probe::dto) fn room_preview(
    source: &RoomPreviewView,
) -> RoomPreviewDto {
    let shown = match &source.sheet {
        RoomPreviewSheet::Loaded(shown) => Some(shown),
        RoomPreviewSheet::Closed
        | RoomPreviewSheet::Idle
        | RoomPreviewSheet::Loading
        | RoomPreviewSheet::Missing
        | RoomPreviewSheet::Unavailable
        | RoomPreviewSheet::Failed => None,
    };
    RoomPreviewDto {
        status: names::room_preview_status(&source.sheet).to_owned(),
        address: (!source.address.is_empty()).then(|| source.address.clone()),
        entry: source.entry,
        access: names::child_access(source.access).to_owned(),
        room: shown.map(|shown| previewed_room(&shown.room)),
        opens_event: shown.is_some_and(|shown| shown.opens_event),
        error: message(&source.error),
        avatars_ready: source.avatars_ready,
    }
}

fn previewed_room(source: &RoomPreview) -> PreviewedRoomDto {
    PreviewedRoomDto {
        room_id: source.id.to_string(),
        name: source.name.clone(),
        alias: source.alias.clone(),
        topic: source.topic.clone(),
        members: source.member_count,
        is_space: source.is_space,
        join_rule: source
            .join_rule
            .as_ref()
            .map(|rule| join_rule(rule).to_owned()),
        membership: match source.membership {
            PreviewMembership::Outsider => "outsider",
            PreviewMembership::Joined => "joined",
            PreviewMembership::Invited => "invited",
            PreviewMembership::Knocked => "knocked",
            PreviewMembership::Banned => "banned",
        }
        .to_owned(),
        has_avatar_mxc: source.avatar_mxc.is_some(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn space_index(source: &SpaceIndexView) -> SpaceIndexDto {
    SpaceIndexDto {
        status: names::space_index_status(source.status).to_owned(),
        space_name: source.space_name.clone(),
        parent: source.parent.clone(),
        avatars_ready: source.avatars_ready,
        pages_landed: source.pages_landed,
        rows: source.rows.iter().map(space_child).collect(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn banner(
    source: &BannerView,
    room_id: Option<&str>,
) -> BannerDto {
    shown_banner(source.of(room_id))
}

pub(in crate::adapters::demo::probe::dto) fn shown_banner(shown: &BannerShown) -> BannerDto {
    let (state, banner) = match shown {
        BannerShown::None => ("none", None),
        BannerShown::Unknown => ("unknown", None),
        BannerShown::Loading(banner) => ("loading", Some(banner)),
        BannerShown::Ready(banner) => ("ready", Some(banner)),
        BannerShown::Failed(banner) => ("failed", Some(banner)),
    };
    BannerDto {
        state: state.to_owned(),
        mxc: banner.map(|banner| banner.mxc.clone()),
    }
}

pub(in crate::adapters::demo::probe::dto) fn room_info(
    source: &RoomInfoView,
    banners: &RoomBannersView,
) -> RoomInfoDto {
    let card = source.card.as_ref();
    let about = source.about.as_ref();
    RoomInfoDto {
        open: card.is_some(),
        placement: names::room_info_placement(source.placement).to_owned(),
        room_id: card.map(|card| card.id.to_string()),
        name: card.map(|card| card.name.clone()),
        member_count: card.map(|card| card.member_count),
        is_direct: card.is_some_and(|card| card.is_direct),
        topic: card.and_then(|card| card.topic.clone()),
        topic_html: about
            .and_then(|about| about.topic.as_ref())
            .and_then(|topic| topic.html().map(str::to_owned)),
        alias: card.and_then(|card| card.alias.clone()),
        joined_at: about.and_then(|about| about.joined_at),
        link: about.map(|about| about.link.clone()),
        notify: names::notify_mode(source.notify).to_owned(),
        notify_busy: source.notify_busy,
        leaving: source.leaving,
        may_invite: card.is_some_and(|card| card.may_invite),
        may_edit: card.is_some_and(|card| card.may_edit),
        readable_by_anyone: card.is_some_and(|card| card.readable_by_anyone),
        banner: banner(&banners.sheet, card.map(|card| card.id.as_ref())),
        roster: names::roster_status(source.members.status).to_owned(),
        has_more: source.members.has_more,
        pages_landed: source.members.pages_landed,
        avatars_ready: source.members.avatars_ready,
        error: message(&source.error),
        rows: source.members.rows.iter().map(member_row).collect(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn room_edit(source: &RoomForm) -> RoomEditDto {
    let changeable = [
        ("name", RoomSetting::Name),
        ("topic", RoomSetting::Topic),
        ("avatar", RoomSetting::Avatar),
        ("banner", RoomSetting::Banner),
        ("access", RoomSetting::Access),
        ("addresses", RoomSetting::Addresses),
        ("history", RoomSetting::History),
        ("encryption", RoomSetting::Encryption),
        ("roles", RoomSetting::Roles),
    ];
    RoomEditDto {
        room_id: source.room_id.to_string(),
        is_space: source.kind == RoomKind::Space,
        shown_name: source.shown_name.clone(),
        name: source.settings.name.clone(),
        topic: source.settings.topic.clone(),
        may_change: changeable
            .into_iter()
            .filter(|(_, setting)| source.settings.powers.allow(*setting))
            .map(|(name, _)| name.to_owned())
            .collect(),
        avatar: edited_avatar(&source.avatar),
        banner: edited_banner(&source.banner),
        picking: source
            .picking
            .map(|picture| names::room_picture(picture).to_owned()),
        saving: source.saving,
        errors: source.errors.iter().map(message).collect(),
        page: names::room_edit_page(source.page).to_owned(),
        page_error: message(&source.page_error),
        access: access_form(source),
        addresses: address_form(source),
        history: HistoryFormDto {
            readers: names::history_readers(source.history.readers).to_owned(),
            busy: source.history.busy,
        },
        encryption: names::room_encryption(source.encryption).to_owned(),
        version: version_form(source),
        roles: roles_form(&source.roles),
        permissions: permissions_form(source),
    }
}

fn version_form(source: &RoomForm) -> VersionFormDto {
    let VersionForm { default, upgrade } = &source.version;
    VersionFormDto {
        present: source.settings.version.id.clone(),
        default: default.clone(),
        upgrade: names::room_upgrade(upgrade).to_owned(),
        makes_you_the_only_owner: matches!(
            upgrade,
            RoomUpgrade::Offered(offered) if offered.makes_you_the_only_owner
        ),
    }
}

fn permissions_form(source: &RoomForm) -> PermissionsFormDto {
    let roles = &source.roles.roles;
    PermissionsFormDto {
        offers: roles
            .present
            .roles_to_require()
            .map(|role| names::member_role(role).to_owned())
            .collect(),
        rows: roles
            .permissions(source.kind)
            .iter()
            .map(permission_row)
            .collect(),
    }
}

fn permission_row(source: &PermissionRow) -> PermissionRowDto {
    let (role, custom) = match source.required {
        RequiredRole::Role(role) => (Some(names::member_role(role).to_owned()), None),
        RequiredRole::Custom(level) => (None, Some(level)),
        RequiredRole::Mixed => (None, None),
    };
    PermissionRowDto {
        permission: names::permission(source.permission).to_owned(),
        role,
        custom,
        standing: names::role_standing(source.standing).to_owned(),
    }
}

fn roles_form(source: &RolesForm) -> RolesFormDto {
    let RolesForm { roles, members } = source;
    RolesFormDto {
        may_change: roles.present.may_change_roles(),
        holders: roles.present.holders().count(),
        status: names::roster_status(members.status).to_owned(),
        has_more: members.has_more,
        pages_landed: members.pages_landed,
        avatars_ready: members.avatars_ready,
        rows: members
            .rows
            .iter()
            .map(|row| role_row(row, roles))
            .collect(),
    }
}

fn role_row(source: &RosterRow, roles: &ShownRoles) -> RoleRowDto {
    match source {
        RosterRow::InvitedHeading => RoleRowDto {
            section: "invited-heading".to_owned(),
            user_id: None,
            name: None,
            role: None,
            custom_role: None,
            standing: None,
        },
        RosterRow::Member(member) => {
            let level = roles.level_of(&member.user_id);
            RoleRowDto {
                section: match member.section {
                    RosterSection::Joined => "joined",
                    RosterSection::Absent => "absent",
                    RosterSection::Invited => "invited",
                }
                .to_owned(),
                user_id: Some(member.user_id.clone()),
                name: Some(member.name.shown(&member.user_id)),
                role: Some(names::member_role(level.role()).to_owned()),
                custom_role: level.custom(),
                standing: Some(names::role_standing(roles.standing_of(&member.user_id)).to_owned()),
            }
        }
    }
}

pub(in crate::adapters::demo::probe::dto) fn role_menu(source: &RoleMenuTarget) -> RoleMenuDto {
    RoleMenuDto {
        room_id: source.room_id.to_string(),
        is_space: source.kind == RoomKind::Space,
        user_id: source.user_id.to_string(),
        name: source.name.clone(),
        offers: GivenRole::ALL
            .iter()
            .filter(|role| source.roles.offers(&source.user_id, **role))
            .map(|role| names::member_role(PowerLevel::from(*role).role()).to_owned())
            .collect(),
        only_admin: match source.only_admin {
            OnlyAdminCheck::NotOnlyAdmin => "no",
            OnlyAdminCheck::Checking => "checking",
            OnlyAdminCheck::OnlyAdmin => "yes",
        }
        .to_owned(),
    }
}

pub(in crate::adapters::demo::probe::dto) fn outsiders(source: &OutsidersView) -> OutsidersDto {
    OutsidersDto {
        room: outsider_list(&source.room),
        asking: source.asking.to_vec(),
        room_error: message(&source.room_error),
        space: outsider_list(&source.space),
        banned: outsider_list(&source.banned),
    }
}

fn outsider_list(source: &OutsiderListView) -> OutsiderListDto {
    OutsiderListDto {
        status: names::roster_status(source.status).to_owned(),
        total: source.total,
        has_more: source.has_more,
        pages_landed: source.pages_landed,
        avatars_ready: source.avatars_ready,
        may_decide: source.may_decide,
        rows: source.rows.iter().map(outsider).collect(),
    }
}

fn outsider(source: &OutsiderRow) -> OutsiderDto {
    let person = &source.person;
    OutsiderDto {
        user_id: person.user_id.to_string(),
        name: person.shown(),
        reason: person.reason.clone(),
        by: person.by.shown(),
        by_you: source.by_you,
        offers: source
            .offers
            .iter()
            .map(|decision| names::pending_decision(PendingDecision::from(*decision)).to_owned())
            .collect(),
        pending: names::pending_decision(source.pending).to_owned(),
    }
}

fn access_form(source: &RoomForm) -> AccessFormDto {
    let version = &source.settings.version;
    AccessFormDto {
        policy: names::join_policy(source.access.policy).to_owned(),
        version: version.id.clone(),
        admits_spaces: version.admits_spaces,
        admits_requests: version.admits_requests,
        admits_requests_beside_spaces: version.admits_requests_beside_spaces,
        others_ask: source.access.others_ask,
        busy: source.access.busy,
        spaces: source
            .access
            .spaces
            .iter()
            .map(|space| AdmittedSpaceDto {
                id: space.id.to_string(),
                name: space.name.clone(),
                admitted: space.admitted,
            })
            .collect(),
    }
}

fn address_form(source: &RoomForm) -> AddressFormDto {
    let form = &source.addresses;
    AddressFormDto {
        published: source.settings.addresses.all().count(),
        status: names::addresses_status(form.status).to_owned(),
        rows: form
            .rows
            .iter()
            .map(|row| AddressRowDto {
                alias: row.alias.clone(),
                standing: names::address_standing(row.standing).to_owned(),
                busy: row.busy,
            })
            .collect(),
        busy: form.busy,
        adding: form.adding,
        added: form.added,
        listing: ListingDto {
            listed: form.listing.listed,
            busy: form.listing.busy,
        },
    }
}

fn edited_avatar(source: &EditedAvatar) -> EditedPictureDto {
    let (state, mxc, file) = match source {
        EditedAvatar::Kept { mxc, .. } => ("kept", mxc.clone(), None),
        EditedAvatar::Picked(file) => ("picked", None, Some(file.display().to_string())),
        EditedAvatar::Removed => ("removed", None, None),
    };
    EditedPictureDto {
        state: state.to_owned(),
        mxc,
        file,
        removable: source.is_set(),
    }
}

fn edited_banner(source: &EditedBanner) -> EditedPictureDto {
    let (state, mxc, file) = match source {
        EditedBanner::Kept(shown) => ("kept", shown_banner(shown).mxc, None),
        EditedBanner::Picked(file) => ("picked", None, Some(file.display().to_string())),
        EditedBanner::Removed => ("removed", None, None),
    };
    EditedPictureDto {
        state: state.to_owned(),
        mxc,
        file,
        removable: source.is_set(),
    }
}

fn member_row(source: &RosterRow) -> MemberRowDto {
    match source {
        RosterRow::InvitedHeading => MemberRowDto {
            kind: "invited-heading".to_owned(),
            user_id: None,
            name: None,
            role: None,
            invited: true,
            has_avatar_mxc: false,
        },
        RosterRow::Member(member) => MemberRowDto {
            kind: "member".to_owned(),
            user_id: Some(member.user_id.clone()),
            name: Some(member.name.shown(&member.user_id)),
            role: Some(names::member_role(member.role).to_owned()),
            invited: member.section == RosterSection::Invited,
            has_avatar_mxc: member.avatar_mxc.is_some(),
        },
    }
}

fn space_child(source: &SpaceIndexRow) -> SpaceChildDto {
    let child = &source.child;
    let (kind, children) = match child.kind {
        ChildKind::Room => ("room", None),
        ChildKind::Space { children } => ("space", Some(children)),
    };
    SpaceChildDto {
        id: child.id.to_string(),
        name: child.name.clone(),
        kind: kind.to_owned(),
        children,
        members: child.member_count,
        join_rule: join_rule(&child.join_rule).to_owned(),
        via: child.via.clone(),
        has_avatar_mxc: child.avatar_mxc.is_some(),
        access: names::child_access(source.access).to_owned(),
    }
}

fn join_rule(source: &JoinRule) -> &'static str {
    match source {
        JoinRule::Public => "public",
        JoinRule::Restricted { .. } => "restricted",
        JoinRule::KnockRestricted { .. } => "knock_restricted",
        JoinRule::Knock => "knock",
        JoinRule::Invite => "invite",
        JoinRule::Private => "private",
        JoinRule::Unsupported => "unsupported",
    }
}

pub(super) fn history_visibility(source: HistoryVisibility) -> &'static str {
    match source {
        HistoryVisibility::WorldReadable => "world_readable",
        HistoryVisibility::Shared => "shared",
        HistoryVisibility::Invited => "invited",
        HistoryVisibility::Joined => "joined",
        HistoryVisibility::Unknown => "unknown",
    }
}
