use std::sync::Arc;
use std::time::Duration;

use chrono::Timelike;
use slint::{ComponentHandle, Timer, TimerMode};

use super::backend::UiBackend;
use super::present::{invalidate_activity_labels, local_now, today};
use super::props::{IntProp, UiProps};
use super::reconcile::{RoomListing, apply_rooms};
use super::reduce::latest_directory;
use crate::commands::view::DirectoryView;
use crate::ports::media::MediaCache;

thread_local! {
    static MIDNIGHT_TIMER: Timer = Timer::default();
}

pub fn install_clock_invalidation<B: UiBackend>(window: &B::Window, media: Arc<dyn MediaCache>) {
    window.set_int(IntProp::Today, today());
    schedule_next::<B>(window.as_weak(), media);
}

fn schedule_next<B: UiBackend>(window: slint::Weak<B::Window>, media: Arc<dyn MediaCache>) {
    let delay = duration_until_next_local_midnight();
    MIDNIGHT_TIMER.with(|timer| {
        timer.start(TimerMode::SingleShot, delay, move || {
            if let Some(window) = window.upgrade() {
                window.set_int(IntProp::Today, today());
            }
            match latest_directory() {
                Some(directory) => refresh_room_labels::<B>(&directory, media.as_ref()),
                None => invalidate_activity_labels(),
            }
            schedule_next::<B>(window.clone(), Arc::clone(&media));
        });
    });
}

pub(super) fn refresh_room_labels<B: UiBackend>(directory: &DirectoryView, media: &dyn MediaCache) {
    invalidate_activity_labels();
    apply_rooms::<B>(
        &B::models().rooms,
        RoomListing::of(directory),
        RoomListing::default(),
        media,
    );
}

fn duration_until_next_local_midnight() -> Duration {
    let seconds_into_day = u64::from(local_now().num_seconds_from_midnight());
    let seconds_remaining = 86_400_u64.saturating_sub(seconds_into_day).max(1);
    Duration::from_secs(seconds_remaining + 1)
}
