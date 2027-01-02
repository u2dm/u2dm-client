use u2dm_probe::command::SaveProfile;

use super::Rejected;
use super::driven::Driven;
use crate::adapters::demo::probe::journal::OpenConversation;
use crate::adapters::demo::probe::names;
use crate::commands::ui::{
    DepartureCommand, ProfileCommand, RoleCommand, RoomEditCommand, RuleCommand, SettingsCommand,
    UiCommand,
};
use crate::domain::departure::membership_reason;
use crate::domain::profile_book::{AvatarChoice, DefaultProfile, ProfileEdit, Trigger};
use crate::domain::room::RoomId;
use crate::domain::room_edit::RoomPicture;
use crate::domain::room_roles::{GivenRole, PowerLevel};
use crate::domain::server_rules::Keyword;
use crate::domain::settings::quick_reactions::{QuickReaction, QuickReactionChange, ReactionSlot};
use crate::domain::settings::{SettingChange, SkinTone};
use crate::domain::shortcut::{ShortcutChange, ShortcutCommand};
use crate::domain::thread::Conversation;
use crate::domain::user_info::UserId;

pub type Selection<'a> = Option<&'a OpenConversation>;

pub(super) fn profile_save(op: SaveProfile) -> Result<Driven, Rejected> {
    let avatar = match op.avatar.as_deref() {
        None => AvatarChoice::Keep,
        Some(choice) => names::avatar_choice_named(choice)
            .ok_or_else(|| Rejected(format!("{choice} is not an avatar choice")))?,
    };
    let triggers = op
        .triggers
        .iter()
        .map(|trigger| {
            Trigger::new(&trigger.prefix, &trigger.suffix, trigger.keep)
                .ok_or_else(|| Rejected("a trigger needs a prefix or a suffix".to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let edit = ProfileEdit {
        id: op.id.filter(|id| !id.is_empty()),
        name: op.name.trim().to_owned(),
        avatar,
        triggers,
        by_default: op.by_default,
    };
    if let Some(refusal) = edit.refusal() {
        return Err(Rejected(format!("the profile is refused: {refusal:?}")));
    }
    Ok(Driven::Command(ProfileCommand::Save(edit).into()))
}

pub(super) fn open_settings(page: Option<&str>) -> Result<Driven, Rejected> {
    let page = page
        .map(|page| {
            names::settings_page_named(page)
                .ok_or_else(|| Rejected(format!("{page} is not a settings page")))
        })
        .transpose()?;
    Ok(Driven::Command(SettingsCommand::Open(page).into()))
}

pub(super) fn settings_page(page: &str) -> Result<Driven, Rejected> {
    names::settings_page_named(page)
        .map(|page| Driven::Command(SettingsCommand::ShowPage(page).into()))
        .ok_or_else(|| Rejected(format!("{page} is not a settings page")))
}

pub(super) fn room_default(rooms: &str, mode: &str) -> Result<Driven, Rejected> {
    let rooms = names::room_class_named(rooms)
        .ok_or_else(|| Rejected(format!("{rooms} is not a class of rooms")))?;
    let mode = names::room_default_named(mode)
        .ok_or_else(|| Rejected(format!("{mode} is not a room default")))?;
    Ok(Driven::Command(
        RuleCommand::SetRoomDefault(rooms, mode).into(),
    ))
}

pub(super) fn keyword_rule(text: &str) -> Result<Driven, Rejected> {
    let keyword =
        Keyword::parse(text).ok_or_else(|| Rejected(format!("{text} cannot be a keyword")))?;
    Ok(Driven::Command(RuleCommand::AddKeyword(keyword).into()))
}

pub(super) fn quick_reaction(slot: i64, key: &str) -> Result<Driven, Rejected> {
    let slot = reaction_slot(slot)?;
    let key =
        QuickReaction::parse(key).ok_or_else(|| Rejected(format!("{key} is not an emoji")))?;
    Ok(Driven::Command(
        SettingsCommand::QuickReactions(QuickReactionChange::Place(slot, key)).into(),
    ))
}

pub(super) fn one_click_reaction(slot: i64) -> Result<Driven, Rejected> {
    Ok(Driven::Command(
        SettingsCommand::QuickReactions(QuickReactionChange::OneClick(reaction_slot(slot)?)).into(),
    ))
}

pub(super) fn shortcut_change(
    command: &str,
    change: impl FnOnce(ShortcutCommand) -> Result<ShortcutChange, Rejected>,
) -> Result<Driven, Rejected> {
    let command = names::shortcut_command_named(command)
        .ok_or_else(|| Rejected(format!("{command} is not a shortcut")))?;
    Ok(Driven::Command(
        SettingsCommand::Shortcut(change(command)?).into(),
    ))
}

fn reaction_slot(slot: i64) -> Result<ReactionSlot, Rejected> {
    usize::try_from(slot)
        .ok()
        .and_then(ReactionSlot::new)
        .ok_or_else(|| Rejected(format!("{slot} is not a quick reaction slot (0 to 7)")))
}

pub(super) fn setting_change(name: &str, value: &str) -> Result<Driven, Rejected> {
    let change = match name {
        "theme" => names::theme_choice_named(value).map(SettingChange::Theme),
        "motion" => names::motion_choice_named(value).map(SettingChange::Motion),
        "clock" => names::clock_choice_named(value).map(SettingChange::Clock),
        "send_key" => names::send_key_named(value).map(SettingChange::SendKey),
        "receipts" => names::receipt_visibility_named(value).map(SettingChange::Receipts),
        "call_layout" => names::call_layout_named(value).map(SettingChange::CallLayout),
        "skin_tone" => value
            .parse()
            .ok()
            .and_then(SkinTone::new)
            .map(SettingChange::SkinTone),
        flag => setting_flag_change(flag, value)?,
    };
    change
        .map(|change| Driven::Command(SettingsCommand::Change(change).into()))
        .ok_or_else(|| Rejected(format!("{value} is not a value of {name}")))
}

fn setting_flag_change(name: &str, value: &str) -> Result<Option<SettingChange>, Rejected> {
    let flag = names::setting_flag_named(name)
        .ok_or_else(|| Rejected(format!("{name} is not a setting")))?;
    Ok(value.parse().ok().map(|on| SettingChange::Flag(flag, on)))
}

pub(super) struct Target {
    pub(super) room_id: RoomId,
    pub(super) generation: i32,
}

pub(super) fn target(
    explicit_room: Option<String>,
    explicit_generation: Option<i32>,
    selected: Selection<'_>,
) -> Result<Target, Rejected> {
    let room_id = explicit_room
        .map(RoomId::new)
        .or_else(|| selected.map(|open| open.conversation.room_id.clone()))
        .ok_or_else(|| Rejected("no room_id was given and no room is selected".to_owned()))?;
    let generation = explicit_generation
        .or_else(|| selected.map(|open| open.generation))
        .unwrap_or_default();
    Ok(Target {
        room_id,
        generation,
    })
}

pub(super) fn room(explicit: Option<String>, selected: Selection<'_>) -> Result<RoomId, Rejected> {
    Ok(target(explicit, None, selected)?.room_id)
}

pub(super) fn conversation(
    explicit_room: Option<String>,
    explicit_thread: Option<String>,
    selected: Selection<'_>,
) -> Result<Conversation, Rejected> {
    if let (None, None, Some(open)) = (&explicit_room, &explicit_thread, selected) {
        return Ok(open.conversation.clone());
    }
    Ok(Conversation {
        room_id: room(explicit_room, selected)?,
        thread: explicit_thread,
    })
}

pub(super) fn in_room<C: Into<UiCommand>>(
    explicit: Option<String>,
    selected: Selection<'_>,
    command: impl FnOnce(RoomId) -> C,
) -> Result<Driven, Rejected> {
    Ok(Driven::Command(command(room(explicit, selected)?).into()))
}

pub(super) fn in_space<C: Into<UiCommand>>(
    space_id: String,
    command: impl FnOnce(RoomId) -> C,
) -> Result<Driven, Rejected> {
    if space_id.is_empty() {
        return Err(Rejected("an empty space_id names no space".to_owned()));
    }
    Ok(Driven::Command(command(RoomId::new(space_id)).into()))
}

pub(super) fn room_picture(
    picture: &str,
    command: fn(RoomPicture) -> RoomEditCommand,
) -> Result<Driven, Rejected> {
    names::room_picture_named(picture)
        .map(|picture| Driven::Command(command(picture).into()))
        .ok_or_else(|| Rejected(format!("{picture} is not a picture of a room")))
}

pub(super) fn room_edit_page(page: &str) -> Result<Driven, Rejected> {
    names::room_edit_page_named(page)
        .map(|page| Driven::Command(RoomEditCommand::ShowPage(page).into()))
        .ok_or_else(|| Rejected(format!("{page} is not a page of the form")))
}

pub(super) fn room_access(
    explicit: Option<String>,
    policy: &str,
    selected: Selection<'_>,
) -> Result<Driven, Rejected> {
    let policy = names::join_policy_named(policy)
        .ok_or_else(|| Rejected(format!("{policy} does not say who can join")))?;
    in_room(explicit, selected, |room_id| RoomEditCommand::Admit {
        room_id,
        policy,
    })
}

pub(super) fn room_history(
    explicit: Option<String>,
    readers: &str,
    selected: Selection<'_>,
) -> Result<Driven, Rejected> {
    let readers = names::history_readers_named(readers)
        .ok_or_else(|| Rejected(format!("{readers} does not say who can read the history")))?;
    in_room(explicit, selected, |room_id| {
        RoomEditCommand::ShareHistory { room_id, readers }
    })
}

pub(super) fn give_role(
    explicit: Option<String>,
    user_id: String,
    role: &str,
    selected: Selection<'_>,
) -> Result<Driven, Rejected> {
    let given = names::member_role_named(role)
        .and_then(|named| {
            GivenRole::ALL
                .into_iter()
                .find(|given| PowerLevel::from(*given).role() == named)
        })
        .ok_or_else(|| Rejected(format!("{role} is not a role anyone can give")))?;
    in_room(explicit, selected, |room_id| RoleCommand::Give {
        room_id,
        user_id: UserId::new(user_id),
        role: given,
    })
}

pub(super) fn require_role(
    explicit: Option<String>,
    permission: &str,
    role: &str,
    selected: Selection<'_>,
) -> Result<Driven, Rejected> {
    let permission = names::permission_named(permission)
        .ok_or_else(|| Rejected(format!("{permission} is not a permission")))?;
    let role =
        names::member_role_named(role).ok_or_else(|| Rejected(format!("{role} is not a role")))?;
    in_room(explicit, selected, |room_id| RoomEditCommand::RequireRole {
        room_id,
        permission,
        role,
    })
}

pub(super) fn leave_space(with_rooms: bool) -> impl FnOnce(RoomId) -> DepartureCommand {
    move |space_id| DepartureCommand::LeaveSpace {
        space_id,
        with_rooms,
    }
}

pub(super) fn send_as(profile: Option<String>, yourself: bool) -> impl FnOnce(RoomId) -> UiCommand {
    let default = match profile {
        Some(id) => DefaultProfile::Profile(id),
        None if yourself => DefaultProfile::Nobody,
        None => DefaultProfile::Inherit,
    };
    move |room_id| UiCommand::SendAs { room_id, default }
}

pub(super) fn moderation(
    user_id: String,
    reason: String,
    command: fn(UserId, Option<String>) -> UiCommand,
) -> Result<Driven, Rejected> {
    person(user_id, |user_id| {
        command(user_id, membership_reason(reason))
    })
}

pub(super) fn kick(user_id: UserId, reason: Option<String>) -> UiCommand {
    UiCommand::KickUser { user_id, reason }
}

pub(super) fn ban(user_id: UserId, reason: Option<String>) -> UiCommand {
    UiCommand::BanUser { user_id, reason }
}

pub(super) fn person(
    user_id: String,
    command: impl FnOnce(UserId) -> UiCommand,
) -> Result<Driven, Rejected> {
    if user_id.is_empty() {
        return Err(Rejected("an empty user_id names nobody".to_owned()));
    }
    Ok(Driven::Command(command(UserId::new(user_id))))
}

pub(super) fn room_notify(
    explicit: Option<String>,
    mode: &str,
    selected: Selection<'_>,
) -> Result<UiCommand, Rejected> {
    let mode = names::notify_mode_named(mode).ok_or_else(|| {
        Rejected(format!(
            "{mode} is not a notification mode; use all-messages, mentions-only or muted"
        ))
    })?;
    Ok(UiCommand::SetRoomNotify {
        room_id: room(explicit, selected)?,
        mode,
    })
}
