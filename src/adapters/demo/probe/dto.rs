mod account;
mod calls;
mod people;
mod rooms;
mod settings;
mod timeline;

use u2dm_probe::view::{MessageDto, ToastDto, ViewDto};

use self::account::{account, connection, encryption, identity_alert, keyring, lifecycle, logout};
use self::calls::call;
use self::people::{mentions, presence, readers, typing, user_info};
use self::rooms::{
    create_room, directory, invite_people, invite_sheet, leave_space, outsiders, removal_sheet,
    role_menu, room_edit, room_info, room_log, room_menu, room_preview, space_index, upgrade,
    upgrade_invites,
};
use self::settings::{sending_profiles, settings, standby};
use self::timeline::{
    attachment, audio, event_source, image_copy, image_packs, link, notifications, pagination,
    pinned, threads, unseen_mentions, unsent, viewer,
};
use super::names;
use crate::commands::messages::UserMessage;
use crate::commands::view::{AppViewState, Toast};

pub fn view(source: &AppViewState) -> ViewDto {
    ViewDto {
        lifecycle: lifecycle(&source.lifecycle),
        keyring: keyring(&source.keyring),
        connection: connection(&source.connection),
        directory: directory(&source.directory, &source.room_banners),
        space_index: space_index(&source.space_index),
        invite: invite_sheet(&source.invite),
        removal: removal_sheet(&source.removal),
        leave_space: leave_space(&source.leave_space),
        room_preview: room_preview(&source.room_preview),
        create_room: create_room(&source.create_room),
        invite_people: invite_people(&source.invite_people),
        room_info: room_info(&source.room_info, &source.room_banners),
        room_edit: source.room_edit.as_ref().map(room_edit),
        outsiders: outsiders(&source.outsiders),
        room_menu: source.room_menu.as_ref().map(room_menu),
        user_info: user_info(&source.user_info),
        role_menu: source.role_menu.as_ref().map(role_menu),
        pagination: pagination(source.pagination),
        pinned: pinned(&source.pinned),
        threads: threads(&source.threads),
        unseen_mentions: unseen_mentions(&source.unseen_mentions),
        image_packs: image_packs(&source.image_packs),
        attachment: attachment(&source.attachment),
        viewer: source.viewer.as_ref().map(viewer),
        image_copy: image_copy(source.image_copy),
        audio: audio(&source.audio),
        unsent: source.unsent.as_ref().map(unsent),
        identity_alert: identity_alert(&source.identity_alert),
        upgrade: upgrade(&source.upgrade),
        upgrade_invites: upgrade_invites(&source.upgrade_invites),
        typing: typing(&source.typing),
        sending_profiles: sending_profiles(&source.sending_profiles),
        presence: presence(&source.presence),
        call: call(&source.call),
        notifications: notifications(&source.notifications),
        encryption: encryption(&source.encryption),
        account: account(&source.account),
        settings: settings(&source.settings),
        standby: standby(source.standby),
        logout: logout(source.logout),
        toast: toast(&source.toast),
        message_link: link(&source.message_link),
        room_link: link(&source.room_link),
        source: event_source(&source.source),
        readers: readers(&source.readers),
        mentions: mentions(&source.mentions),
        room_log: source.room_log.as_ref().map(room_log),
    }
}

fn message(source: &UserMessage) -> MessageDto {
    MessageDto {
        kind: names::user_message_kind(source.kind).to_owned(),
        detail: source.detail.clone(),
    }
}

fn toast(source: &Toast) -> ToastDto {
    match source {
        Toast::None => ToastDto {
            kind: "none".to_owned(),
            detail: None,
        },
        Toast::Error(message) => ToastDto {
            kind: names::user_message_kind(message.kind).to_owned(),
            detail: Some(message.detail.clone()),
        },
        Toast::FileSaved(path) => ToastDto {
            kind: "file-saved".to_owned(),
            detail: Some(path.clone()),
        },
    }
}
