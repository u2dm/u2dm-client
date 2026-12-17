use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::domain::call::media::OwnMedia;
use crate::ports::call::CaptureSwitch;

#[derive(Default)]
pub(super) struct DemoCapture {
    wishes: Mutex<Wishes>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Wishes {
    microphone: Wish,
    camera: Wish,
}

#[derive(Debug, Clone, Copy, Default)]
struct Wish {
    wanted: bool,
    starting: bool,
}

impl Wishes {
    const fn of(self, media: OwnMedia) -> Wish {
        match media {
            OwnMedia::Microphone => self.microphone,
            OwnMedia::Camera => self.camera,
        }
    }

    const fn of_mut(&mut self, media: OwnMedia) -> &mut Wish {
        match media {
            OwnMedia::Microphone => &mut self.microphone,
            OwnMedia::Camera => &mut self.camera,
        }
    }
}

impl DemoCapture {
    fn lock(&self) -> MutexGuard<'_, Wishes> {
        self.wishes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn wants(&self, media: OwnMedia) -> bool {
        self.lock().of(media).wanted
    }

    pub(super) fn starting(self: &Arc<Self>, media: OwnMedia) -> DemoStarting {
        self.lock().of_mut(media).starting = true;
        DemoStarting {
            capture: Arc::clone(self),
            media,
        }
    }
}

impl CaptureSwitch for DemoCapture {
    fn switch(&self, media: OwnMedia, on: bool) {
        let mut wishes = self.lock();
        let was = wishes.of(media).wanted;
        wishes.of_mut(media).wanted = on;
        if !was || on {
            return;
        }
        match media {
            OwnMedia::Microphone => tracing::info!("demo: the microphone stops recording at once"),
            OwnMedia::Camera => tracing::info!("demo: the camera stops capturing at once"),
        }
    }

    fn settled(&self, media: OwnMedia) -> bool {
        let wish = self.lock().of(media);
        !wish.wanted && !wish.starting
    }
}

pub(super) struct DemoStarting {
    capture: Arc<DemoCapture>,
    media: OwnMedia,
}

impl Drop for DemoStarting {
    fn drop(&mut self) {
        self.capture.lock().of_mut(self.media).starting = false;
    }
}
