use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use livekit::prelude::{LocalAudioTrack, LocalVideoTrack, PlatformAudio};

use crate::adapters::video::camera::CaptureGate;
use crate::domain::call::media::OwnMedia;
use crate::ports::call::CaptureSwitch;

pub(super) struct OwnCapture {
    local: Mutex<Local>,
}

struct Local {
    audio: PlatformAudio,
    microphone: Wish,
    camera: Wish,
    microphone_track: Option<LocalAudioTrack>,
    camera_track: Option<LocalVideoTrack>,
    gate: CaptureGate,
}

#[derive(Debug, Clone, Copy, Default)]
struct Wish {
    wanted: bool,
    starting: bool,
    unstopped: bool,
}

impl Wish {
    const fn settled(self) -> bool {
        !self.wanted && !self.starting && !self.unstopped
    }
}

impl Local {
    const fn wish(&self, media: OwnMedia) -> Wish {
        match media {
            OwnMedia::Microphone => self.microphone,
            OwnMedia::Camera => self.camera,
        }
    }

    const fn wish_mut(&mut self, media: OwnMedia) -> &mut Wish {
        match media {
            OwnMedia::Microphone => &mut self.microphone,
            OwnMedia::Camera => &mut self.camera,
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
        self.gate.close();
        if let Some(track) = &self.camera_track {
            track.mute();
        }
    }
}

impl OwnCapture {
    pub(super) fn new(audio: PlatformAudio) -> Self {
        Self {
            local: Mutex::new(Local {
                audio,
                microphone: Wish::default(),
                camera: Wish::default(),
                microphone_track: None,
                camera_track: None,
                gate: CaptureGate::open(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Local> {
        self.local.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn wants(&self, media: OwnMedia) -> bool {
        self.lock().wish(media).wanted
    }

    pub(super) fn starting(self: &Arc<Self>, media: OwnMedia) -> Starting {
        self.lock().wish_mut(media).starting = true;
        Starting {
            capture: Arc::clone(self),
            media,
        }
    }

    pub(super) fn camera_gate(&self) -> Option<CaptureGate> {
        let local = self.lock();
        local.camera.wanted.then(|| local.gate.clone())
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
            (OwnMedia::Camera, true) if !local.gate.is_open() => local.gate = CaptureGate::open(),
            (OwnMedia::Microphone | OwnMedia::Camera, true) => {}
        }
        if was && !on {
            tracing::info!(%media, "stopped capturing at once");
        }
    }

    fn settled(&self, media: OwnMedia) -> bool {
        self.lock().wish(media).settled()
    }
}

pub(super) struct Starting {
    capture: Arc<OwnCapture>,
    media: OwnMedia,
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.capture.lock().wish_mut(self.media).starting = false;
    }
}
