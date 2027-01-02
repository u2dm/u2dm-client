use slint::VecModel;

use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::outsider_to_dto;
use crate::adapters::ui::fields::OutsiderFields;
use crate::adapters::ui::props::{BoolProp, IntProp, MessageProp, UiProps};
use crate::adapters::ui::reconcile::apply_rows;
use crate::commands::view::{OutsiderListView, OutsidersView};
use crate::util::saturating_i32;

fn show_rows<B: UiBackend>(
    model: &VecModel<B::Outsider>,
    shown: Option<&OutsiderListView>,
    list: &OutsiderListView,
    ctx: &UiEventContext<'_, B>,
) {
    let previous = shown
        .filter(|shown| shown.avatars_ready == list.avatars_ready)
        .map_or(&[] as &[_], |shown| shown.rows.as_ref());
    apply_rows(
        model,
        list.rows.as_ref(),
        previous,
        ctx.media,
        &|row| B::Outsider::from(outsider_to_dto(row, ctx.media)),
        &B::Outsider::user_id,
    );
}

pub(super) fn apply_outsiders<B: UiBackend>(
    w: &B::Window,
    last: Option<&OutsidersView>,
    outsiders: &OutsidersView,
    ctx: &UiEventContext<'_, B>,
) {
    let OutsidersView {
        room,
        asking,
        room_error,
        space,
        banned,
    } = outsiders;
    if last.is_none_or(|last| last.room != *room) {
        w.set_int(
            IntProp::OutsidersRoomRequestCount,
            saturating_i32(room.total),
        );
        w.set_int(IntProp::OutsidersRoomLanded, room.pages_landed);
        show_rows::<B>(
            &ctx.models.room_requests,
            last.map(|last| &last.room),
            room,
            ctx,
        );
    }
    if last.is_none_or(|last| last.asking != *asking) {
        w.apply_asking(asking);
    }
    if last.is_none_or(|last| last.room_error != *room_error) {
        w.set_message(MessageProp::OutsidersRoomError, room_error);
    }
    if last.is_none_or(|last| last.space != *space) {
        w.set_int(
            IntProp::OutsidersSpaceRequestCount,
            saturating_i32(space.total),
        );
        w.set_bool(BoolProp::OutsidersSpaceHaveMore, space.has_more);
        w.set_int(IntProp::OutsidersSpaceLanded, space.pages_landed);
        show_rows::<B>(
            &ctx.models.space_requests,
            last.map(|last| &last.space),
            space,
            ctx,
        );
    }
    if last.is_none_or(|last| last.banned != *banned) {
        w.set_outsiders_banned_status(banned.status);
        w.set_int(IntProp::OutsidersBannedCount, saturating_i32(banned.total));
        w.set_bool(BoolProp::OutsidersBannedHaveMore, banned.has_more);
        w.set_int(IntProp::OutsidersBannedLanded, banned.pages_landed);
        w.set_bool(BoolProp::OutsidersMayUnban, banned.may_decide);
        show_rows::<B>(
            &ctx.models.banned_people,
            last.map(|last| &last.banned),
            banned,
            ctx,
        );
    }
}
