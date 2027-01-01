use slint::SharedString;

use super::sheets::invited_row;
use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::{RoleRow, custom_role, permission_to_dto, role_row_to_dto};
use crate::adapters::ui::fields::{MemberRowFields, PermissionFields};
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::{apply_reconcile, apply_rows};
use crate::adapters::ui::schema::{define_ui_names, permissions};
use crate::commands::view::{OnlyAdminCheck, PermissionRow, RoleMenuTarget, RolesForm, RoomForm};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_permissions::{Permission, PermissionGroups};
use crate::domain::room_roles::{GivenRole, PowerLevel};
use crate::util::saturating_i32;

fn role_rows(form: &RolesForm) -> Vec<RoleRow<'_>> {
    form.members
        .rows
        .iter()
        .map(|row| RoleRow::of(row, &form.roles))
        .collect()
}

pub(super) fn show_roles<B: UiBackend>(
    w: &B::Window,
    shown: Option<&RoomForm>,
    form: &RoomForm,
    ctx: &UiEventContext<'_, B>,
) {
    let RolesForm { roles, members } = &form.roles;
    w.set_bool(
        BoolProp::RoomEditMayChangeRoles,
        roles.present.may_change_roles(),
    );
    w.set_int(
        IntProp::RoomEditRoleHolders,
        saturating_i32(roles.present.holders().count()),
    );
    w.set_room_edit_members_status(members.status);
    w.set_bool(BoolProp::RoomEditMembersHaveMore, members.has_more);
    w.set_int(IntProp::RoomEditMembersLanded, members.pages_landed);
    w.set_int(IntProp::RoomEditInvitedRow, invited_row(&members.rows));
    let previous = shown
        .map(|shown| &shown.roles)
        .filter(|shown| shown.members.avatars_ready == members.avatars_ready)
        .map(role_rows)
        .unwrap_or_default();
    apply_rows(
        &ctx.models.edited_members,
        &role_rows(&form.roles),
        &previous,
        ctx.media,
        &|row| B::MemberRow::from(role_row_to_dto(row, ctx.media)),
        &B::MemberRow::user_id,
    );
}

permissions!(define_ui_names Permission;);

fn permission_rows(form: &RoomForm) -> Vec<PermissionRow> {
    form.roles.roles.permissions(form.kind)
}

pub(super) fn show_permissions<B: UiBackend>(
    w: &B::Window,
    shown: Option<&RoomForm>,
    form: &RoomForm,
    ctx: &UiEventContext<'_, B>,
) {
    let groups = PermissionGroups::of(form.kind);
    w.set_int(
        IntProp::RoomEditMessagePermissions,
        saturating_i32(groups.messages.len()),
    );
    w.set_int(
        IntProp::RoomEditMemberPermissions,
        saturating_i32(groups.members.len()),
    );
    w.set_int(
        IntProp::RoomEditRolesToRequire,
        saturating_i32(form.roles.roles.present.roles_to_require().count()),
    );
    apply_reconcile(
        &ctx.models.permissions,
        &permission_rows(form),
        &shown.map(permission_rows).unwrap_or_default(),
        &|row| row.permission.ui_name(),
        &|row| B::Permission::from(permission_to_dto(row)),
        &B::Permission::permission,
    );
}

pub(super) fn apply_role_menu(w: &impl UiProps, menu: Option<&RoleMenuTarget>) {
    let Some(menu) = menu else {
        w.set_string(StringProp::RoleMenuUserId, SharedString::default());
        return;
    };
    let RoleMenuTarget {
        room_id,
        kind,
        user_id,
        name,
        roles,
        only_admin,
    } = menu;
    let level = roles.level_of(user_id);
    w.set_text(StringProp::RoleMenuRoomId, room_id.as_ref());
    w.set_text(StringProp::RoleMenuName, name);
    w.set_role_menu_role(level.role());
    w.set_string(StringProp::RoleMenuCustom, custom_role(level));
    w.set_bool(BoolProp::RoleMenuIsSelf, *user_id == roles.own);
    w.set_bool(BoolProp::RoleMenuIsSpace, *kind == RoomKind::Space);
    for (prop, role) in [
        (BoolProp::RoleMenuOffersAdmin, GivenRole::Admin),
        (BoolProp::RoleMenuOffersModerator, GivenRole::Moderator),
    ] {
        w.set_bool(prop, roles.offers(user_id, role));
    }
    w.set_bool(
        BoolProp::RoleMenuAdminLasts,
        !roles.may_take_back(GivenRole::Admin),
    );
    w.set_bool(
        BoolProp::RoleMenuModeratorLasts,
        !roles.may_take_back(GivenRole::Moderator),
    );
    w.set_bool(
        BoolProp::RoleMenuCheckingAdmins,
        *only_admin == OnlyAdminCheck::Checking,
    );
    w.set_bool(
        BoolProp::RoleMenuOnlyAdmin,
        *only_admin == OnlyAdminCheck::OnlyAdmin,
    );
    let managing = GivenRole::ALL
        .into_iter()
        .filter(|role| roles.lets_manage(PowerLevel::from(*role)));
    w.set_int(
        IntProp::RoleMenuManagingRoles,
        saturating_i32(managing.count()),
    );
    w.set_text(StringProp::RoleMenuUserId, user_id.as_ref());
}
