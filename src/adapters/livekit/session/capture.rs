use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use livekit::prelude::{LocalAudioTrack, LocalVideoTrack, PlatformAudio};
use tokio::sync::Notify;

use crate::adapters::video::camera::CaptureGate;
use crate::domain::call::media::OwnMedia;
use crate::ports::call::CaptureSwitch;

pub(super) struct OwnCapture {
    local: Mutex<Local>,
    settles: Arc<Notify>,
}

struct Local {
    audio: PlatformAudio,
    microphone: Wish,
    camera: Wish,
    screen: Wish,
    microphone_track: Option<LocalAudioTrack>,
    camera_track: Option<LocalVideoTrack>,
    camera_gate: CaptureGate,
    screen_gate: CaptureGate,
}

#[derive(Debug, Clone, Copy, Default)]
struct Wish {
    wanted: bool,
    starting: u32,
    unstopped: bool,
}

impl Wish {
    const fn settled(self) -> bool {
        !self.wanted && self.starting == 0 && !self.unstopped
    }
}

impl Local {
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

    fn stop_microphone(&mut self) {
        if let Some(track) = &self.microphone_track {
            track.mute();
        }
        match self.audio.stop_recording() {
            Ok(()) => self.microphone.unstopped = false,
            Err(e) => {
                tracing::warn!("the microphone did not stop recording: {e}");
                self.microphone.unstopped = true;
            }
        }
    }

    fn stop_camera(&mut self) {
        self.camera_gate.close();
        if let Some(track) = &self.camera_track {
            track.mute();
        }
    }
}

fn open_again(gate: &mut CaptureGate) {
    if !gate.is_open() {
        *gate = CaptureGate::open();
    }
}

impl OwnCapture {
    pub(super) fn new(audio: PlatformAudio) -> Self {
        Self {
            local: Mutex::new(Local {
                audio,
                microphone: Wish::default(),
                camera: Wish::default(),
                screen: Wish::default(),
                microphone_track: None,
                camera_track: None,
                camera_gate: CaptureGate::open(),
                screen_gate: CaptureGate::open(),
            }),
            settles: Arc::new(Notify::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Local> {
        self.local.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn wants(&self, media: OwnMedia) -> bool {
        self.lock().wish(media).wanted
    }

    pub(super) fn starting(self: &Arc<Self>, media: OwnMedia) -> Starting {
        let mut local = self.lock();
        let wish = local.wish_mut(media);
        wish.starting = wish.starting.saturating_add(1);
        Starting {
            capture: Arc::clone(self),
            media,
        }
    }

    pub(super) fn camera_gate(&self) -> Option<CaptureGate> {
        let local = self.lock();
        local.camera.wanted.then(|| local.camera_gate.clone())
    }

    pub(super) fn screen_gate(&self) -> Option<CaptureGate> {
        let local = self.lock();
        local.screen.wanted.then(|| local.screen_gate.clone())
    }

    pub(super) fn microphone_published(&self, track: LocalAudioTrack) {
        self.lock().microphone_track = Some(track);
    }

    pub(super) fn camera_shown(&self, track: Option<LocalVideoTrack>) {
        self.lock().camera_track = track;
    }

    pub(super) fn stop_microphone(&self) {
        self.lock().stop_microphone();
    }

    pub(super) fn recording_stopped(&self) {
        self.lock().microphone.unstopped = false;
    }
}

impl CaptureSwitch for OwnCapture {
    fn switch(&self, media: OwnMedia, on: bool) {
        let mut local = self.lock();
        let was = local.wish(media).wanted;
        local.wish_mut(media).wanted = on;
        match (media, on) {
            (OwnMedia::Microphone, false) => local.stop_microphone(),
            (OwnMedia::Camera, false) => local.stop_camera(),
            (OwnMedia::Screen, false) => local.screen_gate.close(),
            (OwnMedia::Camera, true) => open_again(&mut local.camera_gate),
            (OwnMedia::Screen, true) => open_again(&mut local.screen_gate),
            (OwnMedia::Microphone, true) => {}
        }
        if was && !on {
            tracing::info!(%media, "stopped capturing at once");
        }
    }

    fn settled(&self, media: OwnMedia) -> bool {
        self.lock().wish(media).settled()
    }

    fn settles(&self) -> Arc<Notify> {
        Arc::clone(&self.settles)
    }
}

pub(super) struct Starting {
    capture: Arc<OwnCapture>,
    media: OwnMedia,
}

impl Drop for Starting {
    fn drop(&mut self) {
        {
            let mut local = self.capture.lock();
            let wish = local.wish_mut(self.media);
            wish.starting = wish.starting.saturating_sub(1);
        }
        self.capture.settles.notify_one();
    }
}
