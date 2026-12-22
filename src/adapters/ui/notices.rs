use std::cell::RefCell;
use std::sync::Arc;

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::window::UserAttentionType;
use slint::{ComponentHandle, Window};

use super::backend::{UiBackend, in_event_loop};
use super::dto::preview_line;
use super::present::{ServiceKind, service_kind, service_target};
use super::props::{BoolProp, IntProp, StringProp, UiProps, send_command};
use super::router;
use super::standby::bring_back;
use crate::app::input::CommandSender;
use crate::commands::ui::UiCommand;
use crate::commands::view::{AppViewState, NotificationsView, ShownNotice};
use crate::domain::member_name::{NamedUser, isolated};
use crate::domain::message::MessagePreviewKind;
use crate::domain::push::{NoticeButton, NoticeContent};
use crate::domain::room::RoomId;
use crate::ports::notifier::{
    DesktopNotice, LabelledButton, NoticeAction, NoticeActivation, NoticeCategory, NoticeKey,
    NotifierPort, ReplyField,
};

thread_local! {
    static COMMANDS: RefCell<Option<CommandSender>> = const { RefCell::new(None) };
}

pub enum NoticeWords<'a> {
    Message {
        kind: MessagePreviewKind,
        body: &'a str,
        sender: &'a str,
        profile: &'a str,
    },
    HiddenMessage,
    Service {
        kind: ServiceKind,
        actor: &'a str,
        target: &'a str,
    },
    Invite {
        inviter: &'a str,
    },
    Ring {
        video: bool,
        caller: &'a str,
    },
}

pub fn apply_notifications<B: UiBackend>(
    w: &B::Window,
    last_view: Option<&AppViewState>,
    next: &NotificationsView,
    notifier: &dyn NotifierPort,
) {
    let last = last_view.map(|view| &view.notifications);
    if last.is_some_and(|last| Arc::ptr_eq(&last.shown, &next.shown)) {
        return;
    }
    let before = last.map_or(&[][..], |last| &last.shown[..]);
    for gone in before.iter().filter(|gone| !lists_room(&next.shown, gone)) {
        notifier.withdraw(&NoticeKey::Room(gone.notice.room_id.clone()));
    }
    let fresh: Vec<&ShownNotice> = next
        .shown
        .iter()
        .filter(|shown| !before.iter().any(|old| old.serial == shown.serial))
        .collect();
    for shown in &fresh {
        notifier.show(compose::<B>(w, shown));
    }
    if !fresh.is_empty() {
        let highlight = fresh.iter().any(|shown| shown.notice.tweaks.highlight);
        ask_for_attention(w.window(), highlight);
    }
}

fn lists_room(shown: &[ShownNotice], notice: &ShownNotice) -> bool {
    shown
        .iter()
        .any(|other| other.notice.room_id == notice.notice.room_id)
}

fn compose<B: UiBackend>(w: &B::Window, shown: &ShownNotice) -> DesktopNotice {
    let notice = &shown.notice;
    let body = match &notice.content {
        NoticeContent::Message {
            sender,
            profile,
            kind,
            body,
        } => {
            let preview = preview_line(body);
            let sender = sender.as_ref().map(NamedUser::shown).unwrap_or_default();
            let profile = profile.as_deref().map(isolated).unwrap_or_default();
            B::notification_text(
                w,
                &NoticeWords::Message {
                    kind: *kind,
                    body: &preview,
                    sender: &sender,
                    profile: &profile,
                },
            )
        }
        NoticeContent::HiddenMessage => B::notification_text(w, &NoticeWords::HiddenMessage),
        NoticeContent::Service { actor, event } => B::notification_text(
            w,
            &NoticeWords::Service {
                kind: service_kind(event),
                actor: &actor.shown(),
                target: &service_target(event),
            },
        ),
        NoticeContent::Invite { inviter } => B::notification_text(
            w,
            &NoticeWords::Invite {
                inviter: &inviter.as_ref().map(NamedUser::shown).unwrap_or_default(),
            },
        ),
        NoticeContent::ReplyNotSent => w.get_string(StringProp::NotificationReplyNotSent),
    };
    DesktopNotice {
        key: NoticeKey::Room(notice.room_id.clone()),
        summary: notice.room_name.clone(),
        body: body.to_string(),
        open_label: w.get_string(StringProp::NotificationOpenLabel).to_string(),
        buttons: shown
            .offer
            .buttons
            .iter()
            .map(|button| LabelledButton {
                button: *button,
                label: w.get_string(button_label(*button)).to_string(),
            })
            .collect(),
        reply: shown.offer.reply.then(|| ReplyField {
            label: w.get_string(StringProp::NotificationReplyLabel).to_string(),
            placeholder: w
                .get_string(StringProp::NotificationReplyPlaceholder)
                .to_string(),
            send_label: w.get_string(StringProp::NotificationSendLabel).to_string(),
        }),
        category: if notice.is_refused_reply() {
            NoticeCategory::Failed
        } else {
            NoticeCategory::Received
        },
        sound: notice.tweaks.sound,
    }
}

pub const fn button_label(button: NoticeButton) -> StringProp {
    match button {
        NoticeButton::MarkRead => StringProp::NotificationMarkReadLabel,
        NoticeButton::AcceptInvite => StringProp::NotificationAcceptLabel,
        NoticeButton::DeclineInvite => StringProp::NotificationDeclineLabel,
        NoticeButton::JoinCall { .. } => StringProp::NotificationJoinCallLabel,
        NoticeButton::OpenKeyring => StringProp::KeyringReminderButton,
    }
}

fn ask_for_attention(window: &Window, highlight: bool) {
    let attention = if highlight {
        UserAttentionType::Critical
    } else {
        UserAttentionType::Informational
    };
    let asked = window
        .with_winit_window(|winit| winit.request_user_attention(Some(attention)))
        .is_some();
    tracing::debug!(highlight, asked, "asked for the user's attention");
}

pub fn install_commands(commands: &CommandSender) {
    COMMANDS.set(Some(commands.clone()));
}

pub fn follow_activations<B: UiBackend>(window: &B::Window, notifier: &dyn NotifierPort) {
    notifier.on_activation(Arc::new(in_event_loop::<B, NoticeActivation>(
        window,
        "a notification click",
        |window, activation| act_on_notification::<B>(window, &activation),
    )));
}

pub fn act_on_notification<B: UiBackend>(window: &B::Window, activation: &NoticeActivation) {
    let token = activation.token.as_deref();
    match &activation.key {
        NoticeKey::Room(room_id) => {
            act_on_room::<B>(window, room_id, token, &activation.action);
        }
        NoticeKey::Keyring => act_on_reminder::<B>(window, token, &activation.action),
    }
}

fn act_on_room<B: UiBackend>(
    window: &B::Window,
    room_id: &RoomId,
    token: Option<&str>,
    action: &NoticeAction,
) {
    match action {
        NoticeAction::Open => open_from_notification::<B>(window, room_id, token),
        NoticeAction::Answer => {
            open_from_notification::<B>(window, room_id, token);
            answer_from_notification(window, room_id);
        }
        NoticeAction::Decline => decline_from_notification(window, room_id),
        NoticeAction::Pressed(button) => press_button::<B>(window, room_id, token, *button),
        NoticeAction::Reply(text) => reply_in_place(room_id, text),
    }
}

fn act_on_reminder<B: UiBackend>(window: &B::Window, token: Option<&str>, action: &NoticeAction) {
    tracing::debug!(
        ?action,
        token = token.is_some(),
        "the keyring's notification was answered"
    );
    match action {
        NoticeAction::Open => bring_back::<B>(window, token),
        NoticeAction::Pressed(_) => command_in_place(router::open_keyring),
        NoticeAction::Answer | NoticeAction::Decline | NoticeAction::Reply(_) => {}
    }
}

fn press_button<B: UiBackend>(
    window: &B::Window,
    room_id: &RoomId,
    token: Option<&str>,
    button: NoticeButton,
) {
    tracing::debug!(%room_id, ?button, "a notification's button was pressed");
    let room = room_id.to_string();
    match button {
        NoticeButton::MarkRead => {
            command_in_place(|commands| router::mark_room_read(commands, room));
        }
        NoticeButton::AcceptInvite => {
            command_in_place(|commands| router::accept_invite(commands, room));
        }
        NoticeButton::DeclineInvite => {
            command_in_place(|commands| router::decline_invite(commands, room));
        }
        NoticeButton::JoinCall { video } => {
            join_from_notification::<B>(window, room_id, token, video);
        }
        NoticeButton::OpenKeyring => command_in_place(router::open_keyring),
    }
}

fn reply_in_place(room_id: &RoomId, text: &str) {
    let body = text.trim();
    if body.is_empty() {
        tracing::debug!(%room_id, "ignoring an empty reply from a notification");
        return;
    }
    tracing::debug!(%room_id, "a notification was replied to");
    command_in_place(|commands| {
        send_command(
            commands,
            UiCommand::ReplyFromNotification {
                room_id: room_id.clone(),
                body: body.to_owned(),
            },
        );
    });
}

fn command_in_place(send: impl FnOnce(&CommandSender)) {
    COMMANDS.with_borrow(|commands| {
        let Some(commands) = commands else {
            tracing::debug!("no command channel takes a notification's answer yet");
            return;
        };
        send(commands);
    });
}

fn answer_from_notification(window: &impl UiProps, room_id: &RoomId) {
    tracing::debug!(%room_id, "a ringing notification was answered");
    window.set_text(StringProp::CallRoom, room_id.as_ref());
    window.bump(IntProp::CallAnswers);
}

fn decline_from_notification(window: &impl UiProps, room_id: &RoomId) {
    tracing::debug!(%room_id, "a ringing notification was declined");
    window.set_text(StringProp::CallRoom, room_id.as_ref());
    window.bump(IntProp::CallDeclines);
}

fn open_from_notification<B: UiBackend>(window: &B::Window, room_id: &RoomId, token: Option<&str>) {
    tracing::debug!(%room_id, token = token.is_some(), "a notification was clicked");
    bring_back::<B>(window, token);
    window.set_text(StringProp::NotificationRoom, room_id.as_ref());
    window.bump(IntProp::NotificationOpens);
    window.window().request_redraw();
}

fn join_from_notification<B: UiBackend>(
    window: &B::Window,
    room_id: &RoomId,
    token: Option<&str>,
    video: bool,
) {
    tracing::debug!(%room_id, video, token = token.is_some(), "a notification's call is joined");
    bring_back::<B>(window, token);
    window.set_text(StringProp::NotificationRoom, room_id.as_ref());
    window.set_bool(BoolProp::NotificationVideo, video);
    window.bump(IntProp::NotificationJoins);
    window.window().request_redraw();
}
