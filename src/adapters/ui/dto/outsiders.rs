use std::path::PathBuf;

use slint::{Image, SharedString};

use super::people::bare_name;
use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async, peek_avatar};
use crate::adapters::ui::present::{avatar_color_index, name_initials};
use crate::commands::view::{OutsiderRow, PendingDecision};
use crate::domain::outsiders::Outsider;
use crate::ports::media::MediaCache;

pub struct OutsiderDto {
    pub user_id: SharedString,
    pub name: SharedString,
    pub initial: SharedString,
    pub color_index: i32,
    pub reason: SharedString,
    pub by: SharedString,
    pub first: PendingDecision,
    pub second: PendingDecision,
    pub pending: PendingDecision,
    pub has_avatar: bool,
    pub avatar: Option<Image>,
}

pub fn outsider_to_dto(row: &OutsiderRow, media: &dyn MediaCache) -> OutsiderDto {
    let Outsider {
        user_id,
        name,
        by,
        reason,
        ..
    } = row.person.as_ref();
    let avatar = avatar_path(&row.person, media)
        .as_deref()
        .and_then(peek_avatar);
    let mut offers = row.offers.iter().copied().map(PendingDecision::from);
    OutsiderDto {
        user_id: SharedString::from(user_id.as_ref()),
        name: bare_name(name),
        initial: SharedString::from(name_initials(name, user_id)),
        color_index: avatar_color_index(user_id),
        reason: SharedString::from(reason.as_deref().unwrap_or_default()),
        by: if row.by_you {
            SharedString::default()
        } else {
            SharedString::from(by.shown())
        },
        first: offers.next().unwrap_or_default(),
        second: offers.next().unwrap_or_default(),
        pending: row.pending,
        has_avatar: avatar.is_some(),
        avatar,
    }
}

pub fn request_outsider_avatar(row: &OutsiderRow, media: &dyn MediaCache) {
    load_avatar_async(
        avatar_path(&row.person, media).as_deref(),
        AvatarSlot::Outsider(row.person.user_id.to_string()),
    );
}

fn avatar_path(person: &Outsider, media: &dyn MediaCache) -> Option<PathBuf> {
    media.user_avatar_path(person.avatar_mxc.as_deref()?)
}
