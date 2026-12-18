mod capture;
mod media_session;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use livekit::e2ee::key_provider::KeyProvider;
use livekit::options::TrackPublishOptions;
use livekit::prelude::{
    LocalAudioTrack, LocalTrack, LocalTrackPublication, PlatformAudio, Room, RoomResult, TrackSid,
    TrackSource,
};
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;
use tokio_util::task::AbortOnDropHandle;

use self::capture::OwnCapture;
use super::camera::{self, OpenedCamera, OwnCamera};
use super::connection::{Connection, Dialled, OwnIndex, Unheard, Wiring, use_own_index};
use super::devices::{Listing, select_microphone, select_speaker};
use super::e2ee;
use super::feeds::Feeds;
use super::screen::{self, OwnScreen, Start};
use crate::adapters::video::camera::CameraDevice;
use crate::domain::call::devices::{
    ByKind, DeviceChoice, DeviceChoices, DeviceKey, DeviceKind, DeviceLists, MediaDevice,
};
use crate::domain::call::identity::MediaIdentity;
use crate::domain::call::keys::{KeyIndex, MediaKey};
use crate::domain::call::media::{MediaEvent, Microphone, OwnMedia, SfuState};
use crate::domain::call::sfu::{SfuId, SfuRole};
use crate::domain::call::video::{Camera, ScreenShare};
use crate::ports::call::ConnectedSfu;

const MICROPHONE_TRACK: &str = "microphone";

struct Dialling {
    role: SfuRole,
    keys: Option<KeyProvider>,
    handle: AbortOnDropHandle<Result<Dialled, String>>,
}

struct Finished {
    sfu: SfuId,
    role: SfuRole,
    dialled: Result<Dialled, String>,
}

pub(super) struct LiveKitSession {
    audio: PlatformAudio,
    encrypted: bool,
    own_keys: Vec<(KeyIndex, MediaKey)>,
    member_keys: HashMap<(MediaIdentity, KeyIndex), MediaKey>,
    own_index: OwnIndex,
    unheard: Unheard,
    dialling: HashMap<SfuId, Dialling>,
    connections: HashMap<SfuId, Connection>,
    capture: Arc<OwnCapture>,
    microphone: Option<LocalAudioTrack>,
    camera: Option<OwnCamera>,
    screen: Option<OwnScreen>,
    choices: DeviceChoices,
    failed: ByKind<Option<DeviceKey>>,
    listing: Listing,
    reported: Option<DeviceLists>,
    routed: ByKind<Option<u16>>,
    feeds: Arc<Feeds>,
    events_tx: mpsc::UnboundedSender<MediaEvent>,
}

impl LiveKitSession {
    pub(super) fn new(
        audio: PlatformAudio,
        encrypted: bool,
        choices: DeviceChoices,
        feeds: Arc<Feeds>,
        events_tx: mpsc::UnboundedSender<MediaEvent>,
    ) -> Self {
        Self {
            capture: Arc::new(OwnCapture::new(audio.clone())),
            audio,
            encrypted,
            own_keys: Vec::new(),
            member_keys: HashMap::new(),
            own_index: OwnIndex::default(),
            unheard: Unheard::default(),
            dialling: HashMap::new(),
            connections: HashMap::new(),
            microphone: None,
            camera: None,
            screen: None,
            choices,
            failed: ByKind::default(),
            listing: Listing::default(),
            reported: None,
            routed: ByKind::default(),
            feeds,
            events_tx,
        }
    }

    fn emit(&self, event: MediaEvent) {
        if self.events_tx.send(event).is_err() {
            tracing::debug!("the app stopped listening to the call media");
        }
    }

    fn publishing(&self) -> Option<&Connection> {
        self.connections
            .values()
            .find(|connection| connection.role == SfuRole::Publish)
    }

    fn finished_dial(&mut self, cx: &mut Context<'_>) -> Poll<Finished> {
        let ready = self.dialling.iter_mut().find_map(|(sfu, dialling)| {
            match Pin::new(&mut dialling.handle).poll(cx) {
                Poll::Ready(joined) => Some((sfu.clone(), joined)),
                Poll::Pending => None,
            }
        });
        let Some((sfu, joined)) = ready else {
            return Poll::Pending;
        };
        let Some(dialling) = self.dialling.remove(&sfu) else {
            return Poll::Pending;
        };
        let dialled =
            joined.unwrap_or_else(|e| Err(format!("the connection attempt stopped: {e}")));
        Poll::Ready(Finished {
            sfu,
            role: dialling.role,
            dialled,
        })
    }

    fn adopt(&mut self, sfu: SfuId, role: SfuRole, dialled: Dialled) -> ConnectedSfu {
        let connection = dialled.start(Wiring {
            sfu: sfu.clone(),
            role,
            own_index: &self.own_index,
            unheard: &self.unheard,
            feeds: &self.feeds,
            events_tx: &self.events_tx,
        });
        self.install_own_keys(&connection);
        self.connections.insert(sfu.clone(), connection);
        ConnectedSfu { sfu, role }
    }

    fn dial_failed(&self, sfu: SfuId, why: String) {
        tracing::warn!(%sfu, "could not connect to the call media server: {why}");
        self.emit(MediaEvent::Sfu {
            sfu,
            state: SfuState::Disconnected(why),
        });
    }

    fn install_own_keys(&self, connection: &Connection) {
        for (index, key) in &self.own_keys {
            connection.install_own_key(*index, key);
        }
    }

    fn keys_for_new_connection(&self) -> Option<KeyProvider> {
        if !self.encrypted {
            return None;
        }
        let provider = e2ee::key_provider();
        for ((member, index), key) in &self.member_keys {
            e2ee::install_member_key(&provider, member, *index, key);
        }
        Some(provider)
    }

    fn key_providers(&self) -> impl Iterator<Item = &KeyProvider> {
        let connected = self.connections.values().filter_map(Connection::keys);
        let dialling = self
            .dialling
            .values()
            .filter_map(|dialling| dialling.keys.as_ref());
        connected.chain(dialling)
    }

    async fn publish_microphone(&mut self) {
        if self.microphone.is_some() || self.publishing().is_none() {
            return;
        }
        self.read_devices().await;
        self.route(DeviceKind::Microphone).await;
        let Some(room) = self.room_to_publish(OwnMedia::Microphone) else {
            return;
        };
        let track = LocalAudioTrack::create_audio_track(MICROPHONE_TRACK, self.audio.rtc_source());
        let publishing = self.capture.starting(OwnMedia::Microphone);
        let published = room
            .local_participant()
            .publish_track(LocalTrack::Audio(track.clone()), microphone_options())
            .await;
        self.microphone_landed(&room, track, published).await;
        drop(publishing);
    }

    fn room_to_publish(&self, media: OwnMedia) -> Option<Arc<Room>> {
        if !self.capture.wants(media) {
            tracing::debug!(%media, "switched off before it was published");
            return None;
        }
        self.publishing()
            .map(|connection| Arc::clone(&connection.room))
    }

    async fn microphone_landed(
        &mut self,
        room: &Room,
        track: LocalAudioTrack,
        published: RoomResult<LocalTrackPublication>,
    ) {
        let wanted = self.capture.wants(OwnMedia::Microphone);
        match published {
            Ok(publication) if !wanted => {
                take_back(room, &publication.sid()).await;
                self.capture.stop_microphone();
                tracing::info!(
                    "the microphone was published after you muted it, so it was taken back"
                );
            }
            Ok(_) => self.adopt_microphone(room, track),
            Err(e) => self.microphone_not_published(wanted, e.to_string()),
        }
    }

    fn microphone_not_published(&self, wanted: bool, why: String) {
        if !wanted {
            tracing::debug!("a microphone you muted could not be published: {why}");
            return;
        }
        tracing::warn!("the microphone could not be published: {why}");
        self.emit(MediaEvent::Microphone(Microphone::Failed(why)));
    }

    fn adopt_microphone(&mut self, room: &Room, track: LocalAudioTrack) {
        tracing::info!("published the microphone");
        if let Some(index) = self.own_index.lock().ok().and_then(|index| *index) {
            use_own_index(room, index);
        }
        self.capture.microphone_published(track.clone());
        self.microphone = Some(track);
        self.emit(MediaEvent::Microphone(Microphone::On));
    }

    async fn start_camera(&mut self) {
        if self.camera.as_ref().is_some_and(OwnCamera::is_capturing) {
            return;
        }
        self.stop_camera().await;
        if self.publishing().is_none() {
            return;
        }
        self.read_devices().await;
        let Some((chosen, opened)) = self.open_camera().await else {
            return;
        };
        let Some(room) = self.room_to_publish(OwnMedia::Camera) else {
            opened.release().await;
            return;
        };
        self.capture.camera_shown(Some(opened.track()));
        let published = opened.publish(&room).await;
        self.camera_landed(&room, &chosen, published).await;
    }

    async fn open_camera(&mut self) -> Option<(MediaDevice, OpenedCamera)> {
        let Some(gate) = self.capture.camera_gate() else {
            tracing::debug!("the camera was switched off before it started");
            return None;
        };
        let Some((chosen, device)) = self.camera_to_start() else {
            tracing::warn!("the camera did not start: no camera was found");
            self.emit(MediaEvent::Camera(Camera::Failed(
                "no camera was found".into(),
            )));
            return None;
        };
        let opening = self.capture.starting(OwnMedia::Camera);
        let opened = match camera::open(device, gate, &self.feeds, &self.events_tx).await {
            Ok(opened) => opened,
            Err(why) => {
                drop(opening);
                self.camera_not_started(&chosen, why);
                return None;
            }
        };
        if !self.capture.wants(OwnMedia::Camera) {
            opened.release().await;
            tracing::info!("the camera opened after you switched it off, so it was closed again");
            return None;
        }
        drop(opening);
        Some((chosen, opened))
    }

    async fn camera_landed(
        &mut self,
        room: &Room,
        chosen: &MediaDevice,
        published: Result<OwnCamera, String>,
    ) {
        match published {
            Ok(own) if self.capture.wants(OwnMedia::Camera) => {
                self.camera = Some(own);
                self.emit(MediaEvent::Camera(Camera::On(camera::own_feed())));
            }
            Ok(own) => {
                tracing::info!(
                    "the camera was published after you switched it off, so it was taken back"
                );
                self.capture.camera_shown(None);
                own.stop(Some(room)).await;
            }
            Err(why) => {
                self.capture.camera_shown(None);
                self.camera_not_started(chosen, why);
            }
        }
    }

    fn camera_not_started(&mut self, chosen: &MediaDevice, why: String) {
        if !self.capture.wants(OwnMedia::Camera) {
            tracing::debug!("a camera you switched off did not start: {why}");
            return;
        }
        tracing::warn!("the camera did not start: {why}");
        if self.choices.camera.key() == Some(&chosen.key) {
            self.device_failed(DeviceKind::Camera, chosen.key.clone(), why.clone());
        }
        self.emit(MediaEvent::Camera(Camera::Failed(why)));
    }

    fn camera_to_start(&self) -> Option<(MediaDevice, CameraDevice)> {
        let chosen = self
            .choices
            .camera
            .resolve(
                DeviceKind::Camera,
                &self.listing.lists().connected.camera,
                self.failed.camera.as_ref(),
            )?
            .clone();
        let device = self.listing.camera(&chosen)?;
        Some((chosen, device))
    }

    async fn follow_camera(&mut self) {
        let DeviceChoice::Device(chosen) = self.choices.camera.clone() else {
            return;
        };
        if self.failed.camera.as_ref() == Some(&chosen.key) {
            return;
        }
        let Some(device) = self.listing.camera(&chosen) else {
            return;
        };
        let Some(gate) = self.capture.camera_gate() else {
            return;
        };
        let Some(own) = self.camera.as_mut().filter(|own| own.is_capturing()) else {
            return;
        };
        if own.device_key() == device.key {
            return;
        }
        let switching = self.capture.starting(OwnMedia::Camera);
        let switched = own
            .switch_to(device, gate, &self.feeds, &self.events_tx)
            .await;
        if !self.capture.wants(OwnMedia::Camera) {
            own.release().await;
            tracing::info!("the camera switched after you switched it off, so it was closed again");
            return;
        }
        drop(switching);
        let capturing = own.is_capturing();
        let Err(why) = switched else {
            tracing::info!(device = chosen.name, "the camera uses the one you chose");
            return;
        };
        tracing::warn!(
            device = chosen.name,
            "the camera you chose did not start: {why}"
        );
        self.device_failed(DeviceKind::Camera, chosen.key, why.clone());
        if !capturing {
            self.emit(MediaEvent::Camera(Camera::Failed(why)));
        }
    }

    async fn read_devices(&mut self) {
        let audio = self.audio.clone();
        let listing = match spawn_blocking(move || Listing::read(&audio)).await {
            Ok(listing) => listing,
            Err(e) => {
                tracing::debug!("the call devices could not be listed: {e}");
                return;
            }
        };
        self.listing = listing;
        let lists = self.listing.lists();
        for kind in DeviceKind::ALL {
            let failed = self.failed.of_mut(kind);
            if failed
                .as_ref()
                .is_some_and(|key| !lists.is_connected(kind, key))
            {
                *failed = None;
            }
        }
        if self.reported.as_ref() == Some(lists) {
            return;
        }
        let names = |devices: &[MediaDevice]| -> Vec<String> {
            devices.iter().map(|device| device.name.clone()).collect()
        };
        tracing::info!(
            microphones = ?names(&lists.connected.microphone),
            speakers = ?names(&lists.connected.speaker),
            cameras = ?names(&lists.connected.camera),
            default_microphone = ?lists.defaults.microphone,
            default_speaker = ?lists.defaults.speaker,
            "the call devices changed"
        );
        self.reported = Some(lists.clone());
        self.emit(MediaEvent::Devices(lists.clone()));
    }

    async fn route(&mut self, kind: DeviceKind) {
        loop {
            let chosen = self
                .choices
                .of(kind)
                .resolve(
                    kind,
                    self.listing.lists().connected.of(kind),
                    self.failed.of(kind).as_ref(),
                )
                .cloned();
            let index = self.listing.index_of(kind, chosen.as_ref());
            if *self.routed.of(kind) == Some(index) {
                return;
            }
            let audio = self.audio.clone();
            let selected = spawn_blocking(move || match kind {
                DeviceKind::Microphone => select_microphone(&audio, index),
                DeviceKind::Speaker => select_speaker(&audio, index),
                DeviceKind::Camera => Ok(()),
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            let live = kind == DeviceKind::Microphone && self.microphone_live();
            let selected = selected.and_then(|()| self.record_again(live));
            *self.routed.of_mut(kind) = Some(index);
            let name = chosen.as_ref().map(|device| device.name.as_str());
            let Err(why) = selected else {
                tracing::info!(%kind, device = name, live, "the call uses this device");
                return;
            };
            let Some(device) = chosen else {
                tracing::warn!(%kind, live, "the system default device did not start: {why}");
                if live {
                    self.emit(MediaEvent::Microphone(Microphone::Failed(why)));
                }
                return;
            };
            tracing::warn!(%kind, device = device.name, live, "a call device could not be used: {why}");
            self.device_failed(kind, device.key, why);
        }
    }

    fn microphone_live(&self) -> bool {
        self.capture.wants(OwnMedia::Microphone) && self.microphone.is_some()
    }

    fn record_again(&self, live: bool) -> Result<(), String> {
        if !live {
            return Ok(());
        }
        self.audio.start_recording().map_err(|e| e.to_string())
    }

    async fn close_muted_microphone(&self) {
        if self.capture.wants(OwnMedia::Microphone) || self.microphone.is_none() {
            return;
        }
        let audio = self.audio.clone();
        let closed = spawn_blocking(move || {
            if !audio.is_recording_initialized() {
                return Ok(false);
            }
            audio.stop_recording().map(|()| true)
        })
        .await;
        match closed {
            Ok(Ok(true)) => {
                tracing::info!("closed the muted microphone, which had started recording again");
                self.capture.recording_stopped();
            }
            Ok(Ok(false)) => self.capture.recording_stopped(),
            Ok(Err(e)) => tracing::debug!("the muted microphone did not close: {e}"),
            Err(_) => {}
        }
    }

    fn device_failed(&mut self, kind: DeviceKind, device: DeviceKey, why: String) {
        *self.failed.of_mut(kind) = Some(device.clone());
        self.emit(MediaEvent::DeviceFailed { kind, device, why });
    }

    async fn stop_camera(&mut self) {
        self.capture.camera_shown(None);
        if let Some(own) = self.camera.take() {
            let room = self
                .publishing()
                .map(|connection| Arc::clone(&connection.room));
            own.stop(room.as_deref()).await;
        }
    }

    async fn start_screen(&mut self) {
        if self.screen.as_ref().is_some_and(OwnScreen::is_live) {
            tracing::debug!("the screen share is already running");
            return;
        }
        self.stop_screen().await;
        let Some(gate) = self.capture.screen_gate() else {
            tracing::debug!("the screen share was stopped before it started");
            return;
        };
        let Some(room) = self
            .publishing()
            .map(|connection| Arc::clone(&connection.room))
        else {
            tracing::info!("the screen share waits for the call to connect");
            self.emit(MediaEvent::Screen(ScreenShare::Failed(
                "the call is not connected yet".into(),
            )));
            return;
        };
        self.screen = Some(screen::start(Start {
            room,
            feeds: Arc::clone(&self.feeds),
            events_tx: self.events_tx.clone(),
            gate,
            capturing: self.capture.starting(OwnMedia::Screen),
        }));
    }

    async fn stop_screen(&mut self) {
        if let Some(screen) = self.screen.take() {
            screen.stop().await;
        }
    }

    async fn switch_microphone_on(&mut self) {
        self.read_devices().await;
        self.route(DeviceKind::Microphone).await;
        let Some(track) = &self.microphone else {
            return;
        };
        if !self.capture.wants(OwnMedia::Microphone) {
            tracing::debug!("the microphone was muted again before it was switched on");
            return;
        }
        match self.audio.start_recording() {
            Ok(()) => {
                track.unmute();
                tracing::debug!("switched the microphone on");
                self.emit(MediaEvent::Microphone(Microphone::On));
            }
            Err(e) => {
                tracing::warn!("the microphone did not switch on: {e}");
                self.emit(MediaEvent::Microphone(Microphone::Failed(e.to_string())));
            }
        }
    }
}

fn microphone_options() -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::Microphone,
        dtx: true,
        red: false,
        ..TrackPublishOptions::default()
    }
}

async fn take_back(room: &Room, sid: &TrackSid) {
    if let Err(e) = room.local_participant().unpublish_track(sid).await {
        tracing::debug!("a track published too late did not unpublish: {e}");
    }
}

async fn abandon(sfu: &SfuId, dialling: Dialling) {
    dialling.handle.abort();
    if let Ok(Ok(dialled)) = dialling.handle.await {
        tracing::debug!(%sfu, "closing a call media server connection nobody wants any more");
        dialled.close(sfu).await;
    }
}

impl Drop for LiveKitSession {
    fn drop(&mut self) {
        if !self.connections.is_empty() {
            tracing::warn!(
                connections = self.connections.len(),
                "the call media was dropped without closing its connections"
            );
        }
    }
}
