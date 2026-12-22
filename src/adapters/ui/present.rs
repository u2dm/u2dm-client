use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use chrono::format::StrftimeItems;
use chrono::{Datelike, Locale, NaiveDate, SecondsFormat, Timelike};
use pure_rust_locales::locale_match;

use super::schema::{
    define_ui_enum, define_ui_names, deliveries, identity_alert_kinds, message_kinds, poll_phases,
    service_kinds, shield_reasons, verification_peers, verification_phases,
};
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::RoomLogView;
use crate::domain::identity::{IdentityAlert, RoomAlert, SessionAlert};
use crate::domain::media::{AudioKind, AudioMeta, Waveform};
use crate::domain::member_name::{MemberName, NamedUser, isolated};
use crate::domain::message::{
    DecryptionFailure, MessageBody, Reaction, ReadBy, ReplyInfo, SendState, ServiceEvent, Shield,
    ShieldCode, TimelineMessage,
};
use crate::domain::poll::{Poll, PollAnswer, PollDisclosure, PollStatus};
use crate::domain::room_log::{LogLevel, LogLine};
use crate::domain::room_state::{GuestAccess, HistoryVisibility, PowerChange, RoleChange};
use crate::domain::settings::ClockChoice;
use crate::domain::space_index::JoinRule;
use crate::domain::verification::VerificationCancellation;
use crate::locale::{self, LocaleRequest};
use crate::util::now;

pub fn sender_initial(name: &str) -> &str {
    match name.chars().next() {
        Some(c) => &name[..c.len_utf8()],
        None => "",
    }
}

const AVATAR_COLORS: u32 = 7;

pub fn avatar_initials(name: &str) -> String {
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();

    if initials.is_empty() {
        return sender_initial(name.trim()).to_owned();
    }
    initials
}

pub fn avatar_color_index(id: &str) -> i32 {
    let hash = id.bytes().fold(0_u32, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    i32::try_from(hash % AVATAR_COLORS).unwrap_or_default()
}

pub fn user_initial(user_id: &str) -> String {
    let name = user_id.strip_prefix('@').unwrap_or(user_id);
    name.chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default()
}

pub fn name_initials(name: &MemberName, user_id: &str) -> String {
    name.set()
        .map_or_else(|| user_initial(user_id), avatar_initials)
}

pub fn message_sender_label(m: &TimelineMessage) -> String {
    m.sender_name.shown(&m.sender)
}

pub fn message_profile_name(m: &TimelineMessage) -> String {
    m.profile_name().map(isolated).unwrap_or_default()
}

pub fn reply_profile_name(reply: &ReplyInfo) -> String {
    reply.profile.as_deref().map(isolated).unwrap_or_default()
}

pub fn message_initials(m: &TimelineMessage) -> String {
    m.profile_name()
        .map_or_else(|| name_initials(&m.sender_name, &m.sender), avatar_initials)
}

const PROFILE_KEY_SEPARATOR: char = '\0';

pub fn message_color_index(m: &TimelineMessage) -> i32 {
    match &m.profile {
        Some(profile) => profile_color_index(&m.sender, &profile.id),
        None => avatar_color_index(&m.sender),
    }
}

pub fn profile_color_index(sender: &str, profile_id: &str) -> i32 {
    avatar_color_index(&format!("{sender}{PROFILE_KEY_SEPARATOR}{profile_id}"))
}

pub fn message_pronouns(m: &TimelineMessage) -> Vec<String> {
    if m.profile_name().is_some() {
        return Vec::new();
    }
    pronoun_labels(&m.sender_pronouns)
}

const PRONOUNS_SHOWN: usize = 3;
const PRONOUNS_MAX_LEN: usize = 16;

pub fn pronoun_labels(pronouns: &[String]) -> Vec<String> {
    pronouns
        .iter()
        .map(|set| set.trim())
        .filter(|set| !set.is_empty())
        .take(PRONOUNS_SHOWN)
        .map(|set| truncate_chars(set, PRONOUNS_MAX_LEN).to_lowercase())
        .collect()
}

fn truncate_chars(text: &str, max: usize) -> &str {
    match text.char_indices().nth(max) {
        Some((cut, _)) => text.get(..cut).unwrap_or(text),
        None => text,
    }
}

const REACTION_KEY_MAX_LEN: usize = 12;
const NAME_SEPARATOR: &str = ", ";

pub fn reaction_key_label(key: &str) -> String {
    let short = truncate_chars(key, REACTION_KEY_MAX_LEN);
    if short.len() == key.len() {
        return short.to_owned();
    }
    format!("{short}\u{2026}")
}

fn listed_names(shown: impl Iterator<Item = String>, total: usize) -> (String, usize) {
    let shown: Vec<String> = shown.collect();
    let hidden = total.saturating_sub(shown.len());
    (shown.join(NAME_SEPARATOR), hidden)
}

pub fn reactor_labels(reaction: &Reaction) -> (String, usize) {
    listed_names(
        reaction
            .named()
            .map(|reactor| reactor.name.shown(&reactor.user_id)),
        reaction.count(),
    )
}

pub fn reader_labels(read_by: &ReadBy) -> (String, usize) {
    listed_names(read_by.named.iter().map(NamedUser::shown), read_by.total)
}

pub fn voter_labels(answer: &PollAnswer) -> (String, usize) {
    listed_names(
        answer.named().map(|voter| voter.name.shown(&voter.user_id)),
        answer.others(),
    )
}

fn active_locale() -> Locale {
    static LOCALE: OnceLock<Locale> = OnceLock::new();
    *LOCALE.get_or_init(|| {
        LocaleRequest::from_env(locale::TIME_LOCALE_KEYS)
            .or_else(|| {
                sys_locale::get_locale()
                    .as_deref()
                    .and_then(LocaleRequest::parse)
            })
            .and_then(|request| closest_known_locale(&request))
            .unwrap_or(Locale::POSIX)
    })
}

fn closest_known_locale(request: &LocaleRequest) -> Option<Locale> {
    request
        .candidates()
        .iter()
        .find_map(|candidate| Locale::try_from(candidate.as_str()).ok())
}

fn uses_12h_clock(locale: Locale) -> bool {
    static TWELVE_HOUR: OnceLock<bool> = OnceLock::new();
    *TWELVE_HOUR.get_or_init(|| {
        let time_format = locale_match!(locale => LC_TIME::T_FMT);
        ["%p", "%r", "%I", "%l"]
            .iter()
            .any(|token| time_format.contains(token))
    })
}

thread_local! {
    static CLOCK: Cell<ClockChoice> = const { Cell::new(ClockChoice::System) };
}

pub fn use_clock(clock: ClockChoice) -> bool {
    CLOCK.replace(clock) != clock
}

fn twelve_hour(locale: Locale) -> bool {
    match CLOCK.get() {
        ClockChoice::System => uses_12h_clock(locale),
        ClockChoice::TwelveHour => true,
        ClockChoice::TwentyFourHour => false,
    }
}

fn day_period(local: &chrono::DateTime<chrono::Local>, locale: Locale) -> String {
    let named = local.format_localized("%p", locale).to_string();
    if named.trim().is_empty() {
        return local.format_localized("%p", Locale::POSIX).to_string();
    }
    named
}

fn to_local(timestamp_ms: u64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::from_timestamp((timestamp_ms / MILLIS_PER_SECOND).cast_signed(), 0)
        .map(|utc| utc.with_timezone(&chrono::Local))
}

fn short_time(local: &chrono::DateTime<chrono::Local>, locale: Locale) -> String {
    let minute = local.minute();
    if twelve_hour(locale) {
        let (_, hour) = local.hour12();
        let period = day_period(local, locale);
        format!("{hour}:{minute:02} {period}")
    } else {
        let hour = local.hour();
        format!("{hour:02}:{minute:02}")
    }
}

pub fn message_timestamp_label(timestamp: u64) -> String {
    to_local(timestamp)
        .map(|local| short_time(&local, active_locale()))
        .unwrap_or_default()
}

const UNKNOWN_DAY: i32 = 0;
const LOCALE_DATE: &str = "%x";

pub fn message_day(timestamp: u64) -> i32 {
    to_local(timestamp).map_or(UNKNOWN_DAY, |local| local.date_naive().num_days_from_ce())
}

pub fn today() -> i32 {
    local_now().date_naive().num_days_from_ce()
}

fn known_day(day: i32) -> Option<NaiveDate> {
    if day == UNKNOWN_DAY {
        return None;
    }
    NaiveDate::from_num_days_from_ce_opt(day)
}

pub fn date_label(day: i32, today: i32, this_year: &str, other_year: &str) -> String {
    let Some(date) = known_day(day) else {
        return String::new();
    };
    let same_year = known_day(today).is_some_and(|now| now.year() == date.year());
    let pattern = if same_year { this_year } else { other_year };
    let locale = active_locale();
    format_date(date, pattern, locale)
        .or_else(|| format_date(date, LOCALE_DATE, locale))
        .unwrap_or_default()
}

fn format_date(date: NaiveDate, pattern: &str, locale: Locale) -> Option<String> {
    let items = StrftimeItems::new_with_locale(pattern, locale)
        .parse()
        .ok()?;
    let mut label = String::new();
    write!(
        label,
        "{}",
        date.format_localized_with_items(items.iter(), locale)
    )
    .ok()?;
    Some(label)
}

thread_local! {
    static ACTIVITY_LABELS: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
}

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
const MILLIS_PER_SECOND: u64 = 1000;
const MILLIS_PER_MINUTE: u64 = SECONDS_PER_MINUTE * MILLIS_PER_SECOND;

pub fn message_sent_at_label(timestamp: u64) -> String {
    let Some(local) = to_local(timestamp) else {
        return String::new();
    };
    let locale = active_locale();
    format!(
        "{}, {}",
        local.format_localized("%x", locale),
        short_time(&local, locale)
    )
}

const LOG_TIME_FORMAT: &str = "%H:%M:%S%.3f";

fn local_time(at: SystemTime) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from(at)
}

pub fn local_now() -> chrono::DateTime<chrono::Local> {
    local_time(now())
}

pub fn log_time_label(at: SystemTime) -> String {
    local_time(at).format(LOG_TIME_FORMAT).to_string()
}

pub fn log_level_name(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "ERROR",
        LogLevel::Warn => "WARN",
        LogLevel::Info => "INFO",
        LogLevel::Debug => "DEBUG",
        LogLevel::Trace => "TRACE",
    }
}

pub fn room_log_text(shown: &RoomLogView) -> String {
    let heading = if shown.name.is_empty() {
        format!("{}\n", shown.room_id)
    } else {
        format!("{} ({})\n", shown.name, shown.room_id)
    };
    shown.log.lines.iter().fold(heading, |mut text, line| {
        write_log_line(&mut text, line);
        text
    })
}

fn write_log_line(text: &mut String, line: &LogLine) {
    writeln!(
        text,
        "{} {:<5} {}: {}",
        local_time(line.at).to_rfc3339_opts(SecondsFormat::Millis, false),
        log_level_name(line.level),
        line.target,
        line.text
    )
    .ok();
}

pub fn duration_label(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (
        total / SECONDS_PER_HOUR,
        (total % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE,
        total % SECONDS_PER_MINUTE,
    );
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub const VOICE_WAVEFORM_BARS: usize = 40;
const PLACEHOLDER_LEVEL: f32 = 0.0;

pub fn voice_bars(meta: &AudioMeta, computed: Option<&Waveform>) -> Vec<f32> {
    match meta.kind {
        AudioKind::Track => Vec::new(),
        AudioKind::Voice => meta.waveform.as_ref().or(computed).map_or_else(
            || vec![PLACEHOLDER_LEVEL; VOICE_WAVEFORM_BARS],
            |waveform| waveform.resampled(VOICE_WAVEFORM_BARS),
        ),
    }
}

pub fn invalidate_activity_labels() {
    ACTIVITY_LABELS.with_borrow_mut(HashMap::clear);
}

pub fn room_activity_label(last_activity_ts: u64) -> String {
    if last_activity_ts == 0 {
        return String::new();
    }
    let minute = last_activity_ts / MILLIS_PER_MINUTE;
    if let Some(label) = ACTIVITY_LABELS.with_borrow(|labels| labels.get(&minute).cloned()) {
        return label;
    }
    let label = format_activity_label(last_activity_ts);
    ACTIVITY_LABELS.with_borrow_mut(|labels| labels.insert(minute, label.clone()));
    label
}

fn format_activity_label(last_activity_ts: u64) -> String {
    let Some(local) = to_local(last_activity_ts) else {
        return String::new();
    };
    let locale = active_locale();
    let days = local_now()
        .date_naive()
        .signed_duration_since(local.date_naive())
        .num_days();
    if days <= 0 {
        short_time(&local, locale)
    } else if days < 7 {
        local.format_localized("%a", locale).to_string()
    } else {
        local.format_localized("%x", locale).to_string()
    }
}

pub fn message_body_text(body: &MessageBody) -> &str {
    match body {
        MessageBody::Text(t) | MessageBody::Notice(t) | MessageBody::Emote(t) => &t.plain,
        MessageBody::Image { caption, .. }
        | MessageBody::Video { caption, .. }
        | MessageBody::Audio { caption, .. }
        | MessageBody::File { caption, .. } => {
            caption.as_ref().map_or("", |text| text.plain.as_str())
        }
        MessageBody::Sticker { alt, .. } => alt,
        MessageBody::Location(location) => &location.description,
        MessageBody::Poll(poll) => &poll.question,
        MessageBody::Service(_) | MessageBody::UnableToDecrypt(_) => "",
        MessageBody::Unsupported { fallback, .. } => fallback,
    }
}

pub fn preview_subject(body: &MessageBody) -> Option<&str> {
    match body {
        MessageBody::File { meta, .. } => Some(&meta.filename),
        _ => None,
    }
}

message_kinds!(define_ui_enum MessageKind;);
message_kinds!(define_ui_names MessageKind;);

pub fn message_kind(body: &MessageBody) -> MessageKind {
    match body {
        MessageBody::Text(_) => MessageKind::Text,
        MessageBody::Notice(_) => MessageKind::Notice,
        MessageBody::Emote(_) => MessageKind::Emote,
        MessageBody::Image { .. } => MessageKind::Image,
        MessageBody::Video { .. } => MessageKind::Video,
        MessageBody::Audio { .. } => MessageKind::Audio,
        MessageBody::Sticker { .. } => MessageKind::Sticker,
        MessageBody::File { .. } => MessageKind::File,
        MessageBody::Location(_) => MessageKind::Location,
        MessageBody::Poll(_) => MessageKind::Poll,
        MessageBody::Service(_) => MessageKind::Service,
        MessageBody::UnableToDecrypt(_) => MessageKind::Utd,
        MessageBody::Unsupported { .. } => MessageKind::Unsupported,
    }
}

poll_phases!(define_ui_enum PollPhase;);

pub fn poll_phase(poll: &Poll) -> PollPhase {
    match (poll.status, poll.disclosure) {
        (PollStatus::Ended, _) => PollPhase::Ended,
        (PollStatus::Open, PollDisclosure::Disclosed) => PollPhase::Open,
        (PollStatus::Open, PollDisclosure::Undisclosed) => PollPhase::Sealed,
    }
}

service_kinds!(define_ui_enum ServiceKind;);

deliveries!(define_ui_enum Delivery;);

pub fn delivery(message: &TimelineMessage) -> Delivery {
    if !message.is_own {
        return if message.read_by.is_read() {
            Delivery::Seen
        } else {
            Delivery::None
        };
    }
    match message.send_state {
        SendState::Sending | SendState::Uploading { .. } => Delivery::Pending,
        SendState::Failed => Delivery::Failed,
        SendState::Sent if message.read_by.is_read() => Delivery::Read,
        SendState::Sent => Delivery::Sent,
    }
}

identity_alert_kinds!(define_ui_enum IdentityAlertKind;);

pub struct IdentityBanner<'a> {
    pub kind: IdentityAlertKind,
    pub user_id: &'a str,
    pub name: String,
}

pub fn identity_banner(alert: Option<&IdentityAlert>) -> IdentityBanner<'_> {
    let (kind, person) = match alert {
        None => (IdentityAlertKind::None, None),
        Some(IdentityAlert::OwnIdentityReset) => (IdentityAlertKind::OwnIdentityReset, None),
        Some(IdentityAlert::Session(SessionAlert::Unverified)) => {
            (IdentityAlertKind::SessionUnverified, None)
        }
        Some(IdentityAlert::Session(SessionAlert::NotSetUp)) => {
            (IdentityAlertKind::EncryptionNotSetUp, None)
        }
        Some(IdentityAlert::Room(RoomAlert::NoLongerVerified(user))) => {
            (IdentityAlertKind::NoLongerVerified, Some(user))
        }
        Some(IdentityAlert::Room(RoomAlert::IdentityReset(user))) => {
            (IdentityAlertKind::IdentityReset, Some(user))
        }
    };
    let user_id = match alert {
        Some(IdentityAlert::Room(alert)) => alert.user_id(),
        Some(IdentityAlert::OwnIdentityReset | IdentityAlert::Session(_)) | None => "",
    };
    IdentityBanner {
        kind,
        user_id,
        name: person.map(NamedUser::identified).unwrap_or_default(),
    }
}

shield_reasons!(define_ui_enum ShieldReason;);

pub fn shield_reason(shield: Shield) -> ShieldReason {
    let (Shield::Warning(code) | Shield::Notice(code)) = shield else {
        return ShieldReason::None;
    };
    match code {
        ShieldCode::SentInClear => ShieldReason::SentInClear,
        ShieldCode::MismatchedSender => ShieldReason::MismatchedSender,
        ShieldCode::UnknownDevice => ShieldReason::UnknownDevice,
        ShieldCode::UnsignedDevice => ShieldReason::UnsignedDevice,
        ShieldCode::VerificationViolation => ShieldReason::VerificationViolation,
        ShieldCode::UnverifiedIdentity => ShieldReason::UnverifiedIdentity,
        ShieldCode::AuthenticityNotGuaranteed => ShieldReason::AuthenticityNotGuaranteed,
    }
}

pub fn decryption_failure(body: &MessageBody) -> DecryptionFailure {
    match body {
        MessageBody::UnableToDecrypt(failure) => *failure,
        _ => DecryptionFailure::default(),
    }
}

pub fn service_kind(event: &ServiceEvent) -> ServiceKind {
    match event {
        ServiceEvent::Joined => ServiceKind::Joined,
        ServiceEvent::Left => ServiceKind::Left,
        ServiceEvent::Invited { .. } | ServiceEvent::ThirdPartyInvited { .. } => {
            ServiceKind::Invited
        }
        ServiceEvent::InvitationAccepted => ServiceKind::InvitationAccepted,
        ServiceEvent::InvitationRejected => ServiceKind::InvitationRejected,
        ServiceEvent::InvitationRevoked { .. } | ServiceEvent::ThirdPartyInviteRevoked { .. } => {
            ServiceKind::InvitationRevoked
        }
        ServiceEvent::Kicked { .. } => ServiceKind::Kicked,
        ServiceEvent::Banned { .. } => ServiceKind::Banned,
        ServiceEvent::Unbanned { .. } => ServiceKind::Unbanned,
        ServiceEvent::Knocked => ServiceKind::Knocked,
        ServiceEvent::KnockAccepted { .. } => ServiceKind::KnockAccepted,
        ServiceEvent::KnockRetracted => ServiceKind::KnockRetracted,
        ServiceEvent::KnockDenied { .. } => ServiceKind::KnockDenied,
        ServiceEvent::DisplayNameSet { .. } => ServiceKind::NameSet,
        ServiceEvent::DisplayNameChanged { .. } => ServiceKind::NameChanged,
        ServiceEvent::DisplayNameRemoved => ServiceKind::NameRemoved,
        ServiceEvent::AvatarChanged => ServiceKind::AvatarChanged,
        ServiceEvent::RoomNameChanged { .. } => ServiceKind::RoomName,
        ServiceEvent::RoomNameRemoved => ServiceKind::RoomNameRemoved,
        ServiceEvent::RoomTopicChanged => ServiceKind::RoomTopic,
        ServiceEvent::RoomAvatarChanged => ServiceKind::RoomAvatar,
        ServiceEvent::RoomBannerChanged => ServiceKind::RoomBanner,
        ServiceEvent::RoomBannerRemoved => ServiceKind::RoomBannerRemoved,
        ServiceEvent::RoomCreated => ServiceKind::RoomCreated,
        ServiceEvent::UpgradedRoomCreated => ServiceKind::UpgradedRoomCreated,
        ServiceEvent::RoomUpgraded => ServiceKind::RoomUpgraded,
        ServiceEvent::EncryptionEnabled => ServiceKind::Encryption,
        ServiceEvent::JoinRuleChanged(rule) => join_rule_kind(rule),
        ServiceEvent::HistoryVisibilityChanged(visibility) => history_kind(*visibility),
        ServiceEvent::GuestAccessChanged(access) => guest_access_kind(*access),
        ServiceEvent::ServerAclChanged => ServiceKind::ServerAcl,
        ServiceEvent::MainAddressSet { .. } => ServiceKind::MainAddress,
        ServiceEvent::MainAddressRemoved => ServiceKind::MainAddressRemoved,
        ServiceEvent::AlternativeAddressesChanged => ServiceKind::AltAddresses,
        ServiceEvent::MessagePinned => ServiceKind::MessagePinned,
        ServiceEvent::MessageUnpinned => ServiceKind::MessageUnpinned,
        ServiceEvent::PinnedMessagesChanged => ServiceKind::PinsChanged,
        ServiceEvent::PowerLevelsChanged(change) => power_kind(change),
        ServiceEvent::CallStarted => ServiceKind::CallStarted,
        ServiceEvent::CallNotification {
            declined_by: Some(_),
            ..
        } => ServiceKind::CallDeclined,
        ServiceEvent::CallNotification { video: true, .. } => ServiceKind::CallVideoNotification,
        ServiceEvent::CallNotification { video: false, .. } => ServiceKind::CallNotification,
        ServiceEvent::VerificationRequested { .. } => ServiceKind::VerificationRequested,
    }
}

fn join_rule_kind(rule: &JoinRule) -> ServiceKind {
    match rule {
        JoinRule::Public => ServiceKind::JoinPublic,
        JoinRule::Invite => ServiceKind::JoinInvite,
        JoinRule::Knock => ServiceKind::JoinKnock,
        JoinRule::Restricted { .. } => ServiceKind::JoinRestricted,
        JoinRule::KnockRestricted { .. } => ServiceKind::JoinKnockRestricted,
        JoinRule::Private | JoinRule::Unsupported => ServiceKind::JoinRule,
    }
}

fn history_kind(visibility: HistoryVisibility) -> ServiceKind {
    match visibility {
        HistoryVisibility::WorldReadable => ServiceKind::HistoryWorldReadable,
        HistoryVisibility::Shared => ServiceKind::HistoryShared,
        HistoryVisibility::Invited => ServiceKind::HistoryInvited,
        HistoryVisibility::Joined => ServiceKind::HistoryJoined,
        HistoryVisibility::Unknown => ServiceKind::History,
    }
}

fn guest_access_kind(access: GuestAccess) -> ServiceKind {
    match access {
        GuestAccess::CanJoin => ServiceKind::GuestsAllowed,
        GuestAccess::Forbidden => ServiceKind::GuestsForbidden,
        GuestAccess::Unknown => ServiceKind::GuestAccess,
    }
}

fn power_kind(power: &PowerChange) -> ServiceKind {
    match power {
        PowerChange::Role { change, .. } => match change {
            RoleChange::MadeAdmin => ServiceKind::MadeAdmin,
            RoleChange::MadeModerator => ServiceKind::MadeModerator,
            RoleChange::NoLongerAdmin => ServiceKind::NoLongerAdmin,
            RoleChange::NoLongerModerator => ServiceKind::NoLongerModerator,
        },
        PowerChange::Level { .. } => ServiceKind::PowerLevel,
        PowerChange::Levels => ServiceKind::PowerLevels,
    }
}

pub fn service_target(event: &ServiceEvent) -> String {
    if let Some(target) = event.target() {
        return target.shown();
    }
    match event {
        ServiceEvent::DisplayNameSet { name }
        | ServiceEvent::DisplayNameChanged { name }
        | ServiceEvent::RoomNameChanged { name }
        | ServiceEvent::MainAddressSet { alias: name }
        | ServiceEvent::ThirdPartyInvited { name }
        | ServiceEvent::ThirdPartyInviteRevoked { name } => isolated(name),
        _ => String::new(),
    }
}

pub fn unsupported_kind(body: &MessageBody) -> &str {
    match body {
        MessageBody::Unsupported { kind, .. } => kind,
        _ => "",
    }
}

verification_phases!(define_ui_enum VerifyStep;);

verification_peers!(define_ui_enum PeerKind;);

pub fn verification_cancellation(reason: &VerificationCancellation) -> UserMessage {
    UserMessage::new(match reason {
        VerificationCancellation::TimedOut => UserMessageKind::VerificationTimedOut,
        VerificationCancellation::AcceptFailed => UserMessageKind::VerificationSasAcceptFailed,
        VerificationCancellation::Declined => UserMessageKind::VerificationDeclined,
        VerificationCancellation::Withdrawn => UserMessageKind::VerificationWithdrawn,
        VerificationCancellation::Mismatch => UserMessageKind::VerificationMismatch,
        VerificationCancellation::AcceptedElsewhere => {
            UserMessageKind::VerificationAcceptedElsewhere
        }
        VerificationCancellation::Remote => UserMessageKind::VerificationCancelled,
        VerificationCancellation::Failed => UserMessageKind::VerificationFailed,
    })
}
