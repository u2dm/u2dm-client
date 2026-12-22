use std::cell::{Cell, RefCell};
use std::sync::Arc;

use super::backend::{UiBackend, in_event_loop};
use super::props::{BoolProp, IntProp, StringProp, UiProps};
use super::standby::{bring_back, quit};
use crate::ports::tray::{TrayAction, TrayActivation, TrayLook, TrayPort, TrayStatus};

thread_local! {
    static TRAY: RefCell<Option<Arc<dyn TrayPort>>> = const { RefCell::new(None) };
    static SHOWN: RefCell<Option<TrayLook>> = const { RefCell::new(None) };
    static ATTENDED: Cell<bool> = const { Cell::new(false) };
    static SETTLED: Cell<i32> = const { Cell::new(0) };
}

pub fn follow_tray<B: UiBackend>(main: &B::Window, tray: Arc<dyn TrayPort>) {
    tray.on_activation(Arc::new(in_event_loop::<B, TrayActivation>(
        main,
        "a tray icon click",
        |main, activation| act::<B>(main, &activation),
    )));
    TRAY.set(Some(tray));
}

fn act<B: UiBackend>(main: &B::Window, activation: &TrayActivation) {
    tracing::debug!(
        action = ?activation.action,
        token = activation.token.is_some(),
        "the tray icon asks"
    );
    match activation.action {
        TrayAction::Open => bring_back::<B>(main, activation.token.as_deref()),
        TrayAction::Quit => quit::<B>(main),
    }
}

pub fn show_tray(main: &impl UiProps, attended: bool) {
    ATTENDED.set(attended);
    put_up(look_of(main));
}

pub fn window_attended(main: &impl UiProps, attended: bool) {
    ATTENDED.set(attended);
    refresh_tray(main);
}

pub fn refresh_tray(main: &impl UiProps) {
    if SHOWN.with_borrow(Option::is_some) {
        put_up(look_of(main));
    }
}

pub fn hide_tray() {
    if SHOWN.take().is_some() {
        with_tray(|tray| tray.hide());
    }
}

#[cfg(feature = "demo")]
pub fn shown_tray() -> Option<TrayLook> {
    SHOWN.with_borrow(Clone::clone)
}

fn put_up(look: TrayLook) {
    if SHOWN.with_borrow(|shown| shown.as_ref() == Some(&look)) {
        return;
    }
    with_tray(|tray| tray.show(look.clone()));
    SHOWN.set(Some(look));
}

fn with_tray(act: impl FnOnce(&dyn TrayPort)) {
    TRAY.with_borrow(|tray| {
        if let Some(tray) = tray {
            act(tray.as_ref());
        }
    });
}

fn look_of(main: &impl UiProps) -> TrayLook {
    let reminds = main.get_bool(BoolProp::KeyringReminds);
    let tooltip = if reminds {
        StringProp::KeyringReminderTitle
    } else {
        StringProp::WindowTitleText
    };
    TrayLook {
        status: status_since_attended(main.get_int(IntProp::Attention) + i32::from(reminds)),
        tooltip: main.get_string(tooltip).to_string(),
        open_label: main.get_string(StringProp::TrayOpenLabel).to_string(),
        quit_label: main.get_string(StringProp::TrayQuitLabel).to_string(),
    }
}

fn status_since_attended(attention: i32) -> TrayStatus {
    let settled = if ATTENDED.get() {
        attention
    } else {
        SETTLED.get().min(attention)
    };
    SETTLED.set(settled);
    if attention > settled {
        TrayStatus::NeedsAttention
    } else {
        TrayStatus::Active
    }
}
