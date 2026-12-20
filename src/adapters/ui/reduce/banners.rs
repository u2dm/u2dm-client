use std::mem;

use super::SheetAvatar;
use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async};
use crate::adapters::ui::props::{BoolProp, ImageProp, UiProps};
use crate::adapters::ui::session::{ActiveBackend, UiSession, with_session};
use crate::commands::view::{
    AppViewState, BannerShown, BannerView, DirectoryView, RoomBannersView, RoomInfoView,
};
use crate::ports::media::MediaCache;

type Shown<'a> = (Option<&'a str>, &'a BannerShown, bool);

struct BannerTarget {
    has: BoolProp,
    known: BoolProp,
    set: BoolProp,
    busy: BoolProp,
    image: ImageProp,
    slot: AvatarSlot,
    kept: fn(&mut UiSession<ActiveBackend>) -> &mut SheetAvatar,
}

fn sheet_kept(session: &mut UiSession<ActiveBackend>) -> &mut SheetAvatar {
    &mut session.room_info_banner
}

fn space_kept(session: &mut UiSession<ActiveBackend>) -> &mut SheetAvatar {
    &mut session.listed_space_banner
}

const SHEET: BannerTarget = BannerTarget {
    has: BoolProp::RoomInfoHasBanner,
    known: BoolProp::RoomInfoBannerKnown,
    set: BoolProp::RoomInfoBannerSet,
    busy: BoolProp::RoomInfoBannerBusy,
    image: ImageProp::RoomInfoBanner,
    slot: AvatarSlot::RoomInfoBanner,
    kept: sheet_kept,
};

const SPACE: BannerTarget = BannerTarget {
    has: BoolProp::ListedSpaceHasBanner,
    known: BoolProp::ListedSpaceBannerKnown,
    set: BoolProp::ListedSpaceBannerSet,
    busy: BoolProp::ListedSpaceBannerBusy,
    image: ImageProp::ListedSpaceBanner,
    slot: AvatarSlot::ListedSpaceBanner,
    kept: space_kept,
};

fn shown_in<'a>(view: &'a BannerView, room_id: Option<&'a str>) -> Shown<'a> {
    (room_id, view.of(room_id), view.busy_in(room_id))
}

fn sheet_room(room_info: &RoomInfoView) -> Option<&str> {
    room_info.card.as_ref().map(|card| card.id.as_ref())
}

fn listed_space(directory: &DirectoryView) -> Option<&str> {
    Some(directory.listed_space.id.as_str()).filter(|id| !id.is_empty())
}

pub(super) fn apply_room_banners(
    w: &impl UiProps,
    last: Option<&AppViewState>,
    banners: &RoomBannersView,
    room_info: &RoomInfoView,
    directory: &DirectoryView,
    media: &dyn MediaCache,
) {
    apply_banner(
        w,
        last.map(|last| shown_in(&last.room_banners.sheet, sheet_room(&last.room_info))),
        shown_in(&banners.sheet, sheet_room(room_info)),
        &SHEET,
        media,
    );
    apply_banner(
        w,
        last.map(|last| shown_in(&last.room_banners.space, listed_space(&last.directory))),
        shown_in(&banners.space, listed_space(directory)),
        &SPACE,
        media,
    );
}

fn apply_banner(
    w: &impl UiProps,
    last: Option<Shown<'_>>,
    now: Shown<'_>,
    target: &BannerTarget,
    media: &dyn MediaCache,
) {
    if last == Some(now) {
        return;
    }
    let (room_id, shown, busy) = now;
    w.set_bool(target.has, shown.takes_room());
    w.set_bool(target.known, shown.is_known());
    w.set_bool(target.set, shown.is_set());
    w.set_bool(target.busy, busy);
    let next = SheetAvatar {
        room_id: room_id.unwrap_or_default().to_owned(),
        path: shown
            .drawn()
            .and_then(|banner| media.banner_path(&banner.mxc)),
    };
    show_banner(w, &next, shown.takes_room(), target);
}

fn show_banner(w: &impl UiProps, next: &SheetAvatar, takes_room: bool, target: &BannerTarget) {
    let previous = with_session(|session| mem::replace((target.kept)(session), next.clone()));
    if previous == *next {
        return;
    }
    let image = load_avatar_async(next.path.as_deref(), target.slot.clone());
    if image.is_some() || !takes_room || previous.room_id != next.room_id {
        w.set_image(target.image, image);
    }
}
