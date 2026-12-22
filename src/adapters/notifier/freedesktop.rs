use std::collections::HashMap;
use std::future;
use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use tokio::sync::mpsc;
use tracing::field::{self, DisplayValue};
use zbus::message::Message;
use zbus::zvariant::Value;
use zbus::{Connection, Proxy};

use crate::config::{APP_ID, APP_NAME};
use crate::domain::push::NoticeButton;
use crate::domain::room::RoomId;
use crate::ports::notifier::{
    ActivationSink, DesktopNotice, NoticeAction, NoticeActivation, NoticeCategory, NoticeKey,
    NotifierPort, RingNotice,
};

const SERVICE: &str = "org.freedesktop.Notifications";
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";
const CATEGORY: &str = "im.received";
const FAILURE_CATEGORY: &str = "im.error";
const GENERAL_CATEGORY: &str = "im";
const RING_CATEGORY: &str = "call.incoming";
const MESSAGE_SOUND: &str = "message-new-instant";
const RING_SOUND: &str = "phone-incoming-call";
const DEFAULT_ACTION: &str = "default";
const DECLINE_ACTION: &str = "decline";
const ANSWER_ACTION: &str = "answer";
const MARK_READ_ACTION: &str = "mark-read";
const ACCEPT_INVITE_ACTION: &str = "accept-invite";
const DECLINE_INVITE_ACTION: &str = "decline-invite";
const JOIN_CALL_ACTION: &str = "join-call";
const OPEN_KEYRING_ACTION: &str = "open-keyring";
const INLINE_REPLY: &str = "inline-reply";
const REPLY_PLACEHOLDER_HINT: &str = "x-kde-reply-placeholder-text";
const REPLY_SUBMIT_HINT: &str = "x-kde-reply-submit-button-text";
const BODY_MARKUP: &str = "body-markup";
const NORMAL_URGENCY: u8 = 1;
const CRITICAL_URGENCY: u8 = 2;
const SERVER_DEFAULT_TIMEOUT: i32 = -1;
const NEVER_EXPIRES: i32 = 0;
const NO_ICON: &str = "";
const NOTHING_REPLACED: u32 = 0;
const ACTIVATION_TOKEN: &str = "ActivationToken";
const ACTION_INVOKED: &str = "ActionInvoked";
const NOTIFICATION_CLOSED: &str = "NotificationClosed";
const NOTIFICATION_REPLIED: &str = "NotificationReplied";

enum Request {
    Show(DesktopNotice),
    Withdraw(NoticeKey),
    WithdrawAll,
    Ring(RingNotice),
    StopRinging(RoomId),
    Follow(ActivationSink),
}

pub(super) struct FreedesktopNotifier {
    requests: mpsc::UnboundedSender<Request>,
}

impl FreedesktopNotifier {
    pub(super) fn new() -> Self {
        let (requests, requests_rx) = mpsc::unbounded_channel();
        tokio::spawn(serve(requests_rx));
        Self { requests }
    }

    fn ask(&self, request: Request) {
        if self.requests.send(request).is_err() {
            tracing::debug!("the desktop notification worker is gone");
        }
    }
}

impl NotifierPort for FreedesktopNotifier {
    fn show(&self, notice: DesktopNotice) {
        self.ask(Request::Show(notice));
    }

    fn withdraw(&self, key: &NoticeKey) {
        self.ask(Request::Withdraw(key.clone()));
    }

    fn withdraw_all(&self) {
        self.ask(Request::WithdrawAll);
    }

    fn ring(&self, notice: RingNotice) {
        self.ask(Request::Ring(notice));
    }

    fn stop_ringing(&self, key: &RoomId) {
        self.ask(Request::StopRinging(key.clone()));
    }

    fn on_activation(&self, sink: ActivationSink) {
        self.ask(Request::Follow(sink));
    }
}

enum Signal {
    Token { id: u32, token: String },
    Invoked { id: u32, action: String },
    Replied { id: u32, text: String },
    Closed { id: u32 },
}

type Signals = Pin<Box<dyn Stream<Item = Signal> + Send>>;

#[derive(Clone, Copy)]
struct Capabilities {
    markup: bool,
    inline_reply: bool,
}

enum Bus {
    Unopened,
    Open {
        proxy: Proxy<'static>,
        capabilities: Capabilities,
    },
    Unavailable,
}

#[derive(Default)]
struct Offered {
    buttons: Vec<NoticeButton>,
    reply: bool,
}

#[derive(Default)]
struct Shown {
    ids: HashMap<NoticeKey, u32>,
    keys: HashMap<u32, NoticeKey>,
    tokens: HashMap<u32, String>,
    offers: HashMap<u32, Offered>,
}

impl Shown {
    fn replaced_by(&self, key: &NoticeKey) -> u32 {
        self.ids.get(key).copied().unwrap_or(NOTHING_REPLACED)
    }

    fn record(&mut self, key: NoticeKey, id: u32, offered: Offered) {
        if let Some(previous) = self.ids.insert(key.clone(), id)
            && previous != id
        {
            self.drop_id(previous);
        }
        self.keys.insert(id, key);
        self.offers.insert(id, offered);
    }

    fn take(&mut self, key: &NoticeKey) -> Option<u32> {
        let id = self.ids.remove(key)?;
        self.drop_id(id);
        Some(id)
    }

    fn forget(&mut self, id: u32) {
        if let Some(key) = self.keys.get(&id)
            && self.ids.get(key) == Some(&id)
        {
            self.ids.remove(key);
        }
        self.drop_id(id);
    }

    fn drop_id(&mut self, id: u32) {
        self.keys.remove(&id);
        self.tokens.remove(&id);
        self.offers.remove(&id);
    }

    fn pressed(&self, id: u32, action_key: &str) -> Option<NoticeAction> {
        if action_key == DEFAULT_ACTION {
            return Some(NoticeAction::Open);
        }
        self.offers
            .get(&id)?
            .buttons
            .iter()
            .find(|button| button_action(**button) == action_key)
            .map(|button| NoticeAction::Pressed(*button))
    }

    fn takes_reply(&self, id: u32) -> bool {
        self.offers.get(&id).is_some_and(|offered| offered.reply)
    }
}

struct Worker {
    bus: Bus,
    shown: Shown,
    rings: Shown,
    sink: Option<ActivationSink>,
    signals: Option<Signals>,
}

async fn serve(mut requests: mpsc::UnboundedReceiver<Request>) {
    let mut worker = Worker {
        bus: Bus::Unopened,
        shown: Shown::default(),
        rings: Shown::default(),
        sink: None,
        signals: None,
    };
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                Some(request) => worker.handle(request).await,
                None => return,
            },
            signal = next_signal(&mut worker.signals) => match signal {
                Some(signal) => worker.signalled(signal),
                None => worker.signals = None,
            },
        }
    }
}

async fn next_signal(signals: &mut Option<Signals>) -> Option<Signal> {
    match signals.as_mut() {
        Some(signals) => signals.next().await,
        None => future::pending().await,
    }
}

impl Worker {
    async fn handle(&mut self, request: Request) {
        match request {
            Request::Show(notice) => self.show(notice).await,
            Request::Withdraw(key) => {
                if let Some(id) = self.shown.take(&key) {
                    self.close(id).await;
                }
            }
            Request::WithdrawAll => {
                let ids: Vec<u32> = self
                    .shown
                    .keys
                    .keys()
                    .chain(self.rings.keys.keys())
                    .copied()
                    .collect();
                self.shown = Shown::default();
                self.rings = Shown::default();
                for id in ids {
                    self.close(id).await;
                }
            }
            Request::Ring(notice) => self.ring(notice).await,
            Request::StopRinging(key) => {
                if let Some(id) = self.rings.take(&NoticeKey::Room(key)) {
                    self.close(id).await;
                }
            }
            Request::Follow(sink) => self.sink = Some(sink),
        }
    }

    async fn open(&mut self) {
        if matches!(self.bus, Bus::Open { .. }) {
            return;
        }
        self.bus = match connect().await {
            Ok(bus) => bus,
            Err(e) => {
                self.report_unavailable(&e);
                Bus::Unavailable
            }
        };
    }

    fn report_unavailable(&self, e: &zbus::Error) {
        if matches!(self.bus, Bus::Unavailable) {
            tracing::debug!("desktop notifications are still unavailable: {e}");
        } else {
            tracing::warn!("desktop notifications are unavailable: {e}");
        }
    }

    async fn show(&mut self, notice: DesktopNotice) {
        self.open().await;
        let Bus::Open {
            proxy,
            capabilities,
        } = &self.bus
        else {
            return;
        };
        let replaces = self.shown.replaced_by(&notice.key);
        let shown = notify(proxy, &notice, replaces, *capabilities).await;
        match shown {
            Ok(id) => {
                let offered = Offered {
                    buttons: notice
                        .buttons
                        .iter()
                        .map(|offered| offered.button)
                        .collect(),
                    reply: notice.reply.is_some() && capabilities.inline_reply,
                };
                tracing::debug!(
                    room_id = room_of(&notice.key),
                    id,
                    replaces,
                    sound = notice.sound,
                    buttons = offered.buttons.len(),
                    reply = offered.reply,
                    "showed a desktop notification"
                );
                self.shown.record(notice.key, id, offered);
                self.follow_signals().await;
            }
            Err(e) => tracing::warn!("a desktop notification could not be shown: {e}"),
        }
    }

    async fn ring(&mut self, notice: RingNotice) {
        self.open().await;
        let key = NoticeKey::Room(notice.key.clone());
        let Bus::Open {
            proxy,
            capabilities,
        } = &self.bus
        else {
            return;
        };
        let replaces = self.rings.replaced_by(&key);
        match notify_ring(proxy, &notice, replaces, capabilities.markup).await {
            Ok(id) => {
                tracing::debug!(room_id = %notice.key, id, replaces, sound = notice.sound, "showed a ringing notification");
                self.rings.record(key, id, Offered::default());
                self.follow_signals().await;
            }
            Err(e) => tracing::warn!("a ringing notification could not be shown: {e}"),
        }
    }

    async fn close(&mut self, id: u32) {
        let Bus::Open { proxy, .. } = &self.bus else {
            return;
        };
        let closed: zbus::Result<()> = proxy.call("CloseNotification", &(id,)).await;
        match closed {
            Ok(()) => tracing::debug!(id, "withdrew a desktop notification"),
            Err(e) => tracing::debug!(id, "a desktop notification could not be withdrawn: {e}"),
        }
    }

    async fn follow_signals(&mut self) {
        if self.signals.is_some() {
            return;
        }
        let Bus::Open { proxy, .. } = &self.bus else {
            return;
        };
        match proxy.receive_all_signals().await {
            Ok(messages) => {
                self.signals = Some(Box::pin(
                    messages.filter_map(|message| future::ready(signal_of(&message))),
                ));
            }
            Err(e) => tracing::debug!("not following notification clicks: {e}"),
        }
    }

    fn signalled(&mut self, signal: Signal) {
        match signal {
            Signal::Token { id, token } => {
                if self.shown.keys.contains_key(&id) {
                    self.shown.tokens.insert(id, token);
                } else if self.rings.keys.contains_key(&id) {
                    self.rings.tokens.insert(id, token);
                }
            }
            Signal::Invoked { id, action } => self.invoked(id, &action),
            Signal::Replied { id, text } => self.replied(id, text),
            Signal::Closed { id } => {
                self.shown.forget(id);
                self.rings.forget(id);
            }
        }
    }

    fn replied(&self, id: u32, text: String) {
        let Some(key) = self.shown.keys.get(&id).cloned() else {
            return;
        };
        if !self.shown.takes_reply(id) {
            tracing::debug!(
                room_id = room_of(&key),
                id,
                "ignoring a reply to a notification that asked for none"
            );
            return;
        }
        tracing::debug!(
            room_id = room_of(&key),
            id,
            "a desktop notification was replied to"
        );
        if let Some(sink) = &self.sink {
            sink(NoticeActivation {
                key,
                token: None,
                action: NoticeAction::Reply(text),
            });
        }
    }

    fn invoked(&mut self, id: u32, action_key: &str) {
        let rings = self.rings.keys.contains_key(&id);
        let shown = if rings {
            &mut self.rings
        } else {
            &mut self.shown
        };
        let Some(key) = shown.keys.get(&id).cloned() else {
            return;
        };
        let action = if rings {
            ring_action(action_key)
        } else {
            shown.pressed(id, action_key)
        };
        let Some(action) = action else {
            tracing::debug!(
                room_id = room_of(&key),
                id,
                action_key,
                "ignoring an action the notification does not offer"
            );
            return;
        };
        let token = shown.tokens.remove(&id);
        tracing::debug!(
            room_id = room_of(&key),
            id,
            ?action,
            token = token.is_some(),
            "a desktop notification was clicked"
        );
        if let Some(sink) = &self.sink {
            sink(NoticeActivation { key, token, action });
        }
    }
}

fn room_of(key: &NoticeKey) -> Option<DisplayValue<&RoomId>> {
    key.room().map(field::display)
}

async fn connect() -> zbus::Result<Bus> {
    let connection = Connection::session().await?;
    let proxy = Proxy::new_owned(connection, SERVICE, OBJECT_PATH, INTERFACE).await?;
    let advertised: Vec<String> = proxy.call("GetCapabilities", &()).await?;
    let capabilities = Capabilities {
        markup: advertised
            .iter()
            .any(|capability| capability == BODY_MARKUP),
        inline_reply: advertised
            .iter()
            .any(|capability| capability == INLINE_REPLY),
    };
    tracing::debug!(
        markup = capabilities.markup,
        inline_reply = capabilities.inline_reply,
        "connected to the desktop notification server"
    );
    Ok(Bus::Open {
        proxy,
        capabilities,
    })
}

async fn notify(
    proxy: &Proxy<'static>,
    notice: &DesktopNotice,
    replaces: u32,
    capabilities: Capabilities,
) -> zbus::Result<u32> {
    let reply = notice.reply.as_ref().filter(|_| capabilities.inline_reply);
    let mut actions = vec![DEFAULT_ACTION, notice.open_label.as_str()];
    for offered in &notice.buttons {
        actions.extend([button_action(offered.button), offered.label.as_str()]);
    }
    let mut hints = hints(
        NORMAL_URGENCY,
        category_of(notice.category),
        notice.sound.then_some(MESSAGE_SOUND),
    );
    if let Some(reply) = reply {
        actions.extend([INLINE_REPLY, reply.label.as_str()]);
        hints.insert(
            REPLY_PLACEHOLDER_HINT,
            Value::from(reply.placeholder.clone()),
        );
        hints.insert(REPLY_SUBMIT_HINT, Value::from(reply.send_label.clone()));
    }
    let call = NotifyCall {
        replaces,
        summary: &notice.summary,
        body: &shown_body(&notice.body, capabilities.markup),
        actions: &actions,
        hints,
        timeout: SERVER_DEFAULT_TIMEOUT,
    };
    call.send(proxy).await
}

const fn category_of(category: NoticeCategory) -> &'static str {
    match category {
        NoticeCategory::Received => CATEGORY,
        NoticeCategory::Failed => FAILURE_CATEGORY,
        NoticeCategory::General => GENERAL_CATEGORY,
    }
}

const fn button_action(button: NoticeButton) -> &'static str {
    match button {
        NoticeButton::MarkRead => MARK_READ_ACTION,
        NoticeButton::AcceptInvite => ACCEPT_INVITE_ACTION,
        NoticeButton::DeclineInvite => DECLINE_INVITE_ACTION,
        NoticeButton::JoinCall { .. } => JOIN_CALL_ACTION,
        NoticeButton::OpenKeyring => OPEN_KEYRING_ACTION,
    }
}

fn ring_action(action: &str) -> Option<NoticeAction> {
    match action {
        DEFAULT_ACTION => Some(NoticeAction::Open),
        DECLINE_ACTION => Some(NoticeAction::Decline),
        ANSWER_ACTION => Some(NoticeAction::Answer),
        _ => None,
    }
}

async fn notify_ring(
    proxy: &Proxy<'static>,
    notice: &RingNotice,
    replaces: u32,
    markup: bool,
) -> zbus::Result<u32> {
    let mut actions = vec![
        DEFAULT_ACTION,
        notice.open_label.as_str(),
        DECLINE_ACTION,
        notice.decline_label.as_str(),
    ];
    if let Some(answer_label) = &notice.answer_label {
        actions.extend([ANSWER_ACTION, answer_label.as_str()]);
    }
    let call = NotifyCall {
        replaces,
        summary: &notice.summary,
        body: &shown_body(&notice.body, markup),
        actions: &actions,
        hints: hints(
            CRITICAL_URGENCY,
            RING_CATEGORY,
            notice.sound.then_some(RING_SOUND),
        ),
        timeout: NEVER_EXPIRES,
    };
    call.send(proxy).await
}

struct NotifyCall<'a> {
    replaces: u32,
    summary: &'a str,
    body: &'a str,
    actions: &'a [&'a str],
    hints: HashMap<&'static str, Value<'static>>,
    timeout: i32,
}

impl NotifyCall<'_> {
    async fn send(self, proxy: &Proxy<'static>) -> zbus::Result<u32> {
        proxy
            .call(
                "Notify",
                &(
                    APP_NAME,
                    self.replaces,
                    NO_ICON,
                    self.summary,
                    self.body,
                    self.actions,
                    self.hints,
                    self.timeout,
                ),
            )
            .await
    }
}

fn shown_body(body: &str, markup: bool) -> String {
    if markup {
        escape_markup(body)
    } else {
        body.to_owned()
    }
}

fn hints(
    urgency: u8,
    category: &'static str,
    sound: Option<&'static str>,
) -> HashMap<&'static str, Value<'static>> {
    let mut hints = HashMap::new();
    hints.insert("urgency", Value::U8(urgency));
    hints.insert("category", Value::from(category));
    hints.insert("desktop-entry", Value::from(APP_ID));
    match sound {
        Some(sound) => hints.insert("sound-name", Value::from(sound)),
        None => hints.insert("suppress-sound", Value::Bool(true)),
    };
    hints
}

fn signal_of(message: &Message) -> Option<Signal> {
    let header = message.header();
    let member = header.member()?;
    let body = message.body();
    match member.as_str() {
        ACTIVATION_TOKEN => body
            .deserialize::<(u32, String)>()
            .ok()
            .map(|(id, token)| Signal::Token { id, token }),
        ACTION_INVOKED => body
            .deserialize::<(u32, String)>()
            .ok()
            .map(|(id, action)| Signal::Invoked { id, action }),
        NOTIFICATION_REPLIED => body
            .deserialize::<(u32, String)>()
            .ok()
            .map(|(id, text)| Signal::Replied { id, text }),
        NOTIFICATION_CLOSED => body
            .deserialize::<(u32, u32)>()
            .ok()
            .map(|(id, _)| Signal::Closed { id }),
        _ => None,
    }
}

fn escape_markup(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}
