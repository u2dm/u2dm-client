use std::sync::Arc;

use crate::app::attachments::upload_failure;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::BannerShown;
use crate::domain::banner::Banner;
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{RoomPicture, RoomSetting, RoomSettings};
use crate::error::{AppError, Result};
use crate::ports::matrix::{RoomBannerPort, RoomEditPort};

#[derive(Clone)]
pub(in crate::app) struct EditPorts {
    pub(in crate::app) settings: Arc<dyn RoomEditPort>,
    pub(in crate::app) banners: Arc<dyn RoomBannerPort>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) enum Detail {
    Name(String),
    Topic(String),
    Avatar(Option<String>),
    Banner(Option<Banner>),
}

impl Detail {
    pub(super) fn in_room(
        setting: RoomSetting,
        settings: &RoomSettings,
        banner: &BannerShown,
    ) -> Option<Self> {
        match setting {
            RoomSetting::Name => Some(Self::Name(settings.name.clone())),
            RoomSetting::Topic => Some(Self::Topic(settings.topic.clone())),
            RoomSetting::Avatar => Some(Self::Avatar(settings.avatar_mxc.clone())),
            RoomSetting::Banner => banner_at_rest(banner),
            RoomSetting::Access
            | RoomSetting::Addresses
            | RoomSetting::History
            | RoomSetting::Encryption
            | RoomSetting::Roles => None,
        }
    }
}

fn banner_at_rest(shown: &BannerShown) -> Option<Detail> {
    match shown {
        BannerShown::None => Some(Detail::Banner(None)),
        BannerShown::Ready(banner) | BannerShown::Failed(banner) => {
            Some(Detail::Banner(Some(banner.clone())))
        }
        BannerShown::Unknown | BannerShown::Loading(_) => None,
    }
}

pub(super) enum PictureEdit {
    Kept,
    Picked(Box<PickedAttachment>),
    Removed,
}

impl PictureEdit {
    pub(super) fn change(&self, picture: RoomPicture) -> Option<Change> {
        match self {
            Self::Kept => None,
            Self::Picked(picked) => Some(Change::SetPicture(picture, picked.clone())),
            Self::Removed => Some(Change::RemovePicture(picture)),
        }
    }
}

pub(super) enum Change {
    Name(String),
    Topic(String),
    SetPicture(RoomPicture, Box<PickedAttachment>),
    RemovePicture(RoomPicture),
}

impl Change {
    pub(super) fn of_text(typed: &str, shown: &str, change: fn(String) -> Self) -> Option<Self> {
        let trimmed = typed.trim();
        (typed != shown && trimmed != shown).then(|| change(trimmed.to_owned()))
    }

    pub(super) const fn setting(&self) -> RoomSetting {
        match self {
            Self::Name(_) => RoomSetting::Name,
            Self::Topic(_) => RoomSetting::Topic,
            Self::SetPicture(picture, _) | Self::RemovePicture(picture) => picture.setting(),
        }
    }

    pub(super) const fn failure(&self, kind: RoomKind) -> UserMessageKind {
        match self {
            Self::Name(_) => UserMessageKind::RoomNameChangeFailed,
            Self::Topic(_) => match kind {
                RoomKind::Room => UserMessageKind::RoomTopicChangeFailed,
                RoomKind::Space => UserMessageKind::SpaceDescriptionChangeFailed,
            },
            Self::SetPicture(RoomPicture::Avatar, _) => UserMessageKind::RoomAvatarChangeFailed,
            Self::RemovePicture(RoomPicture::Avatar) => UserMessageKind::RoomAvatarRemoveFailed,
            Self::SetPicture(RoomPicture::Banner, _) => UserMessageKind::BannerChangeFailed,
            Self::RemovePicture(RoomPicture::Banner) => UserMessageKind::BannerRemoveFailed,
        }
    }

    pub(super) async fn write(self, ports: &EditPorts, room_id: &RoomId) -> Result<Detail> {
        let EditPorts { settings, banners } = ports;
        match self {
            Self::Name(name) => {
                settings.set_name(room_id, &name).await?;
                Ok(Detail::Name(name))
            }
            Self::Topic(topic) => {
                settings.set_topic(room_id, &topic).await?;
                Ok(Detail::Topic(topic))
            }
            Self::SetPicture(RoomPicture::Avatar, picked) => {
                let mxc = settings.set_avatar(room_id, &picked).await?;
                Ok(Detail::Avatar(Some(mxc)))
            }
            Self::RemovePicture(RoomPicture::Avatar) => {
                settings.remove_avatar(room_id).await?;
                Ok(Detail::Avatar(None))
            }
            Self::SetPicture(RoomPicture::Banner, picked) => {
                let banner = banners.set_banner(room_id, &picked).await?;
                Ok(Detail::Banner(Some(banner)))
            }
            Self::RemovePicture(RoomPicture::Banner) => {
                banners.remove_banner(room_id).await?;
                Ok(Detail::Banner(None))
            }
        }
    }
}

const fn too_long(failed: UserMessageKind) -> Option<UserMessageKind> {
    match failed {
        UserMessageKind::RoomTopicChangeFailed => Some(UserMessageKind::RoomTopicTooLong),
        UserMessageKind::SpaceDescriptionChangeFailed => {
            Some(UserMessageKind::SpaceDescriptionTooLong)
        }
        _ => None,
    }
}

pub(super) fn failure_message(
    failed: UserMessageKind,
    error: &AppError,
    room: &str,
) -> UserMessage {
    if matches!(error, AppError::EventRefusedAsTooLarge)
        && let Some(too_long) = too_long(failed)
    {
        return UserMessage::new(too_long);
    }
    upload_failure(error).unwrap_or_else(|| UserMessage::about(failed, &room))
}
