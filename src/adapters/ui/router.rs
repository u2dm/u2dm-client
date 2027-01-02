mod call;
mod drafts;
mod settings;
mod watches;

pub(super) use self::call::{
    answer_call, join_call, mute_for_me, open_call_sheet, send_call_reaction, start_call,
    test_call_device, use_call_device, watch_connections, watch_microphone,
};
pub(super) use self::drafts::{
    DraftOutcome, DraftVerdict, EditedRow, EditedText, RowProfile, edit_message, edit_poll,
    send_as_default, send_as_profile, send_as_yourself, send_attachment, send_message, send_poll,
};
pub(super) use self::settings::{
    ProfileForm, ProfileVerdict, ShortcutEdit, ShortcutRefusalMark, ShortcutVerdict, add_keyword,
    edit_shortcut, open_settings, open_settings_page, reset_quick_reactions, reset_shortcuts,
    save_profile, set_call_layout, set_clock, set_motion, set_one_click_reaction,
    set_quick_reaction, set_receipts, set_room_default, set_send_key, set_setting_flag,
    set_skin_tone, set_theme, settings_layout, show_settings_page,
};
pub(super) use self::watches::{
    composer_changed, scroll_position, timeline_visibility, user_activity, window_focus,
};
use super::conversation::conversation_of;
use super::props::send_command;
use super::schema::{
    history_readers, join_policies, member_roles, notify_modes, permissions, picture_subjects,
    room_accesses, room_edit_pages, room_kinds, room_pictures, simple_callbacks, variant_named,
};
use super::{clipboard, permalink, place};
use crate::app::input::CommandSender;
use crate::commands::ui::{
    AccountCommand, AuthCommand, CallCommand, DepartureCommand, KeysCommand, OutsiderCommand,
    ProfileCommand, RoleCommand, RoomEditCommand, RuleCommand, SettingsCommand, ThreadCommand,
    UiCommand, UpgradeCommand,
};
use crate::commands::view::{PictureSubject, RoomEditPage};
use crate::domain::auth::LoginCredentials;
use crate::domain::capabilities::AccountPage;
use crate::domain::departure::membership_reason;
use crate::domain::encryption::{KeyPassphrase, RecoveryKey};
use crate::domain::image_pack::PackId;
use crate::domain::link::LauncherSafeUrl;
use crate::domain::matrix_link::MatrixLink;
use crate::domain::media::AttachmentPick;
use crate::domain::room::{NotifyMode, RoomId};
use crate::domain::room_access::{HistoryReaders, JoinPolicy};
use crate::domain::room_creation::{RoomAccess, RoomDraft, RoomKind};
use crate::domain::room_edit::RoomPicture;
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::domain::uia::AccountPassword;
use crate::domain::user_info::UserId;

type Tx = CommandSender;

pub type RoomKey = Option<(RoomId, i32)>;

fn optional_room(id: String) -> Option<RoomId> {
    (!id.is_empty()).then(|| RoomId::new(id))
}

macro_rules! command {
    ([$variant:ident] $($payload:tt)*) => { UiCommand::$variant $($payload)* };
    ([$group:ident :: $variant:ident] $($payload:tt)*) => { $group::$variant $($payload)* };
}

macro_rules! gen_router_fns {
    ($($on:ident $lit:literal $fn:ident $kind:ident $(($($arg:tt)*))?
        $cmd:ident $(:: $variant:ident)?;)*) => {
        $( gen_router_fns!(@one $fn $kind [$cmd $(:: $variant)?]); )*
    };
    (@one $fn:ident plain $cmd:tt) => {
        pub fn $fn(tx: &Tx) {
            send_command(tx, command!($cmd));
        }
    };
    (@one $fn:ident pass $cmd:tt) => {
        pub fn $fn(tx: &Tx, arg: String) {
            send_command(tx, command!($cmd(arg)));
        }
    };
    (@one $fn:ident room $cmd:tt) => {
        pub fn $fn(tx: &Tx, arg: String) {
            send_command(tx, command!($cmd(RoomId::new(arg))));
        }
    };
    (@one $fn:ident opt_room $cmd:tt) => {
        pub fn $fn(tx: &Tx, arg: String) {
            send_command(tx, command!($cmd(optional_room(arg))));
        }
    };
    (@one $fn:ident user $cmd:tt) => {
        pub fn $fn(tx: &Tx, arg: String) {
            if arg.is_empty() {
                return;
            }
            send_command(tx, command!($cmd(UserId::new(arg))));
        }
    };
    (@one $fn:ident event $cmd:tt) => {
        pub fn $fn(tx: &Tx, event_id: String) {
            if event_id.is_empty() {
                return;
            }
            send_command(tx, command!($cmd { event_id }));
        }
    };
    (@one $fn:ident local $cmd:tt) => {
        pub fn $fn(tx: &Tx, local_id: String) {
            if local_id.is_empty() {
                return;
            }
            send_command(tx, command!($cmd { local_id }));
        }
    };
    (@one $fn:ident flag $cmd:tt) => {
        pub fn $fn(tx: &Tx, on: bool) {
            send_command(tx, command!($cmd(on)));
        }
    };
    (@one $fn:ident room_key $cmd:tt) => {
        pub fn $fn(tx: &Tx, key: RoomKey) {
            if let Some((room_id, generation)) = key {
                send_command(tx, command!($cmd { room_id, generation }));
            }
        }
    };
    (@one $fn:ident adopted_key $cmd:tt) => {
        gen_router_fns!(@one $fn room_key $cmd);
    };
    (@one $fn:ident manual $cmd:tt) => {};
    (@one $fn:ident manual_string $cmd:tt) => {};
    (@one $fn:ident request $cmd:tt) => {};
    (@one $fn:ident verdict $cmd:tt) => {};
}

simple_callbacks!(gen_router_fns);

pub fn login_password(tx: &Tx, username: String, password: String) {
    send_command(
        tx,
        UiCommand::LoginPassword(LoginCredentials { username, password }),
    );
}

pub fn use_recovery_key(tx: &Tx, key: String) {
    if key.trim().is_empty() {
        return;
    }
    send_command(tx, UiCommand::UseRecoveryKey(RecoveryKey::new(key)));
}

pub fn export_room_keys(tx: &Tx, passphrase: String) {
    if passphrase.is_empty() {
        return;
    }
    send_command(
        tx,
        KeysCommand::ExportRoomKeys(KeyPassphrase::new(passphrase)),
    );
}

pub fn import_room_keys(tx: &Tx, passphrase: String) {
    if passphrase.is_empty() {
        return;
    }
    send_command(
        tx,
        KeysCommand::ImportRoomKeys(KeyPassphrase::new(passphrase)),
    );
}

pub fn kick_user(tx: &Tx, user_id: String, reason: String) {
    if user_id.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::KickUser {
            user_id: UserId::new(user_id),
            reason: membership_reason(reason),
        },
    );
}

pub fn ban_user(tx: &Tx, user_id: String, reason: String) {
    if user_id.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::BanUser {
            user_id: UserId::new(user_id),
            reason: membership_reason(reason),
        },
    );
}

fn member_of(room_id: String, user_id: String) -> Option<(RoomId, UserId)> {
    let room_id = optional_room(room_id)?;
    (!user_id.is_empty()).then(|| (room_id, UserId::new(user_id)))
}

pub fn open_member_info(tx: &Tx, room_id: String, user_id: String) {
    if let Some((room_id, user_id)) = member_of(room_id, user_id) {
        send_command(tx, UiCommand::OpenMemberInfo { room_id, user_id });
    }
}

pub fn open_role_menu(tx: &Tx, room_id: String, user_id: String) {
    if let Some((room_id, user_id)) = member_of(room_id, user_id) {
        send_command(tx, RoleCommand::OpenMenu { room_id, user_id });
    }
}

fn given_role(role: MemberRole) -> Option<GivenRole> {
    match role {
        MemberRole::Member => Some(GivenRole::Member),
        MemberRole::Moderator => Some(GivenRole::Moderator),
        MemberRole::Admin => Some(GivenRole::Admin),
        MemberRole::Owner => None,
    }
}

member_roles!(variant_named member_role_named MemberRole;);

pub fn give_role(tx: &Tx, room_id: String, user_id: String, role: &str) {
    let Some(given) = member_role_named(role).and_then(given_role) else {
        tracing::warn!(role, "ignoring a role nobody can give");
        return;
    };
    if let Some((room_id, user_id)) = member_of(room_id, user_id) {
        let give = RoleCommand::Give {
            room_id,
            user_id,
            role: given,
        };
        send_command(tx, give);
    }
}

pub fn leave_space(tx: &Tx, space_id: String, with_rooms: bool) {
    if space_id.is_empty() {
        return;
    }
    send_command(
        tx,
        DepartureCommand::LeaveSpace {
            space_id: RoomId::new(space_id),
            with_rooms,
        },
    );
}

pub fn rename_session(tx: &Tx, device_id: String, name: String) {
    if device_id.is_empty() || name.trim().is_empty() {
        return;
    }
    send_command(tx, AccountCommand::RenameSession { device_id, name });
}

pub fn open_account_page(tx: &Tx) {
    send_command(tx, AccountCommand::OpenAccountPage(AccountPage::Account));
}

pub fn open_sessions_page(tx: &Tx) {
    send_command(tx, AccountCommand::OpenAccountPage(AccountPage::Sessions));
}

pub fn change_password(tx: &Tx, password: String, sign_out_others: bool) {
    if password.is_empty() {
        return;
    }
    send_command(
        tx,
        AccountCommand::ChangePassword {
            password: AccountPassword::new(password),
            sign_out_others,
        },
    );
}

pub fn deactivate_account(tx: &Tx, erase: bool) {
    send_command(tx, AccountCommand::DeactivateAccount { erase });
}

pub fn answer_auth_password(tx: &Tx, password: String) {
    if password.is_empty() {
        return;
    }
    send_command(
        tx,
        AuthCommand::AnswerAuthPassword(AccountPassword::new(password)),
    );
}

pub fn move_space(tx: &Tx, from: usize, to: usize, reorder: impl FnOnce(usize, usize)) {
    if from == to {
        return;
    }
    reorder(from, to);
    send_command(tx, UiCommand::MoveSpace { from, to });
}

pub fn suggest_mentions(tx: &Tx, key: RoomKey, query: String, recent: Vec<String>) {
    let Some((room_id, _)) = key else {
        return;
    };
    send_command(
        tx,
        UiCommand::SuggestMentions {
            room_id,
            query,
            recent: recent.into_iter().map(UserId::new).collect(),
        },
    );
}

pub fn dismiss_unsent(tx: &Tx, submission: i32) {
    send_command(tx, UiCommand::DismissUnsent { submission });
}

notify_modes!(variant_named notify_mode_named NotifyMode;);

pub fn set_room_notify(tx: &Tx, room_id: String, mode: &str) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    let Some(mode) = notify_mode_named(mode) else {
        tracing::warn!(mode, "ignoring an unknown notification mode");
        return;
    };
    send_command(tx, UiCommand::SetRoomNotify { room_id, mode });
}

pub fn send_sticker(
    tx: &Tx,
    conversation: String,
    pack_id: String,
    shortcode: String,
    reply_to: String,
) {
    let Some(conversation) =
        conversation_of(conversation).filter(|_| !pack_id.is_empty() && !shortcode.is_empty())
    else {
        return;
    };
    send_command(
        tx,
        UiCommand::SendSticker {
            conversation,
            pack: PackId::new(pack_id),
            shortcode,
            reply_to: (!reply_to.is_empty()).then_some(reply_to),
        },
    );
}

pub fn open_thread(tx: &Tx, room_id: String, root: String, event_id: String) {
    let Some(room_id) = optional_room(room_id).filter(|_| !root.is_empty()) else {
        return;
    };
    let at = (!event_id.is_empty() && event_id != root).then_some(event_id);
    send_command(tx, ThreadCommand::Open { room_id, root, at });
}

pub fn close_thread(tx: &Tx, room_id: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    let place = place::left_in(&room_id);
    send_command(tx, ThreadCommand::Close { room_id, place });
}

pub fn pick_photo(tx: &Tx, conversation: String) {
    pick_attachment(tx, conversation, AttachmentPick::Media);
}

pub fn pick_document(tx: &Tx, conversation: String) {
    pick_attachment(tx, conversation, AttachmentPick::Document);
}

pub fn paste_attachment(tx: &Tx, conversation: String) -> bool {
    if conversation.is_empty() {
        return false;
    }
    let Some(media) = clipboard::pasted_media() else {
        return false;
    };
    pick_attachment(tx, conversation, AttachmentPick::Pasted(media));
    true
}

fn pick_attachment(tx: &Tx, conversation: String, pick: AttachmentPick) {
    if let Some(conversation) = conversation_of(conversation) {
        send_command(tx, UiCommand::PickAttachment { conversation, pick });
    }
}

room_kinds!(variant_named room_kind_named RoomKind;);

room_accesses!(variant_named room_access_named RoomAccess;);

#[allow(clippy::too_many_arguments)]
pub fn create_room(
    tx: &Tx,
    name: String,
    topic: String,
    address: String,
    kind: &str,
    access: &str,
    encrypted: bool,
    in_space: bool,
) {
    let (Some(kind), Some(access)) = (room_kind_named(kind), room_access_named(access)) else {
        tracing::warn!(kind, access, "the create dialog sent an unknown choice");
        return;
    };
    send_command(
        tx,
        UiCommand::CreateRoom(RoomDraft {
            kind,
            name,
            topic,
            access,
            address,
            encrypted,
            in_space,
        }),
    );
}

room_pictures!(variant_named room_picture_named RoomPicture;);

pub fn pick_room_picture(tx: &Tx, picture: &str) {
    let Some(picture) = room_picture_named(picture) else {
        tracing::warn!(picture, "ignoring a request to choose an unknown picture");
        return;
    };
    send_command(tx, RoomEditCommand::Pick(picture));
}

pub fn remove_room_picture(tx: &Tx, picture: &str) {
    let Some(picture) = room_picture_named(picture) else {
        tracing::warn!(picture, "ignoring a request to remove an unknown picture");
        return;
    };
    send_command(tx, RoomEditCommand::Remove(picture));
}

pub fn save_room_edit(tx: &Tx, room_id: String, name: String, topic: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(
        tx,
        RoomEditCommand::Save {
            room_id,
            name,
            topic,
        },
    );
}

room_edit_pages!(variant_named room_edit_page_named RoomEditPage;);

join_policies!(variant_named join_policy_named JoinPolicy;);

history_readers!(variant_named history_readers_named HistoryReaders;);

pub fn show_room_edit_page(tx: &Tx, page: &str) {
    let Some(page) = room_edit_page_named(page) else {
        tracing::warn!(
            page,
            "ignoring a request for an unknown page of the room's form"
        );
        return;
    };
    send_command(tx, RoomEditCommand::ShowPage(page));
}

pub fn choose_room_access(tx: &Tx, room_id: String, policy: &str) {
    let (Some(room_id), Some(policy)) = (optional_room(room_id), join_policy_named(policy)) else {
        tracing::warn!(
            policy,
            "ignoring a choice of who can join that names nothing known"
        );
        return;
    };
    send_command(tx, RoomEditCommand::Admit { room_id, policy });
}

pub fn admit_space(tx: &Tx, room_id: String, space_id: String, admitted: bool) {
    let (Some(room_id), Some(space_id)) = (optional_room(room_id), optional_room(space_id)) else {
        return;
    };
    send_command(
        tx,
        RoomEditCommand::AdmitSpace {
            room_id,
            space_id,
            admitted,
        },
    );
}

fn about_outsider(
    tx: &Tx,
    room_id: String,
    user_id: String,
    command: impl FnOnce(RoomId, UserId) -> OutsiderCommand,
) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, command(room_id, UserId::new(user_id)));
}

pub fn accept_join_request(tx: &Tx, room_id: String, user_id: String) {
    about_outsider(tx, room_id, user_id, |room_id, user_id| {
        OutsiderCommand::Accept { room_id, user_id }
    });
}

pub fn decline_join_request(tx: &Tx, room_id: String, user_id: String) {
    about_outsider(tx, room_id, user_id, |room_id, user_id| {
        OutsiderCommand::Decline { room_id, user_id }
    });
}

pub fn unban_person(tx: &Tx, room_id: String, user_id: String) {
    about_outsider(tx, room_id, user_id, |room_id, user_id| {
        OutsiderCommand::Unban { room_id, user_id }
    });
}

pub fn let_others_ask(tx: &Tx, room_id: String, others_ask: bool) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(
        tx,
        RoomEditCommand::LetOthersAsk {
            room_id,
            others_ask,
        },
    );
}

pub fn upgrade_room(tx: &Tx, room_id: String, invites_members: bool) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(
        tx,
        RoomEditCommand::Upgrade {
            room_id,
            invites_members,
        },
    );
}

pub fn add_room_address(tx: &Tx, room_id: String, typed: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, RoomEditCommand::AddAddress { room_id, typed });
}

pub fn publish_room_address(tx: &Tx, room_id: String, alias: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, RoomEditCommand::PublishAddress { room_id, alias });
}

pub fn make_main_address(tx: &Tx, room_id: String, alias: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, RoomEditCommand::MakeMainAddress { room_id, alias });
}

pub fn remove_room_address(tx: &Tx, room_id: String, alias: String) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, RoomEditCommand::RemoveAddress { room_id, alias });
}

pub fn list_room_in_directory(tx: &Tx, room_id: String, listed: bool) {
    let Some(room_id) = optional_room(room_id) else {
        return;
    };
    send_command(tx, RoomEditCommand::ListInDirectory { room_id, listed });
}

pub fn share_room_history(tx: &Tx, room_id: String, readers: &str) {
    let (Some(room_id), Some(readers)) = (optional_room(room_id), history_readers_named(readers))
    else {
        tracing::warn!(
            readers,
            "ignoring a choice of who can read the history that names nothing known"
        );
        return;
    };
    send_command(tx, RoomEditCommand::ShareHistory { room_id, readers });
}

permissions!(variant_named permission_named Permission;);

pub fn require_role(tx: &Tx, room_id: String, permission: &str, role: &str) {
    let (Some(room_id), Some(permission), Some(role)) = (
        optional_room(room_id),
        permission_named(permission),
        member_role_named(role),
    ) else {
        tracing::warn!(
            permission,
            role,
            "ignoring a permission or a role that names nothing known"
        );
        return;
    };
    send_command(
        tx,
        RoomEditCommand::RequireRole {
            room_id,
            permission,
            role,
        },
    );
}

pub fn open_link(tx: &Tx, url: String) {
    let Some(command) = link_command(url) else {
        tracing::debug!("ignoring a message link U2DM does not open");
        return;
    };
    send_command(tx, command);
}

pub fn link_command(url: impl AsRef<str>) -> Option<UiCommand> {
    let url = url.as_ref();
    match permalink::matrix_link(url) {
        Some(MatrixLink::User(user_id)) => Some(UiCommand::OpenUserInfo(user_id)),
        Some(MatrixLink::Room(link)) => Some(UiCommand::OpenRoomLink(link)),
        None => LauncherSafeUrl::message_link(url).map(|url| UiCommand::OpenLink { url }),
    }
}

pub fn open_external_link(tx: &Tx, url: impl AsRef<str>) {
    let Some(link) = permalink::matrix_link(url.as_ref()) else {
        tracing::info!("ignoring a link from outside U2DM that names nothing in Matrix");
        return;
    };
    send_command(tx, UiCommand::OpenExternalLink(link));
}

pub fn find_room(tx: &Tx, address: String) {
    if address.trim().is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::FindRoom(permalink::room_address_entry(address)),
    );
}

pub fn save_file(tx: &Tx, event_id: String, filename: String, mimetype: String) {
    if event_id.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::SaveFile {
            event_id,
            filename,
            mimetype: (!mimetype.is_empty()).then_some(mimetype),
        },
    );
}

picture_subjects!(variant_named picture_subject_named PictureSubject;);

pub fn view_picture(tx: &Tx, subject: &str) {
    let Some(subject) = picture_subject_named(subject) else {
        tracing::warn!(subject, "ignoring a request to view an unknown picture");
        return;
    };
    send_command(tx, UiCommand::ViewPicture { subject });
}

pub fn toggle_reaction(tx: &Tx, event_id: String, key: String) {
    if event_id.is_empty() || key.is_empty() {
        return;
    }
    send_command(tx, UiCommand::ToggleReaction { event_id, key });
}

pub fn react_with_emote(tx: &Tx, event_id: String, pack: String, shortcode: String) {
    if event_id.is_empty() || pack.is_empty() || shortcode.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::ReactWithEmote {
            event_id,
            pack: PackId::new(pack),
            shortcode,
        },
    );
}

pub fn set_pack_global(tx: &Tx, pack: String, global: bool) {
    if pack.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::SetPackGlobal {
            pack: PackId::new(pack),
            global,
        },
    );
}

pub fn vote_poll(tx: &Tx, event_id: String, answer_id: String) {
    if event_id.is_empty() || answer_id.is_empty() {
        return;
    }
    send_command(
        tx,
        UiCommand::VotePoll {
            event_id,
            answer_id,
        },
    );
}
