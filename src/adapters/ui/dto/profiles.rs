use std::path::{Path, PathBuf};

use slint::{Image, SharedString};

use crate::adapters::ui::decode::{AvatarSlot, load_avatar_async, peek_avatar};
use crate::adapters::ui::present::{avatar_initials, profile_color_index};
use crate::commands::view::SavedProfileRow;
use crate::domain::media::AvatarImage;
use crate::domain::member_name::isolated;
use crate::domain::message_profile::ProfileAvatar;
use crate::domain::profile_book::Trigger;
use crate::ports::media::MediaCache;

#[allow(clippy::struct_excessive_bools)]
pub struct SavedProfileDto {
    pub id: SharedString,
    pub name: SharedString,
    pub label: SharedString,
    pub initial: SharedString,
    pub color_index: i32,
    pub avatar: Option<Image>,
    pub has_avatar: bool,
    pub own_avatar: bool,
    pub triggers: Vec<ProfileTriggerDto>,
    pub by_default: bool,
    pub busy: bool,
    pub room_only: bool,
}

pub struct ProfileTriggerDto {
    pub prefix: SharedString,
    pub suffix: SharedString,
    pub keep: bool,
}

pub fn saved_profile_to_dto(
    row: &SavedProfileRow,
    own_user_id: &str,
    media: &dyn MediaCache,
) -> SavedProfileDto {
    let SavedProfileRow {
        profile,
        by_default,
        busy,
        room_only,
    } = row;
    let shown = profile.name.as_deref().unwrap_or(&profile.id);
    let avatar = avatar_path(&profile.avatar, media).and_then(|path| peek_avatar(&path));
    SavedProfileDto {
        id: SharedString::from(profile.id.as_str()),
        name: SharedString::from(profile.name.as_deref().unwrap_or_default()),
        label: SharedString::from(isolated(shown)),
        initial: SharedString::from(avatar_initials(shown)),
        color_index: profile_color_index(own_user_id, &profile.id),
        has_avatar: avatar.is_some(),
        avatar,
        own_avatar: profile.avatar == ProfileAvatar::Member,
        triggers: profile.triggers.iter().map(trigger_to_dto).collect(),
        by_default: *by_default,
        busy: *busy,
        room_only: *room_only,
    }
}

pub fn request_saved_profile_avatar(row: &SavedProfileRow, media: &dyn MediaCache) {
    let path = avatar_path(&row.profile.avatar, media);
    load_avatar_async(
        path.as_deref(),
        AvatarSlot::SavedProfile(row.profile.id.clone()),
    );
}

fn avatar_path(avatar: &ProfileAvatar, media: &dyn MediaCache) -> Option<PathBuf> {
    match avatar {
        ProfileAvatar::Image(AvatarImage::Mxc(mxc)) => media.user_avatar_path(mxc),
        ProfileAvatar::Image(AvatarImage::Encrypted(_))
        | ProfileAvatar::Member
        | ProfileAvatar::Cleared => None,
    }
}

fn trigger_to_dto(trigger: &Trigger) -> ProfileTriggerDto {
    ProfileTriggerDto {
        prefix: SharedString::from(trigger.prefix.as_str()),
        suffix: SharedString::from(trigger.suffix.as_str()),
        keep: trigger.keep,
    }
}

pub fn load_picked_profile_avatar(path: Option<&Path>) -> Option<Image> {
    load_avatar_async(path, AvatarSlot::ProfilePick)
}
