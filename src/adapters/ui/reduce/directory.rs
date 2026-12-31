use std::sync::Arc;

use slint::SharedString;

use super::{publish_selected_room_row, refresh_selected_room_avatar};
use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::{space_child_to_dto, space_to_dto};
use crate::adapters::ui::fields::{SpaceChildFields, SpaceFields};
use crate::adapters::ui::present::avatar_color_index;
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::{RoomListing, apply_rooms, apply_rows, rows_to_redo};
use crate::adapters::ui::rows::row_index;
use crate::adapters::ui::tray::refresh_tray;
use crate::commands::view::{
    DirectoryView, OtherLevels, RoomMenuTarget, SpaceHeading, SpaceIndexView,
};
use crate::util::saturating_i32;

pub(super) fn apply_room_menu(w: &impl UiProps, menu: Option<&RoomMenuTarget>) {
    let Some(menu) = menu else {
        w.set_string(StringProp::RoomMenuRoomId, SharedString::default());
        return;
    };
    w.set_text(StringProp::RoomMenuName, &menu.name);
    w.set_bool(BoolProp::RoomMenuUnread, menu.unread);
    w.set_room_menu_notify(menu.notify);
    w.set_bool(BoolProp::RoomMenuNotifyBusy, menu.notify_busy);
    w.set_bool(BoolProp::RoomMenuLeaving, menu.leaving);
    w.set_bool(BoolProp::RoomMenuMayInvite, menu.may_invite);
    w.set_bool(BoolProp::RoomMenuMayEdit, menu.may_edit);
    w.set_bool(BoolProp::RoomMenuIsSpace, menu.is_space);
    w.set_bool(BoolProp::RoomMenuMayAddChildren, menu.may_add_children);
    w.set_bool(BoolProp::RoomMenuHasCall, menu.has_call);
    w.set_text(StringProp::RoomMenuRoomId, menu.room_id.as_ref());
}

fn publish_heading_rows(w: &impl UiProps, listing: RoomListing<'_>) {
    let headings = listing.heading_rows();
    w.set_int(IntProp::RoomsHeadingRow, row_index(headings.rooms));
    w.set_int(IntProp::SpacesHeadingRow, row_index(headings.spaces));
}

pub(super) fn apply_directory<B: UiBackend>(
    w: &B::Window,
    last: Option<&DirectoryView>,
    directory: &DirectoryView,
    ctx: &UiEventContext<'_, B>,
) {
    let DirectoryView {
        rooms,
        invites,
        invites_section,
        removals,
        space_rows,
        spaces,
        scope,
        space_id,
        listed_space,
        other_levels,
        direct_flags,
        invites_pending,
        attention,
    } = directory;

    if last.is_some_and(|l| !l.lists_level_of(directory)) {
        B::start_room_list_over(w, ctx.models);
    }
    if last.is_none_or(|l| {
        !Arc::ptr_eq(&l.rooms, rooms)
            || !Arc::ptr_eq(&l.invites, invites)
            || l.invites_section != *invites_section
            || !Arc::ptr_eq(&l.removals, removals)
            || l.space_rows != *space_rows
            || l.scope != *scope
    }) {
        apply_rooms::<B>(
            &ctx.models.rooms,
            RoomListing::of(directory),
            last.map_or_else(RoomListing::default, RoomListing::of),
            ctx.media,
        );
        refresh_selected_room_avatar(w, ctx.media);
        publish_selected_room_row(w, RoomListing::of(directory));
        publish_heading_rows(w, RoomListing::of(directory));
    }
    if last.is_none_or(|l| !Arc::ptr_eq(&l.spaces, spaces)) {
        apply_rows(
            &ctx.models.spaces,
            spaces.as_ref(),
            &[],
            ctx.media,
            &|space| space_to_dto(space, ctx.media).into(),
            &|entry| entry.id(),
        );
    }
    if last.is_none_or(|l| l.scope != *scope) {
        w.set_room_scope(*scope);
    }
    if last.is_none_or(|l| l.space_id != *space_id) {
        w.set_text(StringProp::SelectedSpaceId, space_id);
    }
    if last.is_none_or(|l| l.listed_space != *listed_space) {
        apply_listed_space(w, listed_space);
    }
    if last.is_none_or(|l| l.other_levels != *other_levels) {
        apply_other_levels(w, other_levels);
    }
    if last.is_none_or(|l| l.direct_flags != *direct_flags) {
        w.set_bool(BoolProp::DirectAlert, direct_flags.alert);
        w.set_bool(BoolProp::DirectMention, direct_flags.mention);
        w.set_bool(BoolProp::DirectHint, direct_flags.hint);
    }
    if last.is_none_or(|l| l.invites_pending != *invites_pending) {
        w.set_bool(BoolProp::InvitesPending, *invites_pending);
    }
    if last.is_none_or(|l| l.attention != *attention) {
        w.set_int(IntProp::Attention, saturating_i32(*attention));
        refresh_tray(w);
    }
}

fn apply_listed_space(w: &impl UiProps, listed_space: &SpaceHeading) {
    w.set_text(StringProp::ListedSpaceName, &listed_space.name);
    w.set_int(
        IntProp::ListedSpaceMembers,
        saturating_i32(listed_space.member_count),
    );
    w.set_text(StringProp::ListedSpaceId, &listed_space.id);
    w.set_bool(BoolProp::ListedSpaceMayInvite, listed_space.may_invite);
    w.set_bool(
        BoolProp::ListedSpaceMayAddChildren,
        listed_space.may_add_children,
    );
    w.set_bool(
        BoolProp::ListedSpaceMayChangeBanner,
        listed_space.may_change_banner,
    );
    w.set_int(
        IntProp::ListedSpaceColorIndex,
        avatar_color_index(&listed_space.id),
    );
    w.set_int(
        IntProp::ListedSpaceDepth,
        saturating_i32(listed_space.depth),
    );
    w.set_text(
        StringProp::ListedSpaceParent,
        listed_space.parent.as_deref().unwrap_or_default(),
    );
}

fn apply_other_levels(w: &impl UiProps, other_levels: &OtherLevels) {
    let OtherLevels {
        behind,
        unread_room,
    } = other_levels;
    w.set_bool(BoolProp::BehindAlert, behind.alert);
    w.set_bool(BoolProp::BehindMention, behind.mention);
    w.set_bool(BoolProp::BehindHint, behind.hint);
    let (id, name) = unread_room
        .as_ref()
        .map_or(("", ""), |room| (room.id.as_ref(), room.name.as_str()));
    w.set_text(StringProp::OtherLevelRoomId, id);
    w.set_text(StringProp::OtherLevelRoomName, name);
}

pub(super) fn apply_space_index<B: UiBackend>(
    w: &B::Window,
    last: Option<&SpaceIndexView>,
    space_index: &SpaceIndexView,
    ctx: &UiEventContext<'_, B>,
) {
    let SpaceIndexView {
        status,
        space_id,
        space_name,
        parent,
        rows,
        avatars_ready,
        pages_landed,
    } = space_index;

    if last.is_none_or(|l| l.status != *status) {
        w.set_space_index_status(*status);
    }
    if last.is_none_or(|l| l.space_id != *space_id) {
        w.set_text(StringProp::SpaceIndexSpaceId, space_id);
    }
    if last.is_none_or(|l| l.space_name != *space_name) {
        w.set_text(StringProp::SpaceIndexName, space_name);
    }
    if last.is_none_or(|l| l.parent != *parent) {
        w.set_text(
            StringProp::SpaceIndexParent,
            parent.as_deref().unwrap_or_default(),
        );
    }
    if last.is_none_or(|l| l.pages_landed != *pages_landed) {
        w.set_int(IntProp::SpaceIndexPagesLanded, *pages_landed);
    }
    let shown = last.map(|l| (&l.rows, l.avatars_ready));
    if let Some(previous) = rows_to_redo(shown, rows, *avatars_ready) {
        apply_rows(
            &ctx.models.space_children,
            rows.as_ref(),
            previous,
            ctx.media,
            &|row| space_child_to_dto(row, ctx.media).into(),
            &|entry| entry.id(),
        );
    }
}
