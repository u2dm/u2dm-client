mod call;
mod timeline;

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalSize, Model, Timer, TimerMode};
use tokio::sync::oneshot;
use u2dm_probe::timeline::{
    AudioDump, MessagePermissionsDump, PinnedDump, PlaceDump, PollPermissionsDump, RoomLogDump,
    RoomMenuDump, TimelineDump, TrayDump, ViewerDump, WindowDump,
};

use self::call::call_view;
use self::timeline::timeline_row;
use super::backend::{UiBackend, in_event_loop};
use super::decode::playing_animations;
use super::fields::LogLineFields;
use super::props::{BoolProp, EnumProp, IntProp, StringProp, UiProps};
use super::tray::shown_tray;
use super::{activity, audio, call_window, context_press, touchpad_pinch, viewer};
use crate::ports::tray::{TrayLook, TrayStatus};

fn tray_dump(look: Option<TrayLook>) -> TrayDump {
    TrayDump {
        shown: look.is_some(),
        needs_attention: look
            .as_ref()
            .is_some_and(|look| look.status == TrayStatus::NeedsAttention),
        tooltip: look.map(|look| look.tooltip).unwrap_or_default(),
    }
}

type Requester = Box<dyn Fn(oneshot::Sender<TimelineDump>) + Send + Sync>;

static REQUESTER: OnceLock<Requester> = OnceLock::new();

fn install(requester: Requester) {
    if REQUESTER.set(requester).is_err() {
        tracing::debug!("the timeline dump was already installed");
    }
}

#[derive(Clone, Copy)]
pub enum Poke {
    ToggleAudio,
    SeekAudio(Duration),
    WindowFocus(bool),
    WindowSize(f32, f32),
    UserActivity(bool),
    SwipeTravel(i32),
    TouchpadPinch(i32),
    ContextPress,
    CloseWindow,
    CloseCallWindow,
}

type Poker = Box<dyn Fn(Poke) + Send + Sync>;

static POKER: OnceLock<Poker> = OnceLock::new();

fn install_pokes(poker: Poker) {
    if POKER.set(poker).is_err() {
        tracing::debug!("the probe pokes were already installed");
    }
}

pub fn poke(poke: Poke) -> bool {
    POKER.get().is_some_and(|poker| {
        poker(poke);
        true
    })
}

pub fn request() -> Option<oneshot::Receiver<TimelineDump>> {
    let requester = REQUESTER.get()?;
    let (tx, rx) = oneshot::channel();
    requester(tx);
    Some(rx)
}

thread_local! {
    static PAINTER: Timer = Timer::default();
}

pub fn paint_every<B: UiBackend>(window: &B::Window, period: Duration) {
    let main = window.as_weak();
    PAINTER.with(|painter| {
        painter.start(TimerMode::Repeated, period, move || {
            if let Some(main) = main.upgrade() {
                paint_if_shown(main.window());
            }
            if let Some(call) = B::call_window() {
                paint_if_shown(call.window());
            }
        });
    });
}

fn paint_if_shown(window: &slint::Window) {
    if window.is_visible() {
        drop(window.take_snapshot());
    }
}

pub fn install_probe<B: UiBackend>(window: &B::Window) {
    install(Box::new(in_event_loop::<B, oneshot::Sender<TimelineDump>>(
        window,
        "the timeline dump",
        |window, reply| drop(reply.send(collect::<B>(window))),
    )));
    install_pokes(Box::new(in_event_loop::<B, Poke>(
        window,
        "a probe poke",
        apply_poke::<B>,
    )));
}

fn apply_poke<B: UiBackend>(window: &B::Window, poke: Poke) {
    match poke {
        Poke::ToggleAudio => audio::toggle(window),
        Poke::SeekAudio(position) => audio::seek(window, position),
        Poke::WindowFocus(focused) => {
            window.set_bool(BoolProp::WindowFocused, focused);
            window.window().request_redraw();
        }
        Poke::WindowSize(width, height) => {
            window.window().set_size(LogicalSize::new(width, height));
        }
        Poke::UserActivity(active) => activity::report(window, active),
        Poke::SwipeTravel(px) => window.set_int(IntProp::SwipeTravel, px),
        Poke::TouchpadPinch(permille) => touchpad_pinch::publish::<B>(window, permille),
        Poke::ContextPress => context_press::announce(window),
        Poke::CloseWindow => window.window().dispatch_event(WindowEvent::CloseRequested),
        Poke::CloseCallWindow => call_window::request_close::<B>(),
    }
}

fn collect<B: UiBackend>(window: &B::Window) -> TimelineDump {
    let rows = B::with_timeline(|model| {
        model
            .iter()
            .enumerate()
            .map(|(index, entry)| timeline_row::<B>(index, &entry))
            .collect()
    });
    TimelineDump {
        window: WindowDump {
            visible: window.window().is_visible(),
            focused: window.get_bool(BoolProp::WindowFocused),
            active: window.get_bool(BoolProp::WindowActive),
            tray: tray_dump(shown_tray()),
        },
        selected_room_id: window.get_string(StringProp::SelectedRoomId).to_string(),
        selected_room_name: window.get_string(StringProp::SelectedRoomName).to_string(),
        selected_room_encrypted: window.get_bool(BoolProp::SelectedRoomEncrypted),
        selected_room_readable_by_anyone: window.get_bool(BoolProp::SelectedRoomReadableByAnyone),
        poll_permissions: PollPermissionsDump {
            vote: window.get_bool(BoolProp::MayVote),
            end: window.get_bool(BoolProp::MayEndPolls),
            start: window.get_bool(BoolProp::MayStartPolls),
        },
        message_permissions: MessagePermissionsDump {
            send_messages: window.get_bool(BoolProp::MaySendMessages),
            react: window.get_bool(BoolProp::MayReact),
            send_stickers: window.get_bool(BoolProp::MaySendStickers),
            delete_own: window.get_bool(BoolProp::MayDeleteOwn),
            delete_others: window.get_bool(BoolProp::MayDeleteOthers),
            pin: window.get_bool(BoolProp::MayPin),
        },
        conversation: window.get_string(StringProp::Conversation).to_string(),
        thread_root: window.get_string(StringProp::ThreadRoot).to_string(),
        status: window.get_enum(EnumProp::TimelineState).to_string(),
        generation: window.get_int(IntProp::SelectedGeneration),
        timeline_token: window.get_int(IntProp::TimelineToken),
        prepend_token: window.get_int(IntProp::PrependToken),
        anchor_index: window.get_int(IntProp::AnchorIndex),
        anchor_offset: window.get_int(IntProp::AnchorOffset),
        place: PlaceDump {
            event_id: window.get_string(StringProp::PlaceEventId).to_string(),
            offset: window.get_int(IntProp::PlaceOffset),
            at_end: window.get_bool(BoolProp::PlaceAtEnd),
        },
        focus_event_id: window.get_string(StringProp::FocusEventId).to_string(),
        unseen_mentions: window.get_int(IntProp::UnseenMentions),
        pinned: pinned_view(window),
        rows,
        playing_animations: playing_animations(),
        audio: audio_view(window),
        viewer: viewer_view(window),
        room_menu: room_menu_view(window),
        room_log: room_log_view::<B>(window),
        call: call_view::<B>(window),
        title: window.get_string(StringProp::WindowTitleText).to_string(),
    }
}

const NEWEST_LOG_ROWS: usize = 12;

fn room_log_view<B: UiBackend>(window: &B::Window) -> RoomLogDump {
    let lines = Rc::clone(&B::models().room_log);
    let rows = lines.row_count();
    let newest = lines
        .iter()
        .skip(rows.saturating_sub(NEWEST_LOG_ROWS))
        .map(|line| {
            format!(
                "{} {} {}: {}",
                line.time(),
                line.level_name(),
                line.target(),
                line.text()
            )
        })
        .collect();
    RoomLogDump {
        visible: window.get_bool(BoolProp::RoomLogVisible),
        room_id: window.get_string(StringProp::RoomLogRoomId).to_string(),
        name: window.get_string(StringProp::RoomLogName).to_string(),
        rows,
        dropped: window.get_int(IntProp::RoomLogDropped),
        lines_landed: window.get_int(IntProp::RoomLogLinesLanded),
        newest,
    }
}

fn viewer_view<W: UiProps + ComponentHandle>(window: &W) -> ViewerDump {
    ViewerDump {
        visible: window.get_bool(BoolProp::ViewerVisible),
        event_id: window.get_string(StringProp::ViewerEventId).to_string(),
        kind: window.get_enum(EnumProp::ViewerKind).to_string(),
        title: window.get_string(StringProp::ViewerTitle).to_string(),
        sent_at: window.get_string(StringProp::ViewerSentAt).to_string(),
        caption: window.get_string(StringProp::ViewerCaption).to_string(),
        failure: window.get_enum(EnumProp::ViewerFailure).to_string(),
        shows: viewer::shows(window).to_owned(),
        source_width: window.get_int(IntProp::ViewerSourceWidth),
        source_height: window.get_int(IntProp::ViewerSourceHeight),
        full_screen: window.window().is_fullscreen(),
        earlier: window.get_bool(BoolProp::ViewerEarlier),
        later: window.get_bool(BoolProp::ViewerLater),
        playing: window.get_bool(BoolProp::VideoPlaying),
        muted: window.get_bool(BoolProp::VideoMuted),
        position_ms: window.get_int(IntProp::VideoPositionMs),
        duration_ms: window.get_int(IntProp::VideoDurationMs),
    }
}

fn room_menu_view(window: &impl UiProps) -> RoomMenuDump {
    let key = window.get_string(StringProp::RoomMenuKey).to_string();
    let room_id = window.get_string(StringProp::RoomMenuRoomId).to_string();
    RoomMenuDump {
        shown: !key.is_empty() && key == room_id,
        key,
        room_id,
    }
}

fn pinned_view(window: &impl UiProps) -> PinnedDump {
    PinnedDump {
        count: window.get_int(IntProp::PinnedCount),
        index: window.get_int(IntProp::PinnedIndex),
        event_id: window.get_string(StringProp::PinnedEventId).to_string(),
        kind: window.get_enum(EnumProp::PinnedKind).to_string(),
        body: window.get_string(StringProp::PinnedBody).to_string(),
    }
}

fn audio_view(window: &impl UiProps) -> AudioDump {
    let state = match (
        window.get_bool(BoolProp::AudioVisible),
        window.get_bool(BoolProp::AudioLoading),
        window.get_bool(BoolProp::AudioPlaying),
    ) {
        (false, _, _) => "hidden",
        (true, true, _) => "loading",
        (true, false, true) => "playing",
        (true, false, false) => "paused",
    };
    AudioDump {
        state: state.to_owned(),
        output: if window.get_bool(BoolProp::AudioSilent) {
            "silent".to_owned()
        } else {
            "device".to_owned()
        },
        event_id: window.get_string(StringProp::AudioEventId).to_string(),
        room_id: window.get_string(StringProp::AudioRoomId).to_string(),
        kind: window.get_enum(EnumProp::AudioKind).to_string(),
        sender: window.get_string(StringProp::AudioSender).to_string(),
        title: window.get_string(StringProp::AudioTitle).to_string(),
        position_ms: window.get_int(IntProp::AudioPositionMs),
        duration_ms: window.get_int(IntProp::AudioDurationMs),
    }
}
