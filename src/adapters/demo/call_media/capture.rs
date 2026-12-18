use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::domain::call::media::OwnMedia;
use crate::ports::call::CaptureSwitch;

#[derive(Default)]
pub(super) struct DemoCapture {
    state: Mutex<State>,
    settles: Arc<Notify>,
}

#[derive(Default)]
struct State {
    microphone: Wish,
    camera: Wish,
    screen: Wish,
    screen_gate: DemoGate,
}

#[derive(Debug, Clone, Copy, Default)]
struct Wish {
    wanted: bool,
    starting: bool,
}

impl State {
    fn gate_screen(&mut self, on: bool) {
        if !on {
            self.screen_gate.close();
        } else if !self.screen_gate.is_open() {
            self.screen_gate = DemoGate::open();
        }
    }

    const fn wish(&self, media: OwnMedia) -> Wish {
        match media {
            OwnMedia::Microphone => self.microphone,
            OwnMedia::Camera => self.camera,
            OwnMedia::Screen => self.screen,
        }
    }

    const fn wish_mut(&mut self, media: OwnMedia) -> &mut Wish {
        match media {
            OwnMedia::Microphone => &mut self.microphone,
            OwnMedia::Camera => &mut self.camera,
            OwnMedia::Screen => &mut self.screen,
        }
    }
}

#[derive(Clone)]
pub(super) struct DemoGate(Arc<AtomicBool>);

impl DemoGate {
    fn open() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    fn close(&self) {
        self.0.store(false, Ordering::Release);
    }

    pub(super) fn is_open(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Default for DemoGate {
    fn default() -> Self {
        Self::open()
    }
}

impl DemoCapture {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn wants(&self, media: OwnMedia) -> bool {
        self.lock().wish(media).wanted
    }

    pub(super) fn starting(self: &Arc<Self>, media: OwnMedia) -> DemoStarting {
        self.lock().wish_mut(media).starting = true;
        DemoStarting {
            capture: Arc::clone(self),
            media,
        }
    }

    pub(super) fn screen_gate(&self) -> Option<DemoGate> {
        let state = self.lock();
        state.screen.wanted.then(|| state.screen_gate.clone())
    }
}

impl CaptureSwitch for DemoCapture {
    fn switch(&self, media: OwnMedia, on: bool) {
        let mut state = self.lock();
        let was = state.wish(media).wanted;
        state.wish_mut(media).wanted = on;
        if media == OwnMedia::Screen {
            state.gate_screen(on);
        }
        if was && !on {
            say_stopped(media);
        }
    }

    fn settled(&self, media: OwnMedia) -> bool {
        let wish = self.lock().wish(media);
        !wish.wanted && !wish.starting
    }

    fn settles(&self) -> Arc<Notify> {
        Arc::clone(&self.settles)
    }
}

fn say_stopped(media: OwnMedia) {
    match media {
        OwnMedia::Microphone => tracing::info!("demo: the microphone stops recording at once"),
        OwnMedia::Camera => tracing::info!("demo: the camera stops capturing at once"),
        OwnMedia::Screen => tracing::info!("demo: the screen share stops capturing at once"),
    }
}

pub(super) struct DemoStarting {
    capture: Arc<DemoCapture>,
    media: OwnMedia,
}

impl Drop for DemoStarting {
    fn drop(&mut self) {
        self.capture.lock().wish_mut(self.media).starting = false;
        self.capture.settles.notify_one();
    }
}
