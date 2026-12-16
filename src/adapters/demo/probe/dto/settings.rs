use serde::Serialize;

use crate::adapters::demo::probe::names;
use crate::commands::view::{
    DownloadedMedia, IgnoredPerson, IgnoredUsersView, KeywordRow, NotificationRulesView,
    SavedProfileRow, SavedProfilesView, SendingProfilesView, SettingsView, StandbyView,
    WithoutWindow,
};
use crate::domain::call::devices::{ByKind, DeviceChoice};
use crate::domain::media::AvatarImage;
use crate::domain::message_profile::ProfileAvatar;
use crate::domain::profile_book::{ProfileShelf, SavedProfile, Trigger};
use crate::domain::settings::quick_reactions::QuickReaction;
use crate::domain::settings::{
    Alerts, Appearance, BackgroundPreferences, CallPreferences, MediaPreferences, Messaging,
    ReactionPreferences, RowFilter, Settings,
};
use crate::domain::shortcut::{ShortcutCommand, ShortcutTable};

#[derive(Serialize)]
pub(super) struct SettingsDto {
    values: SettingsValuesDto,
    unsaved: bool,
    dialog: Option<SettingsDialogDto>,
    media_cleared: u64,
    rules: RulesDto,
    ignored: IgnoredDto,
    profiles: ProfilesDto,
}

#[derive(Serialize)]
struct ProfilesDto {
    known: bool,
    failed: &'static str,
    picked: Option<String>,
    picking: bool,
    rows: Vec<ProfileRowDto>,
}

#[derive(Serialize)]
struct ProfileRowDto {
    id: String,
    name: Option<String>,
    avatar: String,
    triggers: Vec<TriggerDto>,
    by_default: bool,
    busy: bool,
    room_only: bool,
}

#[derive(Serialize)]
pub(super) struct SendingProfilesDto {
    room_id: Option<String>,
    known: bool,
    default: Option<String>,
    overrides: bool,
    rows: Vec<ProfileRowDto>,
}

#[derive(Serialize)]
struct TriggerDto {
    prefix: String,
    suffix: String,
    keep: bool,
}

impl From<&Trigger> for TriggerDto {
    fn from(trigger: &Trigger) -> Self {
        Self {
            prefix: trigger.prefix.clone(),
            suffix: trigger.suffix.clone(),
            keep: trigger.keep,
        }
    }
}

fn avatar_words(avatar: &ProfileAvatar) -> String {
    match avatar {
        ProfileAvatar::Member => "member".to_owned(),
        ProfileAvatar::Cleared => "cleared".to_owned(),
        ProfileAvatar::Image(AvatarImage::Mxc(mxc)) => mxc.clone(),
        ProfileAvatar::Image(AvatarImage::Encrypted(_)) => "encrypted".to_owned(),
    }
}

impl From<&SavedProfileRow> for ProfileRowDto {
    fn from(row: &SavedProfileRow) -> Self {
        Self {
            busy: row.busy,
            room_only: row.room_only,
            ..profile_row(&row.profile, row.by_default)
        }
    }
}

fn profile_row(profile: &SavedProfile, by_default: bool) -> ProfileRowDto {
    ProfileRowDto {
        id: profile.id.clone(),
        name: profile.name.clone(),
        avatar: avatar_words(&profile.avatar),
        triggers: profile.triggers.iter().map(TriggerDto::from).collect(),
        by_default,
        busy: false,
        room_only: false,
    }
}

pub(super) fn sending_profiles(source: &SendingProfilesView) -> SendingProfilesDto {
    let shelf = source.shelf.as_ref();
    let chosen = shelf.and_then(|shelf| shelf.default_profile());
    SendingProfilesDto {
        room_id: source.room_id.as_ref().map(ToString::to_string),
        known: shelf.is_some(),
        default: chosen.map(|profile| profile.id.clone()),
        overrides: shelf.is_some_and(ProfileShelf::overrides_default),
        rows: shelf
            .into_iter()
            .flat_map(|shelf| {
                shelf.profiles().map(|profile| ProfileRowDto {
                    room_only: shelf.room_only(profile),
                    ..profile_row(
                        profile,
                        chosen.is_some_and(|chosen| chosen.id == profile.id),
                    )
                })
            })
            .collect(),
    }
}

impl From<&SavedProfilesView> for ProfilesDto {
    fn from(profiles: &SavedProfilesView) -> Self {
        Self {
            known: profiles.known,
            failed: names::user_message_kind(profiles.failed),
            picked: profiles
                .picked
                .as_ref()
                .map(|path| path.display().to_string()),
            picking: profiles.picking,
            rows: profiles.rows.iter().map(ProfileRowDto::from).collect(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct StandbyDto {
    without_window: &'static str,
    offered: bool,
    denied: bool,
}

pub(super) const fn standby(source: StandbyView) -> StandbyDto {
    StandbyDto {
        without_window: match source.without_window {
            WithoutWindow::Runs => "runs",
            WithoutWindow::NeedsWindow => "needs-window",
            WithoutWindow::Quits => "quits",
        },
        offered: source.offered,
        denied: source.denied,
    }
}

#[derive(Serialize)]
struct IgnoredDto {
    known: bool,
    failed: Option<String>,
    people: Vec<IgnoredPersonDto>,
}

#[derive(Serialize)]
struct IgnoredPersonDto {
    user_id: String,
    name: Option<String>,
    busy: bool,
}

impl From<&IgnoredPerson> for IgnoredPersonDto {
    fn from(person: &IgnoredPerson) -> Self {
        Self {
            user_id: person.user_id.to_string(),
            name: person.name.set().map(ToOwned::to_owned),
            busy: person.busy,
        }
    }
}

impl From<&IgnoredUsersView> for IgnoredDto {
    fn from(ignored: &IgnoredUsersView) -> Self {
        Self {
            known: ignored.known,
            failed: ignored.failed.clone(),
            people: ignored.people.iter().map(IgnoredPersonDto::from).collect(),
        }
    }
}

#[derive(Serialize)]
struct RulesDto {
    known: bool,
    failed: bool,
    account: &'static str,
    direct: &'static str,
    group: &'static str,
    keywords: Vec<KeywordDto>,
}

#[derive(Serialize)]
struct KeywordDto {
    keyword: String,
    busy: bool,
}

impl From<&KeywordRow> for KeywordDto {
    fn from(row: &KeywordRow) -> Self {
        Self {
            keyword: row.keyword.clone(),
            busy: row.busy,
        }
    }
}

impl From<&NotificationRulesView> for RulesDto {
    fn from(rules: &NotificationRulesView) -> Self {
        Self {
            known: rules.known,
            failed: rules.failed,
            account: names::account_rule(rules.account),
            direct: names::room_default(rules.direct),
            group: names::room_default(rules.group),
            keywords: rules.keywords.iter().map(KeywordDto::from).collect(),
        }
    }
}

#[derive(Serialize)]
#[allow(clippy::struct_excessive_bools)]
struct SettingsValuesDto {
    theme: &'static str,
    motion: &'static str,
    clock: &'static str,
    send_key: &'static str,
    receipts: &'static str,
    typing_notices: bool,
    share_presence: bool,
    joins_and_leaves: bool,
    profile_changes: bool,
    quick_reactions: Vec<String>,
    one_click: usize,
    skin_tone: u8,
    desktop_notifications: bool,
    hide_message_text: bool,
    notification_sound: bool,
    ringtone: bool,
    join_leave_sounds: bool,
    remember_devices: bool,
    camera_on_join: bool,
    call_layout: &'static str,
    follow_speaker: bool,
    remembered_devices: RememberedDevicesDto,
    auto_load_media: bool,
    play_animations: bool,
    voice_in_a_row: bool,
    keep_running: bool,
    start_at_login: bool,
    shortcuts: Vec<ShortcutDto>,
}

#[derive(Serialize)]
struct ShortcutDto {
    command: &'static str,
    keys: String,
    on: bool,
    custom: bool,
}

fn shortcut_rows(table: &ShortcutTable) -> Vec<ShortcutDto> {
    ShortcutCommand::ALL
        .into_iter()
        .map(|command| ShortcutDto {
            command: names::shortcut_command(command),
            keys: table.binding(command).chord().to_string(),
            on: table.chord(command).is_some(),
            custom: table.is_custom(command),
        })
        .collect()
}

#[derive(Serialize)]
struct RememberedDevicesDto {
    microphone: Option<String>,
    speaker: Option<String>,
    camera: Option<String>,
}

impl From<&ByKind<DeviceChoice>> for RememberedDevicesDto {
    fn from(devices: &ByKind<DeviceChoice>) -> Self {
        let key_of = |choice: &DeviceChoice| choice.key().map(ToString::to_string);
        Self {
            microphone: key_of(&devices.microphone),
            speaker: key_of(&devices.speaker),
            camera: key_of(&devices.camera),
        }
    }
}

#[derive(Serialize)]
struct SettingsDialogDto {
    page: &'static str,
    listing: bool,
    layout: &'static str,
    storage: StorageDto,
    clear_failed: bool,
    start_problem: &'static str,
}

#[derive(Serialize)]
struct StorageDto {
    state: &'static str,
    clearable_bytes: Option<u64>,
    kept_bytes: Option<u64>,
}

impl From<DownloadedMedia> for StorageDto {
    fn from(storage: DownloadedMedia) -> Self {
        let usage = storage.usage();
        Self {
            state: names::downloaded_media_state(storage),
            clearable_bytes: usage.map(|usage| usage.clearable),
            kept_bytes: usage.map(|usage| usage.kept),
        }
    }
}

pub(super) fn settings(source: &SettingsView) -> SettingsDto {
    let Settings {
        appearance: Appearance {
            theme,
            motion,
            clock,
        },
        messaging:
            Messaging {
                send_key,
                receipts,
                typing_notices,
                share_presence,
            },
        timeline: RowFilter {
            joins_and_leaves,
            profile_changes,
        },
        reactions: ReactionPreferences {
            ref quick,
            skin_tone,
        },
        alerts:
            Alerts {
                desktop_notifications,
                hide_message_text,
                notification_sound,
                ringtone,
                join_leave_sounds,
            },
        calls:
            CallPreferences {
                remember_devices,
                camera_on_join,
                layout,
                follow_speaker,
            },
        ref remembered_devices,
        media:
            MediaPreferences {
                auto_load,
                play_animations,
                voice_in_a_row,
            },
        background:
            BackgroundPreferences {
                keep_running,
                start_at_login,
            },
        ref shortcuts,
    } = source.values;
    SettingsDto {
        unsaved: source.unsaved,
        values: SettingsValuesDto {
            theme: names::theme_choice(theme),
            motion: names::motion_choice(motion),
            clock: names::clock_choice(clock),
            send_key: names::send_key(send_key),
            receipts: names::receipt_visibility(receipts),
            typing_notices,
            share_presence,
            joins_and_leaves,
            profile_changes,
            quick_reactions: quick
                .keys()
                .iter()
                .map(QuickReaction::as_str)
                .map(ToOwned::to_owned)
                .collect(),
            one_click: quick.one_click().index(),
            skin_tone: skin_tone.index(),
            desktop_notifications,
            hide_message_text,
            notification_sound,
            ringtone,
            join_leave_sounds,
            remember_devices,
            camera_on_join,
            call_layout: names::call_layout(layout),
            follow_speaker,
            remembered_devices: remembered_devices.into(),
            auto_load_media: auto_load,
            play_animations,
            voice_in_a_row,
            keep_running,
            start_at_login,
            shortcuts: shortcut_rows(shortcuts),
        },
        dialog: source.dialog.map(|dialog| SettingsDialogDto {
            page: names::settings_page(dialog.page),
            listing: dialog.listing,
            layout: names::settings_layout(dialog.layout),
            storage: dialog.storage.into(),
            clear_failed: dialog.clear_failed,
            start_problem: names::user_message_kind(dialog.start_problem),
        }),
        media_cleared: source.media_cleared,
        rules: (&source.rules).into(),
        ignored: (&source.ignored).into(),
        profiles: (&source.profiles).into(),
    }
}
