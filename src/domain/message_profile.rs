use crate::domain::media::AvatarImage;

pub const PROFILE_FIELD_MAX_BYTES: usize = 255;

const NUL: char = '\0';

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProfileAvatar {
    Member,
    Cleared,
    Image(AvatarImage),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageProfile {
    pub id: String,
    pub name: Option<String>,
    pub avatar: ProfileAvatar,
    pub fallback: bool,
}

impl MessageProfile {
    pub fn new(
        id: &str,
        name: Option<&str>,
        avatar: ProfileAvatar,
        fallback: bool,
    ) -> Option<Self> {
        if id.is_empty()
            || !fits_profile_field(id)
            || name.is_some_and(|name| !fits_profile_field(name))
        {
            return None;
        }
        Some(Self {
            id: id.to_owned(),
            name: name
                .filter(|name| !name.trim().is_empty())
                .map(str::to_owned),
            avatar,
            fallback,
        })
    }

    pub fn fallback_name(&self) -> Option<&str> {
        self.name.as_deref().filter(|_| self.fallback)
    }
}

pub fn fits_profile_field(field: &str) -> bool {
    field.len() <= PROFILE_FIELD_MAX_BYTES && !field.contains(NUL)
}
