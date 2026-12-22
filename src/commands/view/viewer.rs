use std::path::PathBuf;

use strum::Display as StrumDisplay;

use crate::domain::media::MediaFailure;
use crate::domain::timeline::MediaPlace;

#[derive(Debug, Clone, Copy, PartialEq, Eq, StrumDisplay)]
pub enum PictureSubject {
    UserAvatar,
    ProfileBanner,
    RoomAvatar,
    RoomBanner,
    SpaceBanner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureRole {
    Avatar,
    Banner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewedPicture {
    pub role: PictureRole,
    pub name: String,
    pub mxc: String,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ViewedItem {
    Locating { event_id: String },
    Message(MediaPlace),
    Picture(ViewedPicture),
}

#[derive(Clone, PartialEq, Eq)]
pub enum ViewerFile {
    Fetching,
    Ready(PathBuf),
    PlaysElsewhere,
    Failed(MediaFailure),
}

#[derive(Clone, PartialEq, Eq)]
pub struct ViewerView {
    pub item: ViewedItem,
    pub file: ViewerFile,
}

impl ViewerView {
    pub const fn place(&self) -> Option<&MediaPlace> {
        match &self.item {
            ViewedItem::Message(place) => Some(place),
            ViewedItem::Locating { .. } | ViewedItem::Picture(_) => None,
        }
    }
}
