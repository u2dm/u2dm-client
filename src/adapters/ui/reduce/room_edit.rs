use std::path::PathBuf;
use std::sync::Arc;

use slint::SharedString;

use super::SheetAvatar;
use super::room_access::{show_access, show_addresses};
use super::room_privacy::show_privacy;
use super::room_roles::{show_permissions, show_roles};
use super::room_version::show_version;
use super::sheets::show_sheet_picture;
use crate::adapters::ui::backend::{UiBackend, UiEventContext};
use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async};
use crate::adapters::ui::dto::room_or_space_avatar;
use crate::adapters::ui::present::{avatar_color_index, avatar_initials};
use crate::adapters::ui::props::{BoolProp, ImageProp, IntProp, MessageProp, StringProp, UiProps};
use crate::adapters::ui::session::with_session;
use crate::commands::view::{AppViewState, DirectoryView, EditedAvatar, EditedBanner, RoomForm};
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{RoomPicture, RoomSetting};
use crate::ports::media::MediaCache;

struct ShownPicture {
    wanted: bool,
    path: Option<PathBuf>,
}

pub(super) fn apply_room_edit<B: UiBackend>(
    w: &B::Window,
    last: Option<&AppViewState>,
    form: Option<&RoomForm>,
    directory: &DirectoryView,
    ctx: &UiEventContext<'_, B>,
) {
    let Some(form) = form else {
        if last.is_none_or(|last| last.room_edit.is_some()) {
            forget_form(w);
            ctx.models.admitted_spaces.set_vec(Vec::new());
            ctx.models.room_addresses.set_vec(Vec::new());
            ctx.models.edited_members.set_vec(Vec::new());
            ctx.models.permissions.set_vec(Vec::new());
        }
        return;
    };
    let shown = last.and_then(|last| last.room_edit.as_ref());
    let lists_moved = last.is_none_or(|last| {
        !Arc::ptr_eq(&last.directory.rooms, &directory.rooms)
            || !Arc::ptr_eq(&last.directory.spaces, &directory.spaces)
    });
    if shown == Some(form) && !lists_moved {
        return;
    }
    show_pictures(w, form, ctx.media);
    if shown != Some(form) {
        show_access::<B>(w, shown, form, ctx);
        show_addresses::<B>(w, shown, form, ctx);
        show_privacy(w, form);
        show_version(w, form);
        show_roles::<B>(w, shown, form, ctx);
        show_permissions::<B>(w, shown, form, ctx);
        show_form(w, form);
    }
}

fn forget_form(w: &impl UiProps) {
    w.set_string(StringProp::RoomEditRoomId, SharedString::default());
    with_session(|session| {
        session.room_edit_avatar = SheetAvatar::default();
        session.room_edit_banner = SheetAvatar::default();
    });
    for (slot, prop) in [
        (AvatarSlot::RoomEditAvatar, ImageProp::RoomEditAvatar),
        (AvatarSlot::RoomEditBanner, ImageProp::RoomEditBanner),
    ] {
        load_avatar_async(None, slot);
        w.forget_image(prop);
    }
}

fn show_form(w: &impl UiProps, form: &RoomForm) {
    let powers = &form.settings.powers;
    w.set_int(IntProp::RoomEditForm, form.serial);
    w.set_bool(BoolProp::RoomEditIsSpace, form.kind == RoomKind::Space);
    w.set_text(StringProp::RoomEditName, &form.settings.name);
    w.set_text(StringProp::RoomEditTopic, &form.settings.topic);
    w.set_text(
        StringProp::RoomEditInitial,
        avatar_initials(&form.shown_name),
    );
    w.set_int(
        IntProp::RoomEditColorIndex,
        avatar_color_index(form.room_id.as_ref()),
    );
    w.set_bool(
        BoolProp::RoomEditMayChangeName,
        powers.allow(RoomSetting::Name),
    );
    w.set_bool(
        BoolProp::RoomEditMayChangeTopic,
        powers.allow(RoomSetting::Topic),
    );
    w.set_bool(
        BoolProp::RoomEditMayChangeAvatar,
        powers.allow(RoomSetting::Avatar),
    );
    w.set_bool(
        BoolProp::RoomEditMayChangeBanner,
        powers.allow(RoomSetting::Banner),
    );
    w.set_bool(BoolProp::RoomEditAvatarSet, form.avatar.is_set());
    w.set_bool(BoolProp::RoomEditAvatarEdited, form.avatar.is_edited());
    w.set_bool(BoolProp::RoomEditHasBanner, form.banner.takes_room());
    w.set_bool(BoolProp::RoomEditBannerSet, form.banner.is_set());
    w.set_bool(BoolProp::RoomEditBannerEdited, form.banner.is_edited());
    w.set_bool(
        BoolProp::RoomEditPickingAvatar,
        form.picking == Some(RoomPicture::Avatar),
    );
    w.set_bool(
        BoolProp::RoomEditPickingBanner,
        form.picking == Some(RoomPicture::Banner),
    );
    w.set_bool(BoolProp::RoomEditSaving, form.saving);
    w.apply_room_edit_errors(&form.errors);
    w.set_room_edit_page(form.page);
    w.set_message(MessageProp::RoomEditPageError, &form.page_error);
    w.set_text(StringProp::RoomEditRoomId, form.room_id.as_ref());
}

fn show_pictures(w: &impl UiProps, form: &RoomForm, media: &dyn MediaCache) {
    let avatar = shown_avatar(&form.avatar, form.kind, media);
    show_sheet_picture(
        w,
        &SheetAvatar {
            owner: form.room_id.to_string(),
            path: avatar.path,
        },
        avatar.wanted,
        |session| &mut session.room_edit_avatar,
        AvatarSlot::RoomEditAvatar,
        ImageProp::RoomEditAvatar,
    );
    let banner = shown_banner(&form.banner, media);
    show_sheet_picture(
        w,
        &SheetAvatar {
            owner: form.room_id.to_string(),
            path: banner.path,
        },
        banner.wanted,
        |session| &mut session.room_edit_banner,
        AvatarSlot::RoomEditBanner,
        ImageProp::RoomEditBanner,
    );
}

fn shown_avatar(avatar: &EditedAvatar, kind: RoomKind, media: &dyn MediaCache) -> ShownPicture {
    match avatar {
        EditedAvatar::Kept { mxc, .. } => ShownPicture {
            wanted: mxc.is_some(),
            path: room_or_space_avatar(mxc.as_deref(), kind == RoomKind::Space, media),
        },
        EditedAvatar::Picked(path) => ShownPicture {
            wanted: true,
            path: Some(path.clone()),
        },
        EditedAvatar::Removed => ShownPicture {
            wanted: false,
            path: None,
        },
    }
}

fn shown_banner(banner: &EditedBanner, media: &dyn MediaCache) -> ShownPicture {
    ShownPicture {
        wanted: banner.takes_room(),
        path: match banner {
            EditedBanner::Kept(shown) => shown
                .drawn()
                .and_then(|banner| media.banner_path(&banner.mxc)),
            EditedBanner::Picked(path) => Some(path.clone()),
            EditedBanner::Removed => None,
        },
    }
}
