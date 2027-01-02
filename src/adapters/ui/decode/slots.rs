use super::{DISPLAY_MAX_DIMENSION, PROFILE_BANNER_MAX_DIMENSION, active_generation};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TimelineItemKey {
    generation: i32,
    unique_id: String,
}

impl TimelineItemKey {
    pub fn current(unique_id: &str) -> Self {
        Self {
            generation: active_generation(),
            unique_id: unique_id.to_owned(),
        }
    }

    pub fn unique_id(&self) -> &str {
        &self.unique_id
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum MediaSlot {
    Thumbnail(TimelineItemKey),
    PackCell(String),
    CustomEmoji(String),
    Viewer,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Surface {
    Timeline,
    Picker,
}

impl MediaSlot {
    pub(super) fn surface(&self) -> Surface {
        match self {
            Self::Thumbnail(_) | Self::CustomEmoji(_) | Self::Viewer => Surface::Timeline,
            Self::PackCell(_) => Surface::Picker,
        }
    }

    pub(super) fn belongs_to_timeline(&self) -> bool {
        matches!(self, Self::Thumbnail(_) | Self::CustomEmoji(_))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum AvatarSlot {
    Message(TimelineItemKey),
    Reactor {
        item: TimelineItemKey,
        user_id: String,
    },
    Room(String),
    Space(String),
    SpaceChild(String),
    Member(String),
    EditedMember(String),
    Outsider(String),
    Reader(String),
    Mention(String),
    Invitee(String),
    SelectedRoom,
    RoomInfo,
    RoomInfoBanner,
    RoomEditAvatar,
    RoomEditBanner,
    ListedSpaceBanner,
    UserInfo,
    UserInfoBanner,
    Invite,
    Removal,
    RoomPreview,
    Ring,
    CallFace(String),
    User,
    AttachmentPreview {
        pick: u64,
    },
    Pack(String),
    SavedProfile(String),
    ProfilePick,
    ViewerPreview,
}

impl AvatarSlot {
    pub(super) fn belongs_to_timeline(&self) -> bool {
        matches!(self, Self::Message(_) | Self::Reactor { .. })
    }

    pub(super) fn is_attachment_preview(&self) -> bool {
        matches!(self, Self::AttachmentPreview { .. })
    }

    pub(super) fn max_dimension(&self) -> u32 {
        if matches!(self, Self::UserInfoBanner) {
            PROFILE_BANNER_MAX_DIMENSION
        } else {
            DISPLAY_MAX_DIMENSION
        }
    }
}
