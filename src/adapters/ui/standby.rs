use std::cell::Cell;
use std::time::Duration;

use slint::platform::WindowEvent;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::dpi::LogicalSize as WinitLogicalSize;
use slint::winit_030::winit::event::WindowEvent as WinitEvent;
use slint::{CloseRequestResponse, ComponentHandle, LogicalSize, PlatformError, Timer, Window};
use tokio::sync::watch;

use super::activation::raise;
use super::backend::{UiBackend, in_event_loop};
use super::decode::hold_animations;
use super::focus::lose_focus;
use super::keyring_notice::dismiss_reminder;
use super::props::{BoolProp, IntProp, UiProps, send_command};
use super::tray::{hide_tray, show_tray, window_attended};
use super::{audio, call_window, router, video, viewer};
use crate::commands::ui::{UiCommand, UserActivity, WindowAttention, WindowFocus};
use crate::commands::view::{StandbyView, WithoutWindow};
use crate::ports::handoff::HandoffReach;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Shown,
    InBackground,
}

#[derive(Clone, Copy)]
struct Shape {
    unstretched: Option<LogicalSize>,
    maximized: bool,
}

impl Shape {
    fn of(window: &Window) -> Self {
        Self {
            unstretched: if is_stretched(window) {
                SIZE_BEFORE_STRETCHING.get()
            } else {
                Some(logical_size(window))
            },
            maximized: window.is_maximized(),
        }
    }

    fn restore(self, window: &Window) {
        window.set_fullscreen(false);
        if let Some(size) = self.unstretched {
            window.set_size(size);
        }
        if self.maximized {
            window.set_maximized(false);
            window.set_maximized(true);
        }
    }
}

fn is_stretched(window: &Window) -> bool {
    window.is_maximized() || window.is_fullscreen()
}

fn logical_size(window: &Window) -> LogicalSize {
    window.size().to_logical(window.scale_factor())
}

pub fn keep_size_before_stretching(window: &Window) {
    if !is_stretched(window) {
        SIZE_BEFORE_STRETCHING.set(Some(logical_size(window)));
    }
}

pub fn note_size_before_stretching(window: &Window, event: &WinitEvent) {
    if !matches!(event, WinitEvent::Resized(_)) || is_stretched(window) {
        return;
    }
    let stretches = window
        .with_winit_window(|winit| winit.is_maximized() || winit.fullscreen().is_some())
        .unwrap_or_default();
    if stretches {
        SIZE_BEFORE_STRETCHING.set(Some(logical_size(window)));
    }
}

thread_local! {
    static WITHOUT_WINDOW: Cell<WithoutWindow> = const { Cell::new(WithoutWindow::Runs) };
    static REACHABLE: Cell<bool> = const { Cell::new(false) };
    static CLOSED_AS: Cell<Option<Shape>> = const { Cell::new(None) };
    static SIZE_BEFORE_STRETCHING: Cell<Option<LogicalSize>> = const { Cell::new(None) };
    static QUITTING: Cell<bool> = const { Cell::new(false) };
}

pub fn install<B: UiBackend>(main: &B::Window, reach: HandoffReach) {
    REACHABLE.set(reach == HandoffReach::Reachable);
    let closing = main.as_weak();
    main.window().on_close_requested(move || {
        closing
            .upgrade()
            .map_or(CloseRequestResponse::HideWindow, |main| {
                close_requested::<B>(&main)
            })
    });
}

pub fn run<B: UiBackend>(
    main: &B::Window,
    opening: Opening,
    attention: &watch::Sender<WindowAttention>,
) -> Result<(), PlatformError> {
    if opening == Opening::InBackground && REACHABLE.get() {
        start_closed(main, attention);
    } else {
        main.show()?;
    }
    show_tray(main, main.window().is_visible());
    slint::run_event_loop_until_quit()?;
    call_window::dismiss::<B>();
    main.hide()
}

fn start_closed(main: &impl UiProps, attention: &watch::Sender<WindowAttention>) {
    tracing::info!("starting without a window");
    lose_focus(main);
    main.set_bool(BoolProp::WindowActive, false);
    attention.send_replace(WindowAttention {
        focus: WindowFocus::Unfocused,
        activity: UserActivity::Idle,
    });
    hold_animations(true);
}

fn close_requested<B: UiBackend>(main: &B::Window) -> CloseRequestResponse {
    if WITHOUT_WINDOW.get() != WithoutWindow::Runs || !REACHABLE.get() {
        quit::<B>(main);
        return CloseRequestResponse::HideWindow;
    }
    if !call_window::takes_the_call::<B>(main) {
        return CloseRequestResponse::KeepWindowShown;
    }
    leave_the_desktop::<B>(main);
    CloseRequestResponse::HideWindow
}

fn leave_the_desktop<B: UiBackend>(main: &B::Window) {
    tracing::info!("the window closed; U2DM keeps running");
    let window = main.window();
    CLOSED_AS.set(Some(Shape::of(window)));
    lose_focus(main);
    window.dispatch_event(WindowEvent::WindowActiveChanged(false));
    audio::pause(main);
    video::set_playing(main, false);
    viewer::follow_pinches::<B>(main, false);
    hold_animations(true);
    if let Some(commands) = call_window::commands() {
        if main.get_bool(BoolProp::SheetVisible) {
            router::close_call_sheet(&commands);
        }
        if rings_unseen(main) {
            router::silence_ring(&commands);
        }
    }
    window_attended(main, false);
    run_change_handlers();
}

fn rings_unseen(main: &impl UiProps) -> bool {
    main.get_bool(BoolProp::RingVisible)
        && main.get_bool(BoolProp::RingSounds)
        && !main.get_bool(BoolProp::SettingsDesktopNotifications)
}

fn run_change_handlers() {
    Timer::single_shot(Duration::ZERO, || {});
}

pub fn apply_standby<B: UiBackend>(main: &B::Window, last: Option<StandbyView>, next: StandbyView) {
    if last == Some(next) {
        return;
    }
    let StandbyView {
        without_window,
        offered,
        denied,
    } = next;
    main.set_bool(BoolProp::BackgroundOffered, offered && REACHABLE.get());
    main.set_bool(BoolProp::BackgroundDenied, denied);
    WITHOUT_WINDOW.set(without_window);
    if main.window().is_visible() {
        return;
    }
    match without_window {
        WithoutWindow::Runs => {}
        WithoutWindow::NeedsWindow => bring_back::<B>(main, None),
        WithoutWindow::Quits => quit::<B>(main),
    }
}

pub fn show_if_closed<B: UiBackend>(main: &B::Window) {
    if !main.window().is_visible() {
        bring_back::<B>(main, None);
    }
}

pub fn bring_back<B: UiBackend>(main: &B::Window, token: Option<&str>) {
    let window = main.window();
    if window.is_visible() {
        raise(window, token);
        return;
    }
    if QUITTING.get() {
        return;
    }
    tracing::info!(token = token.is_some(), "bringing the window back");
    if let Some(shape) = CLOSED_AS.take() {
        shape.restore(window);
    }
    hold_animations(false);
    if let Err(e) = main.show() {
        tracing::error!("the window could not come back: {e}");
        return;
    }
    viewer::follow_pinches::<B>(main, true);
    window_attended(main, true);
    if let Some(commands) = call_window::commands() {
        send_command(&commands, UiCommand::WindowOpened);
    }
    raise_once_it_exists::<B>(main, token);
}

fn raise_once_it_exists<B: UiBackend>(main: &B::Window, token: Option<&str>) {
    let main = main.clone_strong();
    let token = token.map(ToOwned::to_owned);
    let waiting = slint::spawn_local(async move {
        if main.window().winit_window().await.is_err() {
            return;
        }
        keep_the_smallest_size(&main);
        raise(main.window(), token.as_deref());
    });
    if let Err(e) = waiting {
        tracing::warn!("the window came back without being raised: {e}");
    }
}

fn keep_the_smallest_size(main: &(impl ComponentHandle + UiProps)) {
    let smallest = WinitLogicalSize::new(
        main.get_int(IntProp::WindowMinWidth),
        main.get_int(IntProp::WindowMinHeight),
    );
    main.window()
        .with_winit_window(|winit| winit.set_min_inner_size(Some(smallest)));
}

pub fn quit<B: UiBackend>(main: &B::Window) {
    if QUITTING.replace(true) {
        return;
    }
    tracing::info!("quitting");
    hide_tray();
    dismiss_reminder();
    call_window::dismiss::<B>();
    if let Err(e) = main.hide() {
        tracing::warn!("the window could not be hidden: {e}");
    }
    if let Err(e) = slint::quit_event_loop() {
        tracing::error!("the event loop could not be stopped: {e}");
    }
}

pub fn quitter<B: UiBackend>(main: &B::Window) -> impl Fn() + Send + 'static {
    let quitting = in_event_loop::<B, ()>(main, "a request to quit", |main, ()| quit::<B>(main));
    move || quitting(())
}
