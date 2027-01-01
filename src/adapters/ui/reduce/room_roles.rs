use slint::SharedString;

use super::sheets::invited_row;
use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::{RoleRow, custom_role, role_row_to_dto};
use crate::adapters::ui::fields::MemberRowFields;
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::apply_rows;
use crate::commands::view::{OnlyAdminCheck, RoleMenuTarget, RolesForm, RoomForm};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_roles::GivenRole;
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
    w.set_text(StringProp::RoleMenuUserId, user_id.as_ref());
}
