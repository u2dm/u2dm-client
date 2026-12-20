use std::mem;

use super::SheetAvatar;
use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async};
use crate::adapters::ui::props::{BoolProp, ImageProp, UiProps};
use crate::adapters::ui::session::{ActiveBackend, UiSession, with_session};
use crate::commands::view::{AppViewState, BannerShown, RoomBannersView, RoomInfoView};
use crate::domain::room::RoomId;
use crate::ports::media::MediaCache;

fn sheet_banner<'a>(
    banners: &'a RoomBannersView,
    room_info: &'a RoomInfoView,
) -> (Option<&'a RoomId>, &'a BannerShown, bool) {
    let room_id = room_info.card.as_ref().map(|card| &card.id);
    (
        room_id,
        banners.sheet.of(room_id),
        banners.sheet.busy_in(room_id),
    )
}

pub(super) fn apply_room_banners(
    w: &impl UiProps,
    last: Option<&AppViewState>,
    banners: &RoomBannersView,
    room_info: &RoomInfoView,
    media: &dyn MediaCache,
) {
    let (room_id, shown, busy) = sheet_banner(banners, room_info);
    if last.is_some_and(|last| {
        sheet_banner(&last.room_banners, &last.room_info) == (room_id, shown, busy)
    }) {
        return;
    }
    w.set_bool(BoolProp::RoomInfoHasBanner, shown.takes_room());
    w.set_bool(BoolProp::RoomInfoBannerKnown, shown.is_known());
    w.set_bool(BoolProp::RoomInfoBannerSet, shown.is_set());
    w.set_bool(BoolProp::RoomInfoBannerBusy, busy);
    let next = SheetAvatar {
        room_id: room_id.map(ToString::to_string).unwrap_or_default(),
        path: shown
            .drawn()
            .and_then(|banner| media.banner_path(&banner.mxc)),
    };
    show_banner(
        w,
        &next,
        shown.takes_room(),
        |session| &mut session.room_info_banner,
        AvatarSlot::RoomInfoBanner,
        ImageProp::RoomInfoBanner,
    );
}

fn show_banner(
    w: &impl UiProps,
    next: &SheetAvatar,
    takes_room: bool,
    shown: impl FnOnce(&mut UiSession<ActiveBackend>) -> &mut SheetAvatar,
    slot: AvatarSlot,
    prop: ImageProp,
) {
    let previous = with_session(|session| mem::replace(shown(session), next.clone()));
    if previous == *next {
        return;
    }
    let image = load_avatar_async(next.path.as_deref(), slot);
    if image.is_some() || !takes_room || previous.room_id != next.room_id {
        w.set_image(prop, image);
    }
}
