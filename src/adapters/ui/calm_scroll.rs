use std::collections::HashMap;
use std::iter::repeat_n;
use std::mem::take;

use i_slint_core::input::{TouchHistory, TouchPhase as SlintTouchPhase};
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::platform::InternalEvent;
use slint::platform::WindowEvent as SlintEvent;
use slint::winit_030::EventResult;
use slint::winit_030::winit::event::{
    DeviceId, ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent,
};
use slint::{LogicalPosition, Window};

use super::motion::reduces_motion;
use super::swipe::logical;

const PIXELS_PER_LINE: f32 = 60.0;
const MOVES_SLINT_TIMES_A_FLING_BY: usize = 20;

pub fn calm_scroll() -> impl FnMut(&Window, &WindowEvent) -> EventResult {
    let mut scroll = CalmScroll::default();
    move |window, event| scroll.handle(window, event)
}

type TouchId = (DeviceId, u64);

#[derive(Default)]
struct CalmScroll {
    pointer: LogicalPosition,
    held: bool,
    dragged: bool,
    fingers: HashMap<TouchId, Finger>,
}

struct Finger {
    slint_id: i32,
    dragged_to: Option<LogicalPosition>,
}

impl CalmScroll {
    fn handle(&mut self, window: &Window, event: &WindowEvent) -> EventResult {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = logical(window, *position);
                self.dragged = self.held;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.rest(window);
                if *button == MouseButton::Left {
                    self.held = *state == ElementState::Pressed;
                }
            }
            WindowEvent::Touch(touch) => self.touch(window, touch),
            WindowEvent::MouseWheel { delta, phase, .. }
                if reduces_motion() && *phase != TouchPhase::Ended =>
            {
                self.scroll_at_once(window, *delta);
                return EventResult::PreventDefault;
            }
            _ => {}
        }
        EventResult::Propagate
    }

    fn touch(&mut self, window: &Window, touch: &Touch) {
        let id = (touch.device_id, touch.id);
        match touch.phase {
            TouchPhase::Started => {
                self.rest(window);
                self.finger(id);
            }
            TouchPhase::Moved => {
                self.finger(id).dragged_to = Some(logical(window, touch.location));
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.rest(window);
                self.fingers.remove(&id);
            }
        }
    }

    fn finger(&mut self, id: TouchId) -> &mut Finger {
        let lowest_free = (0..i32::MAX)
            .find(|free| self.fingers.values().all(|finger| finger.slint_id != *free))
            .unwrap_or_default();
        self.fingers.entry(id).or_insert(Finger {
            slint_id: lowest_free,
            dragged_to: None,
        })
    }

    fn scroll_at_once(&self, window: &Window, delta: MouseScrollDelta) {
        let (delta_x, delta_y) = match delta {
            MouseScrollDelta::LineDelta(across, down) => {
                (across * PIXELS_PER_LINE, down * PIXELS_PER_LINE)
            }
            MouseScrollDelta::PixelDelta(pixels) => {
                let pixels = logical(window, pixels);
                (pixels.x, pixels.y)
            }
        };
        window.dispatch_event(SlintEvent::PointerScrolled {
            position: self.pointer,
            delta_x,
            delta_y,
        });
    }

    fn rest(&mut self, window: &Window) {
        let mouse = take(&mut self.dragged).then_some(SlintEvent::PointerMoved {
            position: self.pointer,
        });
        let fingers = self.fingers.values_mut().filter_map(Finger::last_move);
        for last_move in mouse.into_iter().chain(fingers) {
            if reduces_motion() {
                for again in repeat_n(last_move, MOVES_SLINT_TIMES_A_FLING_BY) {
                    window.dispatch_event(again);
                }
            }
        }
    }
}

impl Finger {
    fn last_move(&mut self) -> Option<SlintEvent> {
        let to = self.dragged_to.take()?;
        Some(SlintEvent::internal(InternalEvent::Touch {
            id: self.slint_id,
            position: LogicalPoint::new(to.x, to.y),
            phase: SlintTouchPhase::Moved,
            event_time: None,
            history: TouchHistory::default(),
        }))
    }
}
