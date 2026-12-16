use std::path::PathBuf;

use crate::commands::messages::UserMessageKind;
use crate::domain::media::MediaUsage;
use crate::domain::member_name::MemberName;
use crate::domain::profile_book::SavedProfile;
use crate::domain::server_rules::RoomDefault;
use crate::domain::settings::Settings;
use crate::domain::user_info::UserId;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SettingsView {
    pub values: Settings,
    pub unsaved: bool,
    pub dialog: Option<SettingsDialog>,
    pub media_cleared: u64,
    pub rules: NotificationRulesView,
    pub ignored: IgnoredUsersView,
    pub profiles: SavedProfilesView,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WithoutWindow {
    #[default]
    Runs,
    NeedsWindow,
    Quits,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct StandbyView {
    pub without_window: WithoutWindow,
    pub offered: bool,
    pub denied: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsDialog {
    pub page: SettingsPage,
    pub listing: bool,
    pub layout: SettingsLayout,
    pub storage: DownloadedMedia,
    pub clear_failed: bool,
    pub start_problem: UserMessageKind,
}

impl SettingsDialog {
    pub fn shows(&self, page: SettingsPage) -> bool {
        !self.listing && self.page == page
    }

    pub fn forget_failures(&mut self) {
        self.clear_failed = false;
        self.start_problem = UserMessageKind::None;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsLayout {
    #[default]
    Stacked,
    SideBySide,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsPage {
    #[default]
    Appearance,
    Messages,
    Profiles,
    Reactions,
    Notifications,
    Privacy,
    Calls,
    Media,
    Keyboard,
    About,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadedMedia {
    #[default]
    Measuring,
    Measured(MediaUsage),
    Clearing(MediaUsage),
    Unknown,
}

impl DownloadedMedia {
    pub const fn usage(self) -> Option<MediaUsage> {
        match self {
            Self::Measured(usage) | Self::Clearing(usage) => Some(usage),
            Self::Measuring | Self::Unknown => None,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct NotificationRulesView {
    pub known: bool,
    pub failed: bool,
    pub account: AccountRule,
    pub direct: RoomDefault,
    pub group: RoomDefault,
    pub keywords: Vec<KeywordRow>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountRule {
    #[default]
    Missing,
    On,
    Off,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeywordRow {
    pub keyword: String,
    pub busy: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct IgnoredUsersView {
    pub known: bool,
    pub failed: Option<String>,
    pub people: Vec<IgnoredPerson>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredPerson {
    pub user_id: UserId,
    pub name: MemberName,
    pub busy: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SavedProfilesView {
    pub known: bool,
    pub rows: Vec<SavedProfileRow>,
    pub failed: UserMessageKind,
    pub picked: Option<PathBuf>,
    pub picking: bool,
    pub avatars_landed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedProfileRow {
    pub profile: SavedProfile,
    pub by_default: bool,
    pub busy: bool,
    pub room_only: bool,
}
