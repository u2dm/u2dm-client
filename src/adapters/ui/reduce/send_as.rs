use std::ptr;

use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::dto::saved_profile_to_dto;
use crate::adapters::ui::fields::SavedProfileFields;
use crate::adapters::ui::props::{BoolProp, IntProp, StringProp, UiProps};
use crate::adapters::ui::reconcile::apply_rows;
use crate::commands::view::{SavedProfileRow, SendingProfilesView};
use crate::domain::profile_book::ProfileShelf;

pub(super) fn apply_send_as<B: UiBackend>(
    w: &B::Window,
    last: Option<&SendingProfilesView>,
    view: &SendingProfilesView,
    own_user_id: &str,
    ctx: &UiEventContext<'_, B>,
) {
    if last == Some(view) {
        return;
    }
    let shelf = view.shelf.as_ref();
    w.set_text(
        StringProp::SendAsRoomId,
        view.room_id.as_ref().map_or("", |room_id| room_id.as_ref()),
    );
    w.set_bool(
        BoolProp::SendAsYourself,
        shelf.and_then(ProfileShelf::default_profile).is_none(),
    );
    w.set_bool(
        BoolProp::SendAsOverrides,
        shelf.is_some_and(ProfileShelf::overrides_default),
    );
    let rows = shelf.map(shelved_rows).unwrap_or_default();
    let previous = last
        .filter(|last| last.avatars_landed == view.avatars_landed)
        .and_then(|last| last.shelf.as_ref())
        .map(shelved_rows)
        .unwrap_or_default();
    apply_rows(
        &ctx.models.send_as_profiles,
        &rows,
        &previous,
        ctx.media,
        &|row| B::SavedProfile::from(saved_profile_to_dto(row, own_user_id, ctx.media)),
        &B::SavedProfile::id,
    );
    w.set_int(
        IntProp::SendAsRevision,
        w.get_int(IntProp::SendAsRevision).wrapping_add(1),
    );
}

pub fn shelved_rows(shelf: &ProfileShelf) -> Vec<SavedProfileRow> {
    let chosen = shelf.default_profile();
    shelf
        .profiles()
        .map(|profile| SavedProfileRow {
            by_default: chosen.is_some_and(|chosen| ptr::eq(chosen, profile)),
            busy: false,
            room_only: shelf.room_only(profile),
            profile: profile.clone(),
        })
        .collect()
}
