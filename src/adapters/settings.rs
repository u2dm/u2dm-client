use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{array, fs, io, result};

use async_trait::async_trait;
use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::private_fs;
use crate::domain::call::devices::{ByKind, DeviceChoice, DeviceKey, MediaDevice};
use crate::domain::settings::quick_reactions::{
    QUICK_REACTION_COUNT, QuickReaction, QuickReactions, ReactionSlot,
};
use crate::domain::settings::{
    Alerts, Appearance, BackgroundPreferences, CallLayout, CallPreferences, ClockChoice,
    MediaPreferences, Messaging, MotionChoice, ReactionPreferences, ReceiptVisibility, RowFilter,
    SendKey, Settings, SkinTone, ThemeChoice,
};
use crate::domain::shortcut::{Binding, KeyChord, ShortcutCommand, ShortcutTable};
use crate::error::Result;
use crate::ports::settings::SettingsPort;

macro_rules! stored_choice {
    ($stored:ident $domain:ident; $($variant:ident $name:literal;)*) => {
        #[derive(Clone, Copy, Deserialize, Serialize)]
        enum $stored {
            $(#[serde(rename = $name)] $variant,)*
        }

        impl From<$domain> for $stored {
            fn from(choice: $domain) -> Self {
                match choice { $($domain::$variant => Self::$variant,)* }
            }
        }

        impl From<$stored> for $domain {
            fn from(choice: $stored) -> Self {
                match choice { $($stored::$variant => Self::$variant,)* }
            }
        }
    };
}

stored_choice!(StoredTheme ThemeChoice;
    System "system";
    Light "light";
    Dark "dark";
);

stored_choice!(StoredMotion MotionChoice;
    System "system";
    Reduced "reduced";
    Full "full";
);

stored_choice!(StoredClock ClockChoice;
    System "system";
    TwelveHour "twelve-hour";
    TwentyFourHour "twenty-four-hour";
);

stored_choice!(StoredSendKey SendKey;
    Enter "enter";
    CtrlEnter "ctrl-enter";
);

stored_choice!(StoredReceipts ReceiptVisibility;
    Public "public";
    Private "private";
);

stored_choice!(StoredCallLayout CallLayout;
    Automatic "automatic";
    CallAndChat "call-and-chat";
    CallOnly "call-only";
    ChatOnly "chat-only";
);

#[derive(Default, Deserialize, Serialize)]
struct StoredAppearance {
    #[serde(default, deserialize_with = "lenient")]
    theme: Option<StoredTheme>,
    #[serde(default, deserialize_with = "lenient")]
    motion: Option<StoredMotion>,
    #[serde(default, deserialize_with = "lenient")]
    clock: Option<StoredClock>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredMessaging {
    #[serde(default, deserialize_with = "lenient")]
    send_key: Option<StoredSendKey>,
    #[serde(default, deserialize_with = "lenient")]
    receipts: Option<StoredReceipts>,
    #[serde(default, deserialize_with = "lenient")]
    typing_notices: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    share_presence: Option<bool>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredTimeline {
    #[serde(default, deserialize_with = "lenient")]
    joins_and_leaves: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    profile_changes: Option<bool>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredAlerts {
    #[serde(default, deserialize_with = "lenient")]
    desktop_notifications: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    hide_message_text: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    notification_sound: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    ringtone: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    join_leave_sounds: Option<bool>,
}

#[derive(Deserialize, Serialize)]
struct StoredDevice {
    key: String,
    name: String,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredDevices {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    microphone: Option<StoredDevice>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    speaker: Option<StoredDevice>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    camera: Option<StoredDevice>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredCalls {
    #[serde(default, deserialize_with = "lenient")]
    remember_devices: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    camera_on_join: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    layout: Option<StoredCallLayout>,
    #[serde(default, deserialize_with = "lenient")]
    follow_speaker: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    devices: Option<StoredDevices>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredMedia {
    #[serde(default, deserialize_with = "lenient")]
    auto_load: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    play_animations: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    voice_in_a_row: Option<bool>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredBackground {
    #[serde(default, deserialize_with = "lenient")]
    keep_running: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    start_at_login: Option<bool>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredSettings {
    #[serde(default, deserialize_with = "lenient")]
    appearance: Option<StoredAppearance>,
    #[serde(default, deserialize_with = "lenient")]
    messaging: Option<StoredMessaging>,
    #[serde(default, deserialize_with = "lenient")]
    timeline: Option<StoredTimeline>,
    #[serde(default)]
    reactions: Value,
    #[serde(default, deserialize_with = "lenient")]
    alerts: Option<StoredAlerts>,
    #[serde(default, deserialize_with = "lenient")]
    calls: Option<StoredCalls>,
    #[serde(default, deserialize_with = "lenient")]
    media: Option<StoredMedia>,
    #[serde(default, deserialize_with = "lenient")]
    background: Option<StoredBackground>,
    #[serde(default)]
    shortcuts: Value,
}

fn lenient<'de, D, T>(deserializer: D) -> result::Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match serde_json::from_value(value) {
        Ok(read) => Some(read),
        Err(e) => {
            tracing::warn!("a setting could not be read, so it keeps its default: {e}");
            None
        }
    })
}

fn stored_reactions(reactions: &ReactionPreferences) -> Value {
    let ReactionPreferences { quick, skin_tone } = reactions;
    let keys: Vec<&str> = quick.keys().iter().map(QuickReaction::as_str).collect();
    json!({
        "quick": keys,
        "one_click": quick.one_click().index(),
        "skin_tone": skin_tone.index(),
    })
}

fn read_reactions(stored: &Value) -> ReactionPreferences {
    if !stored.is_null() && !stored.is_object() {
        tracing::warn!("the reactions are not a group of settings, so they keep their defaults");
    }
    ReactionPreferences {
        quick: read_quick_reactions(stored.get("quick"), stored.get("one_click")),
        skin_tone: read_skin_tone(stored.get("skin_tone")),
    }
}

fn read_quick_reactions(quick: Option<&Value>, one_click: Option<&Value>) -> QuickReactions {
    let defaults = QuickReactions::default();
    let one_click = one_click.map_or(defaults.one_click(), |value| {
        let slot = value
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .and_then(ReactionSlot::new);
        if slot.is_none() {
            tracing::warn!("the one-click reaction names no quick reaction, so it is the last one");
        }
        slot.unwrap_or(defaults.one_click())
    });
    let Some(read) = quick.and_then(read_quick_keys) else {
        return QuickReactions::from_slots(array::from_fn(|_| None), one_click);
    };
    let restored = QuickReactions::from_slots(read.clone(), one_click);
    for (slot, (read, kept)) in read.iter().zip(restored.keys()).enumerate() {
        if read.as_ref().is_some_and(|read| read != kept) {
            tracing::warn!(
                slot,
                "a quick reaction repeats an earlier one, so its slot takes a default"
            );
        }
    }
    restored
}

fn read_quick_keys(value: &Value) -> Option<[Option<QuickReaction>; QUICK_REACTION_COUNT]> {
    let Some(items) = value
        .as_array()
        .filter(|items| items.len() == QUICK_REACTION_COUNT)
    else {
        tracing::warn!(
            "the quick reactions are not a list of {QUICK_REACTION_COUNT}, so they take the defaults"
        );
        return None;
    };
    let read: [Option<QuickReaction>; QUICK_REACTION_COUNT] = array::from_fn(|slot| {
        items
            .get(slot)
            .and_then(Value::as_str)
            .and_then(QuickReaction::parse)
    });
    for (slot, _) in read.iter().enumerate().filter(|(_, key)| key.is_none()) {
        tracing::warn!(
            slot,
            "a quick reaction is not an emoji, so its slot takes a default"
        );
    }
    Some(read)
}

fn read_skin_tone(value: Option<&Value>) -> SkinTone {
    let Some(value) = value else {
        return SkinTone::default();
    };
    let tone = value
        .as_u64()
        .and_then(|index| u8::try_from(index).ok())
        .and_then(SkinTone::new);
    if tone.is_none() {
        tracing::warn!("the skin tone is not one of the six, so emoji show without one");
    }
    tone.unwrap_or_default()
}

const fn stored_command_name(command: ShortcutCommand) -> &'static str {
    match command {
        ShortcutCommand::OpenSettings => "open-settings",
        ShortcutCommand::FindRoom => "find-room",
        ShortcutCommand::ShowShortcuts => "show-shortcuts",
        ShortcutCommand::NextRegion => "next-region",
        ShortcutCommand::PreviousRegion => "previous-region",
        ShortcutCommand::PreviousRoom => "previous-room",
        ShortcutCommand::NextRoom => "next-room",
        ShortcutCommand::PreviousUnreadRoom => "previous-unread-room",
        ShortcutCommand::NextUnreadRoom => "next-unread-room",
        ShortcutCommand::MoveSpaceUp => "move-space-up",
        ShortcutCommand::MoveSpaceDown => "move-space-down",
        ShortcutCommand::ToggleMicrophone => "toggle-microphone",
        ShortcutCommand::ToggleCamera => "toggle-camera",
        ShortcutCommand::Reply => "reply",
        ShortcutCommand::Edit => "edit",
        ShortcutCommand::OpenThread => "open-thread",
        ShortcutCommand::FirstUnread => "first-unread",
        ShortcutCommand::Quit => "quit",
    }
}

fn stored_command(name: &str) -> Option<ShortcutCommand> {
    ShortcutCommand::ALL
        .into_iter()
        .find(|command| stored_command_name(*command) == name)
}

fn stored_shortcuts(table: &ShortcutTable) -> Value {
    let keys: Map<String, Value> = ShortcutCommand::ALL
        .into_iter()
        .map(|command| {
            (
                stored_command_name(command).to_owned(),
                Value::String(table.binding(command).chord().to_string()),
            )
        })
        .collect();
    let off: Vec<&str> = ShortcutCommand::ALL
        .into_iter()
        .filter(|command| table.chord(*command).is_none())
        .map(stored_command_name)
        .collect();
    json!({ "keys": keys, "off": off })
}

fn read_shortcuts(stored: &Value) -> ShortcutTable {
    if !stored.is_null() && !stored.is_object() {
        tracing::warn!("the shortcuts are not a group of settings, so they keep their defaults");
    }
    let mut read = read_shortcut_keys(stored.get("keys"));
    turn_off_read_shortcuts(stored.get("off"), &mut read);
    let table = ShortcutTable::from_bindings(&read);
    for (command, wanted) in &read {
        warn_unless_kept(*command, *wanted, table.binding(*command));
    }
    table
}

fn warn_unless_kept(command: ShortcutCommand, wanted: Binding, kept: Binding) {
    if wanted == kept {
        return;
    }
    let shortcut = stored_command_name(command);
    if kept.active().is_some() {
        tracing::warn!(
            shortcut,
            "a shortcut repeats another or cannot be used, so it takes its default"
        );
    } else {
        tracing::warn!(
            shortcut,
            "a shortcut repeats another or cannot be used, so it is turned off"
        );
    }
}

fn read_shortcut_keys(keys: Option<&Value>) -> HashMap<ShortcutCommand, Binding> {
    let Some(keys) = keys else {
        return HashMap::new();
    };
    let Some(keys) = keys.as_object() else {
        tracing::warn!(
            "the shortcut keys are not a group of settings, so they keep their defaults"
        );
        return HashMap::new();
    };
    let mut read = HashMap::new();
    for (name, value) in keys {
        let Some(command) = stored_command(name) else {
            tracing::warn!(
                shortcut = name.as_str(),
                "a shortcut names no command, so it is dropped"
            );
            continue;
        };
        if let Some(chord) = value.as_str().and_then(KeyChord::parse) {
            read.insert(command, Binding::On(chord));
        } else {
            tracing::warn!(
                shortcut = name.as_str(),
                "a shortcut's keys could not be read, so it keeps its default"
            );
        }
    }
    read
}

fn turn_off_read_shortcuts(off: Option<&Value>, read: &mut HashMap<ShortcutCommand, Binding>) {
    let Some(off) = off else {
        return;
    };
    let Some(names) = off.as_array() else {
        tracing::warn!("the turned-off shortcuts are not a list, so every shortcut stays on");
        return;
    };
    for name in names {
        let Some(command) = name.as_str().and_then(stored_command) else {
            tracing::warn!("a turned-off shortcut names no command, so it is dropped");
            continue;
        };
        let chord = read
            .get(&command)
            .map_or(command.default_chord(), |held| held.chord());
        read.insert(command, Binding::Off(chord));
    }
}

fn stored_device(choice: &DeviceChoice) -> Option<StoredDevice> {
    match choice {
        DeviceChoice::Default => None,
        DeviceChoice::Device(device) => Some(StoredDevice {
            key: device.key.to_string(),
            name: device.name.clone(),
        }),
    }
}

fn device_choice(stored: Option<StoredDevice>) -> DeviceChoice {
    stored.map_or(DeviceChoice::Default, |device| {
        DeviceChoice::Device(MediaDevice {
            key: DeviceKey::new(device.key),
            name: device.name,
        })
    })
}

impl From<&Settings> for StoredSettings {
    fn from(settings: &Settings) -> Self {
        let Settings {
            appearance:
                Appearance {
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
            timeline:
                RowFilter {
                    joins_and_leaves,
                    profile_changes,
                },
            ref reactions,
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
        } = *settings;
        Self {
            appearance: Some(StoredAppearance {
                theme: Some(theme.into()),
                motion: Some(motion.into()),
                clock: Some(clock.into()),
            }),
            messaging: Some(StoredMessaging {
                send_key: Some(send_key.into()),
                receipts: Some(receipts.into()),
                typing_notices: Some(typing_notices),
                share_presence: Some(share_presence),
            }),
            timeline: Some(StoredTimeline {
                joins_and_leaves: Some(joins_and_leaves),
                profile_changes: Some(profile_changes),
            }),
            reactions: stored_reactions(reactions),
            alerts: Some(StoredAlerts {
                desktop_notifications: Some(desktop_notifications),
                hide_message_text: Some(hide_message_text),
                notification_sound: Some(notification_sound),
                ringtone: Some(ringtone),
                join_leave_sounds: Some(join_leave_sounds),
            }),
            calls: Some(StoredCalls {
                remember_devices: Some(remember_devices),
                camera_on_join: Some(camera_on_join),
                layout: Some(layout.into()),
                follow_speaker: Some(follow_speaker),
                devices: Some(StoredDevices {
                    microphone: stored_device(&remembered_devices.microphone),
                    speaker: stored_device(&remembered_devices.speaker),
                    camera: stored_device(&remembered_devices.camera),
                }),
            }),
            media: Some(StoredMedia {
                auto_load: Some(auto_load),
                play_animations: Some(play_animations),
                voice_in_a_row: Some(voice_in_a_row),
            }),
            background: Some(StoredBackground {
                keep_running: Some(keep_running),
                start_at_login: Some(start_at_login),
            }),
            shortcuts: stored_shortcuts(shortcuts),
        }
    }
}

impl From<StoredSettings> for Settings {
    fn from(stored: StoredSettings) -> Self {
        let defaults = Self::default();
        let appearance = stored.appearance.unwrap_or_default();
        let messaging = stored.messaging.unwrap_or_default();
        let timeline = stored.timeline.unwrap_or_default();
        let alerts = stored.alerts.unwrap_or_default();
        let calls = stored.calls.unwrap_or_default();
        let remember_devices = calls
            .remember_devices
            .unwrap_or(defaults.calls.remember_devices);
        let devices = calls
            .devices
            .filter(|_| remember_devices)
            .unwrap_or_default();
        let media = stored.media.unwrap_or_default();
        let background = stored.background.unwrap_or_default();
        Self {
            appearance: Appearance {
                theme: appearance
                    .theme
                    .map_or(defaults.appearance.theme, Into::into),
                motion: appearance
                    .motion
                    .map_or(defaults.appearance.motion, Into::into),
                clock: appearance
                    .clock
                    .map_or(defaults.appearance.clock, Into::into),
            },
            messaging: Messaging {
                send_key: messaging
                    .send_key
                    .map_or(defaults.messaging.send_key, Into::into),
                receipts: messaging
                    .receipts
                    .map_or(defaults.messaging.receipts, Into::into),
                typing_notices: messaging
                    .typing_notices
                    .unwrap_or(defaults.messaging.typing_notices),
                share_presence: messaging
                    .share_presence
                    .unwrap_or(defaults.messaging.share_presence),
            },
            timeline: RowFilter {
                joins_and_leaves: timeline
                    .joins_and_leaves
                    .unwrap_or(defaults.timeline.joins_and_leaves),
                profile_changes: timeline
                    .profile_changes
                    .unwrap_or(defaults.timeline.profile_changes),
            },
            reactions: read_reactions(&stored.reactions),
            alerts: Alerts {
                desktop_notifications: alerts
                    .desktop_notifications
                    .unwrap_or(defaults.alerts.desktop_notifications),
                hide_message_text: alerts
                    .hide_message_text
                    .unwrap_or(defaults.alerts.hide_message_text),
                notification_sound: alerts
                    .notification_sound
                    .unwrap_or(defaults.alerts.notification_sound),
                ringtone: alerts.ringtone.unwrap_or(defaults.alerts.ringtone),
                join_leave_sounds: alerts
                    .join_leave_sounds
                    .unwrap_or(defaults.alerts.join_leave_sounds),
            },
            calls: CallPreferences {
                remember_devices,
                camera_on_join: calls
                    .camera_on_join
                    .unwrap_or(defaults.calls.camera_on_join),
                layout: calls.layout.map_or(defaults.calls.layout, Into::into),
                follow_speaker: calls
                    .follow_speaker
                    .unwrap_or(defaults.calls.follow_speaker),
            },
            remembered_devices: ByKind {
                microphone: device_choice(devices.microphone),
                speaker: device_choice(devices.speaker),
                camera: device_choice(devices.camera),
            },
            media: MediaPreferences {
                auto_load: media.auto_load.unwrap_or(defaults.media.auto_load),
                play_animations: media
                    .play_animations
                    .unwrap_or(defaults.media.play_animations),
                voice_in_a_row: media
                    .voice_in_a_row
                    .unwrap_or(defaults.media.voice_in_a_row),
            },
            background: BackgroundPreferences {
                keep_running: background
                    .keep_running
                    .unwrap_or(defaults.background.keep_running),
                start_at_login: background
                    .start_at_login
                    .unwrap_or(defaults.background.start_at_login),
            },
            shortcuts: read_shortcuts(&stored.shortcuts),
        }
    }
}

pub struct JsonSettings {
    path: PathBuf,
}

impl JsonSettings {
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

#[async_trait]
impl SettingsPort for JsonSettings {
    fn load(&self) -> Settings {
        match fs::read(&self.path) {
            Ok(bytes) => parsed(&bytes, &self.path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                tracing::warn!(
                    path = %self.path.display(),
                    "the settings file could not be read, so every setting keeps its default: {e}"
                );
                Settings::default()
            }
        }
    }

    async fn save(&self, settings: &Settings) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&StoredSettings::from(settings))?;
        if let Some(parent) = self.path.parent() {
            private_fs::create_dir(parent).await?;
        }
        private_fs::write_atomically(&self.path, &bytes).await?;
        tracing::debug!(path = %self.path.display(), "saved the settings");
        Ok(())
    }
}

fn parsed(bytes: &[u8], path: &Path) -> Settings {
    match serde_json::from_slice::<StoredSettings>(bytes) {
        Ok(stored) => stored.into(),
        Err(e) => {
            tracing::warn!(
                path = %path.display(),
                "the settings file is malformed, so every setting keeps its default: {e}"
            );
            Settings::default()
        }
    }
}
