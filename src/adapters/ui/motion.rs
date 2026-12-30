use std::cell::Cell;
use std::sync::Arc;

use super::backend::{UiBackend, in_event_loop};
use super::props::{BoolProp, UiProps};
use crate::domain::settings::MotionChoice;
use crate::ports::appearance::{AppearancePort, MotionPreference};

thread_local! {
    static MOTION_INPUTS: Cell<(MotionChoice, MotionPreference)> =
        const { Cell::new((MotionChoice::System, MotionPreference::Full)) };
}

pub fn follow_motion<B: UiBackend>(window: &B::Window, appearance: &dyn AppearancePort) {
    appearance.follow_motion(Arc::new(in_event_loop::<B, MotionPreference>(
        window,
        "a motion preference",
        |window, preference| {
            let reduced = preference == MotionPreference::Reduced;
            tracing::debug!(reduced, "the UI follows the desktop's motion preference");
            window.set_bool(BoolProp::ReducedMotion, reduced);
            MOTION_INPUTS.with(|inputs| inputs.set((inputs.get().0, preference)));
        },
    )));
}

pub fn follow_choice(choice: MotionChoice) {
    MOTION_INPUTS.with(|inputs| inputs.set((choice, inputs.get().1)));
}

pub fn reduces_motion() -> bool {
    let (choice, desktop) = MOTION_INPUTS.with(Cell::get);
    match choice {
        MotionChoice::Reduced => true,
        MotionChoice::Full => false,
        MotionChoice::System => desktop == MotionPreference::Reduced,
    }
}
