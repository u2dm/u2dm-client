use crate::domain::media::AvatarImage;
use crate::domain::message_profile::{ProfileAvatar, fits_profile_field};
use crate::util::random_hex;

const PROFILE_ID_BYTES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub prefix: String,
    pub suffix: String,
    pub keep: bool,
}

impl Trigger {
    pub fn new(prefix: &str, suffix: &str, keep: bool) -> Option<Self> {
        (!prefix.is_empty() || !suffix.is_empty()).then(|| Self {
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
            keep,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedProfile {
    pub id: String,
    pub name: Option<String>,
    pub avatar: ProfileAvatar,
    pub triggers: Vec<Trigger>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DefaultProfile {
    #[default]
    Inherit,
    Nobody,
    Profile(String),
}

impl DefaultProfile {
    pub fn is(&self, id: &str) -> bool {
        matches!(self, Self::Profile(default) if default == id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileBook {
    pub default: DefaultProfile,
    pub profiles: Vec<SavedProfile>,
}

impl ProfileBook {
    pub fn profile(&self, id: &str) -> Option<&SavedProfile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarChoice {
    Keep,
    Picked,
    Remove,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ProfileEdit {
    pub id: Option<String>,
    pub name: String,
    pub avatar: AvatarChoice,
    pub triggers: Vec<Trigger>,
    pub by_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileRefusal {
    NameMissing,
    NameTooLong,
}

impl ProfileEdit {
    pub fn refusal(&self) -> Option<ProfileRefusal> {
        if self.name.trim().is_empty() {
            return Some(ProfileRefusal::NameMissing);
        }
        (!fits_profile_field(&self.name)).then_some(ProfileRefusal::NameTooLong)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvatarWrite {
    Keep,
    Set(String),
    Remove,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ProfileWrite {
    pub id: String,
    pub name: String,
    pub avatar: AvatarWrite,
    pub triggers: Vec<Trigger>,
    pub by_default: bool,
}

impl ProfileWrite {
    pub fn shows_in(&self, book: &ProfileBook) -> bool {
        let Some(profile) = book.profile(&self.id) else {
            return false;
        };
        let avatar_shown = match &self.avatar {
            AvatarWrite::Keep => true,
            AvatarWrite::Set(mxc) => {
                profile.avatar == ProfileAvatar::Image(AvatarImage::Mxc(mxc.clone()))
            }
            AvatarWrite::Remove => profile.avatar == ProfileAvatar::Member,
        };
        avatar_shown
            && profile.name.as_deref() == Some(self.name.as_str())
            && profile.triggers == self.triggers
            && book.default.is(&self.id) == self.by_default
    }

    pub fn applied_to(&self, book: &mut ProfileBook) {
        let avatar = match (&self.avatar, book.profile(&self.id)) {
            (AvatarWrite::Set(mxc), _) => ProfileAvatar::Image(AvatarImage::Mxc(mxc.clone())),
            (AvatarWrite::Keep, Some(kept)) => kept.avatar.clone(),
            (AvatarWrite::Keep | AvatarWrite::Remove, _) => ProfileAvatar::Member,
        };
        let written = SavedProfile {
            id: self.id.clone(),
            name: Some(self.name.clone()),
            avatar,
            triggers: self.triggers.clone(),
        };
        match book
            .profiles
            .iter_mut()
            .find(|profile| profile.id == self.id)
        {
            Some(profile) => *profile = written,
            None => book.profiles.push(written),
        }
        if self.by_default {
            book.default = DefaultProfile::Profile(self.id.clone());
        } else if book.default.is(&self.id) {
            book.default = DefaultProfile::Inherit;
        }
    }
}

pub fn new_profile_id() -> String {
    random_hex(PROFILE_ID_BYTES)
}

