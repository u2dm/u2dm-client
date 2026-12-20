use crate::domain::banner::Banner;
use crate::domain::member_name::MemberName;
use crate::domain::room::RoomId;
use crate::domain::room_info::MemberRole;

string_id! {
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub struct UserId(String);
}

derefs_to_str!(UserId);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomMembership {
    Joined,
    Invited,
    Knocking,
    Left,
    Banned,
    Outside,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityTrust {
    Verified,
    Unverified,
    NoLongerVerified,
    NoIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceTrust {
    Verified,
    SignedByOwner,
    NotSignedByOwner,
    NoKeys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDevice {
    pub device_id: String,
    pub name: Option<String>,
    pub trust: DeviceTrust,
}

impl UserDevice {
    fn sort_key(&self) -> (String, &str) {
        let name = self.name.as_deref().unwrap_or(&self.device_id);
        (name.to_lowercase(), self.device_id.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserTrust {
    pub identity: IdentityTrust,
    pub devices: Vec<UserDevice>,
}

impl UserTrust {
    pub fn new(identity: IdentityTrust, mut devices: Vec<UserDevice>) -> Self {
        devices.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
        Self { identity, devices }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreChange {
    Ignore,
    Unignore,
}

impl IgnoreChange {
    pub fn ignores(self) -> bool {
        matches!(self, Self::Ignore)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moderation {
    Kick,
    Ban,
    Unban,
}

impl Moderation {
    pub fn leaves(self) -> RoomMembership {
        match self {
            Self::Kick | Self::Unban => RoomMembership::Left,
            Self::Ban => RoomMembership::Banned,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModerationPowers {
    pub kick: bool,
    pub ban: bool,
    pub unban: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pronouns {
    Known(Vec<String>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileBanner {
    Known(Option<Banner>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserProfile {
    pub user_id: UserId,
    pub name: MemberName,
    pub avatar_mxc: Option<String>,
    pub role: MemberRole,
    pub membership: RoomMembership,
    pub trust: IdentityTrust,
    pub is_self: bool,
    pub pronouns: Pronouns,
    pub banner: ProfileBanner,
    pub link: String,
    pub direct_room: Option<RoomId>,
    pub ignored: bool,
    pub powers: ModerationPowers,
}

impl UserProfile {
    pub fn placeholder(user_id: UserId) -> Self {
        Self {
            user_id,
            name: MemberName::Unset,
            avatar_mxc: None,
            role: MemberRole::Member,
            membership: RoomMembership::Unknown,
            trust: IdentityTrust::Unverified,
            is_self: false,
            pronouns: Pronouns::Known(Vec::new()),
            banner: ProfileBanner::Known(None),
            link: String::new(),
            direct_room: None,
            ignored: false,
            powers: ModerationPowers::default(),
        }
    }

    pub fn shown(&self) -> String {
        self.name.shown(&self.user_id)
    }

    pub fn wants_global_profile(&self) -> bool {
        self.name == MemberName::Unset
            && matches!(
                self.membership,
                RoomMembership::Outside | RoomMembership::Unknown
            )
    }

    pub fn offers(&self, action: Moderation) -> bool {
        match action {
            Moderation::Kick => {
                self.powers.kick
                    && matches!(
                        self.membership,
                        RoomMembership::Joined | RoomMembership::Invited
                    )
            }
            Moderation::Ban => {
                self.powers.ban
                    && matches!(
                        self.membership,
                        RoomMembership::Joined
                            | RoomMembership::Invited
                            | RoomMembership::Left
                            | RoomMembership::Knocking
                    )
            }
            Moderation::Unban => self.powers.unban && self.membership == RoomMembership::Banned,
        }
    }

    pub fn adopt_global(&mut self, global: GlobalProfile) {
        if self.wants_global_profile() {
            self.name = MemberName::new(global.display_name.as_deref(), false);
            if self.avatar_mxc.is_none() {
                self.avatar_mxc = global.avatar_mxc;
            }
        }
        self.pronouns = Pronouns::Known(global.pronouns);
        self.banner = ProfileBanner::Known(global.banner);
    }

    pub fn banner(&self) -> Option<&Banner> {
        match &self.banner {
            ProfileBanner::Known(banner) => banner.as_ref(),
            ProfileBanner::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalProfile {
    pub display_name: Option<String>,
    pub avatar_mxc: Option<String>,
    pub pronouns: Vec<String>,
    pub banner: Option<Banner>,
}

pub fn localpart(user_id: &str) -> &str {
    let name = user_id.strip_prefix('@').unwrap_or(user_id);
    name.split_once(':').map_or(name, |(local, _)| local)
}

pub fn server_part(user_id: &str) -> &str {
    user_id.split_once(':').map_or("", |(_, server)| server)
}
