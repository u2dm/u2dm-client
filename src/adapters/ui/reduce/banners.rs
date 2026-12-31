use std::mem;
use std::path::PathBuf;

use super::SheetAvatar;
use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async};
use crate::adapters::ui::props::{BoolProp, ImageProp, UiProps};
use crate::adapters::ui::session::{ActiveBackend, UiSession, with_session};
use crate::commands::view::{
    AppViewState, BannerShown, BannerView, DirectoryView, RoomBannersView, RoomInfoView,
    UserInfoView,
};
use crate::ports::media::MediaCache;

type Shown<'a> = (Option<&'a str>, &'a BannerShown, bool);

struct ChipProps {
    known: BoolProp,
    set: BoolProp,
    busy: BoolProp,
}

struct BannerTarget {
    has: BoolProp,
    chip: Option<ChipProps>,
    image: ImageProp,
    slot: AvatarSlot,
    kept: fn(&mut UiSession<ActiveBackend>) -> &mut SheetAvatar,
    path: fn(&dyn MediaCache, &str) -> Option<PathBuf>,
}

fn sheet_kept(session: &mut UiSession<ActiveBackend>) -> &mut SheetAvatar {
    &mut session.room_info_banner
}

fn space_kept(session: &mut UiSession<ActiveBackend>) -> &mut SheetAvatar {
    &mut session.listed_space_banner
}

fn profile_kept(session: &mut UiSession<ActiveBackend>) -> &mut SheetAvatar {
    &mut session.user_info_banner
}

fn room_banner_path(media: &dyn MediaCache, mxc: &str) -> Option<PathBuf> {
    media.banner_path(mxc)
}

fn profile_banner_path(media: &dyn MediaCache, mxc: &str) -> Option<PathBuf> {
    media.profile_banner_path(mxc)
}

const SHEET: BannerTarget = BannerTarget {
    has: BoolProp::RoomInfoHasBanner,
    chip: None,
    image: ImageProp::RoomInfoBanner,
    slot: AvatarSlot::RoomInfoBanner,
    kept: sheet_kept,
    path: room_banner_path,
};

const SPACE: BannerTarget = BannerTarget {
    has: BoolProp::ListedSpaceHasBanner,
    chip: Some(ChipProps {
        known: BoolProp::ListedSpaceBannerKnown,
        set: BoolProp::ListedSpaceBannerSet,
        busy: BoolProp::ListedSpaceBannerBusy,
    }),
    image: ImageProp::ListedSpaceBanner,
    slot: AvatarSlot::ListedSpaceBanner,
    kept: space_kept,
    path: room_banner_path,
};

const PROFILE: BannerTarget = BannerTarget {
    has: BoolProp::UserInfoHasBanner,
    chip: Some(ChipProps {
        known: BoolProp::UserInfoBannerKnown,
        set: BoolProp::UserInfoBannerSet,
        busy: BoolProp::UserInfoBannerBusy,
    }),
    image: ImageProp::UserInfoBanner,
    slot: AvatarSlot::UserInfoBanner,
    kept: profile_kept,
    path: profile_banner_path,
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

fn profile_shown(user_info: &UserInfoView) -> Shown<'_> {
    let user_id = user_info
        .card
        .as_ref()
        .map(|card| card.profile.user_id.as_ref());
    (user_id, &user_info.banner, user_info.banner_busy)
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

pub(super) fn apply_profile_banner(
    w: &impl UiProps,
    last: Option<&UserInfoView>,
    user_info: &UserInfoView,
    media: &dyn MediaCache,
) {
    apply_banner(
        w,
        last.map(profile_shown),
        profile_shown(user_info),
        &PROFILE,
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
    let (owner, shown, busy) = now;
    w.set_bool(target.has, shown.takes_room());
    if let Some(ChipProps {
        known,
        set,
        busy: writing,
    }) = target.chip
    {
        w.set_bool(known, shown.is_known());
        w.set_bool(set, shown.is_set());
        w.set_bool(writing, busy);
    }
    let next = SheetAvatar {
        owner: owner.unwrap_or_default().to_owned(),
        path: shown
            .drawn()
            .and_then(|banner| (target.path)(media, &banner.mxc)),
    };
    show_banner(w, &next, shown.takes_room(), target);
}

fn show_banner(w: &impl UiProps, next: &SheetAvatar, takes_room: bool, target: &BannerTarget) {
    let previous = with_session(|session| mem::replace((target.kept)(session), next.clone()));
    if previous == *next {
        return;
    }
    let image = load_avatar_async(next.path.as_deref(), target.slot.clone());
    if image.is_some() || !takes_room || previous.owner != next.owner {
        w.set_image(target.image, image);
    }
}
