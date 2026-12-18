use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::{Instant, MissedTickBehavior, interval_at, timeout};

use crate::app::event::{AppEvent, CallEvent};
use crate::app::input::EventSender;
use crate::domain::call::devices::{DeviceChoice, DeviceKind};
use crate::domain::call::identity::MediaIdentity;
use crate::domain::call::keys::{KeyIndex, MediaKey};
use crate::domain::call::media::{MediaEvent, MediaSetup, OwnMedia};
use crate::domain::call::sfu::{SfuGrant, SfuId, SfuRole};
use crate::ports::call::{CallMediaPort, CaptureSwitch, ConnectedSfu, MediaSession};

pub(super) const DEVICE_POLL: Duration = Duration::from_secs(2);
const MICROPHONE_SAMPLE: Duration = Duration::from_millis(100);
const CONNECTION_SAMPLE: Duration = Duration::from_secs(1);
pub(super) const MEDIA_TURN_SHARES: u32 = 2;
const MEDIA_HANDOVER_WAIT: Duration = Duration::from_secs(10);
const QUEUED_WHEN_CONNECTED: [OwnMedia; 2] = [OwnMedia::Microphone, OwnMedia::Camera];

pub(super) enum MediaCommand {
    Connect(Box<SfuGrant>),
    Disconnect(SfuId),
    Microphone(Switch),
    Camera(Switch),
    ScreenShare(Switch),
    Device(DeviceKind, DeviceChoice),
    RefreshDevices,
    OwnKey(KeyIndex, MediaKey),
    UseOwnKey(KeyIndex),
    Key(Vec<MediaIdentity>, KeyIndex, MediaKey),
    Unheard(Vec<MediaIdentity>),
    WatchMicrophone(bool),
    WatchConnections(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Switch {
    On,
    Off { serial: u64 },
}

impl Switch {
    const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct MediaWants {
    microphone: bool,
    camera: bool,
    screen: bool,
    watched: Watched,
}

#[derive(Debug, Clone, Copy, Default)]
struct Watched {
    microphone: bool,
    connections: bool,
}

impl MediaWants {
    const fn of(self, media: OwnMedia) -> bool {
        match media {
            OwnMedia::Microphone => self.microphone,
            OwnMedia::Camera => self.camera,
            OwnMedia::Screen => self.screen,
        }
    }

    const fn set(&mut self, media: OwnMedia, on: bool) {
        match media {
            OwnMedia::Microphone => self.microphone = on,
            OwnMedia::Camera => self.camera = on,
            OwnMedia::Screen => self.screen = on,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Unconfirmed {
    microphone: Option<u64>,
    camera: Option<u64>,
    screen: Option<u64>,
}

impl Unconfirmed {
    const fn of_mut(&mut self, media: OwnMedia) -> &mut Option<u64> {
        match media {
            OwnMedia::Microphone => &mut self.microphone,
            OwnMedia::Camera => &mut self.camera,
            OwnMedia::Screen => &mut self.screen,
        }
    }
}

enum Work {
    Command(MediaCommand),
    Refresh,
    SampleMicrophone,
    SampleConnections,
}

impl Work {
    const fn switch(media: OwnMedia, switch: Switch) -> Self {
        Self::Command(match media {
            OwnMedia::Microphone => MediaCommand::Microphone(switch),
            OwnMedia::Camera => MediaCommand::Camera(switch),
            OwnMedia::Screen => MediaCommand::ScreenShare(switch),
        })
    }

    const fn switch_of(&mut self, media: OwnMedia) -> Option<&mut Switch> {
        match (self, media) {
            (Self::Command(MediaCommand::Microphone(switch)), OwnMedia::Microphone)
            | (Self::Command(MediaCommand::Camera(switch)), OwnMedia::Camera)
            | (Self::Command(MediaCommand::ScreenShare(switch)), OwnMedia::Screen) => Some(switch),
            _ => None,
        }
    }

    const fn starts(&self) -> bool {
        matches!(
            self,
            Self::Command(
                MediaCommand::Microphone(Switch::On)
                    | MediaCommand::Camera(Switch::On)
                    | MediaCommand::ScreenShare(Switch::On)
            )
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Done,
    Left,
}

struct Driving {
    capture: Arc<dyn CaptureSwitch>,
    settles: Arc<Notify>,
    media_tx: mpsc::UnboundedSender<MediaEvent>,
    wants: MediaWants,
    unconfirmed: Unconfirmed,
    backlog: VecDeque<Work>,
}

impl Driving {
    fn new(capture: Arc<dyn CaptureSwitch>, media_tx: mpsc::UnboundedSender<MediaEvent>) -> Self {
        Self {
            settles: capture.settles(),
            capture,
            media_tx,
            wants: MediaWants::default(),
            unconfirmed: Unconfirmed::default(),
            backlog: VecDeque::new(),
        }
    }

    fn heed(&mut self, command: MediaCommand) {
        match command {
            MediaCommand::Microphone(switch) => self.switch(OwnMedia::Microphone, switch),
            MediaCommand::Camera(switch) => self.switch(OwnMedia::Camera, switch),
            MediaCommand::ScreenShare(switch) => self.switch(OwnMedia::Screen, switch),
            MediaCommand::WatchMicrophone(on) => self.wants.watched.microphone = on,
            MediaCommand::WatchConnections(on) => self.wants.watched.connections = on,
            command => self.backlog.push_back(Work::Command(command)),
        }
    }

    fn switch(&mut self, media: OwnMedia, switch: Switch) {
        let on = switch.is_on();
        self.wants.set(media, on);
        self.capture.switch(media, on);
        *self.unconfirmed.of_mut(media) = match switch {
            Switch::On => None,
            Switch::Off { serial } => Some(serial),
        };
        self.queue(media, switch);
        self.confirm(media);
    }

    fn queue(&mut self, media: OwnMedia, switch: Switch) {
        match self
            .backlog
            .iter_mut()
            .find_map(|work| work.switch_of(media))
        {
            Some(queued) => *queued = switch,
            None => self.backlog.push_back(Work::switch(media, switch)),
        }
    }

    fn connected(&mut self, connected: &ConnectedSfu) {
        if connected.role != SfuRole::Publish {
            return;
        }
        tracing::debug!(
            sfu = %connected.sfu,
            microphone = self.wants.microphone,
            camera = self.wants.camera,
            "sending what the call wants now that it is connected"
        );
        for media in QUEUED_WHEN_CONNECTED {
            if self.wants.of(media) {
                self.queue(media, Switch::On);
            }
        }
    }

    fn confirm(&mut self, media: OwnMedia) {
        let Some(serial) = *self.unconfirmed.of_mut(media) else {
            return;
        };
        if !self.capture.settled(media) {
            tracing::debug!(%media, serial, "the stop waits for what was starting the device");
            return;
        }
        *self.unconfirmed.of_mut(media) = None;
        tracing::debug!(%media, serial, "nothing captures from the device you switched off");
        if self
            .media_tx
            .send(MediaEvent::Stopped { media, serial })
            .is_err()
        {
            tracing::debug!("the call media stopped forwarding its news");
        }
    }

    fn confirm_all(&mut self) {
        for media in OwnMedia::ALL {
            self.confirm(media);
        }
    }

    fn leave(&self) {
        for media in OwnMedia::ALL {
            self.capture.switch(media, false);
        }
    }

    async fn beside(
        &mut self,
        work: impl Future<Output = ()>,
        starts: bool,
        commands: &mut mpsc::UnboundedReceiver<MediaCommand>,
    ) -> Ended {
        let mut work = pin!(work);
        let settles = Arc::clone(&self.settles);
        loop {
            tokio::select! {
                biased;
                command = commands.recv() => match command {
                    Some(command) if !commands.is_closed() => self.heed(command),
                    Some(_) | None => {
                        self.leave();
                        if !starts {
                            work.await;
                        }
                        return Ended::Left;
                    }
                },
                () = settles.notified() => self.confirm_all(),
                () = &mut work => return Ended::Done,
            }
        }
    }
}

pub(super) struct MediaDriver {
    pub(super) port: Arc<dyn CallMediaPort>,
    pub(super) setup: MediaSetup,
    pub(super) events: EventSender,
    pub(super) call: u64,
    pub(super) turn: Arc<Semaphore>,
}

impl MediaDriver {
    pub(super) async fn run(self, mut commands: mpsc::UnboundedReceiver<MediaCommand>) {
        let Some(turn) = self.take_turn(&commands).await else {
            return;
        };
        let (media_tx, media_rx) = mpsc::unbounded_channel();
        let Some(mut session) = self.open(&commands, media_tx.clone()).await else {
            return;
        };
        let forward = forward_media(&self.events, self.call, media_rx);
        let drive = drive(session.as_mut(), &mut commands, media_tx);
        tokio::select! {
            () = forward => {}
            () = drive => {}
        }
        session.close().await;
        drop(turn);
        tracing::debug!(call = self.call, "closed the call media");
    }

    async fn open(
        &self,
        commands: &mpsc::UnboundedReceiver<MediaCommand>,
        media_tx: mpsc::UnboundedSender<MediaEvent>,
    ) -> Option<Box<dyn MediaSession>> {
        if commands.is_closed() {
            tracing::debug!(call = self.call, "the call ended before its media opened");
            return None;
        }
        match self.port.open(self.setup.clone(), media_tx).await {
            Ok(session) => Some(session),
            Err(e) => {
                tracing::warn!("call media did not open: {e}");
                self.send(CallEvent::MediaFailed {
                    call: self.call,
                    why: e.to_string(),
                });
                None
            }
        }
    }

    async fn take_turn(
        &self,
        commands: &mpsc::UnboundedReceiver<MediaCommand>,
    ) -> Option<OwnedSemaphorePermit> {
        let every_share = Arc::clone(&self.turn).acquire_many_owned(MEDIA_TURN_SHARES);
        match timeout(MEDIA_HANDOVER_WAIT, every_share).await {
            Ok(Ok(turn)) => Some(turn),
            Ok(Err(e)) => {
                tracing::debug!(call = self.call, "the call media cannot take its turn: {e}");
                None
            }
            Err(_) if commands.is_closed() => {
                tracing::debug!(
                    call = self.call,
                    "the call ended while its media waited for the last one to close"
                );
                None
            }
            Err(_) => {
                tracing::warn!(
                    call = self.call,
                    "the previous call's media did not close in time"
                );
                self.send(CallEvent::MediaFailed {
                    call: self.call,
                    why: "the previous call's media did not close".into(),
                });
                None
            }
        }
    }

    fn send(&self, event: CallEvent) {
        if self.events.send(AppEvent::Call(event)).is_err() {
            tracing::debug!("the app stopped before hearing from the call media");
        }
    }
}

async fn drive(
    session: &mut dyn MediaSession,
    commands: &mut mpsc::UnboundedReceiver<MediaCommand>,
    media_tx: mpsc::UnboundedSender<MediaEvent>,
) {
    let mut driving = Driving::new(session.capture(), media_tx);
    let settles = Arc::clone(&driving.settles);
    let mut devices = interval_at(Instant::now() + DEVICE_POLL, DEVICE_POLL);
    devices.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut microphone = interval_at(Instant::now(), MICROPHONE_SAMPLE);
    microphone.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut connections = interval_at(Instant::now(), CONNECTION_SAMPLE);
    connections.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        let work = if let Some(work) = driving.backlog.pop_front() {
            work
        } else {
            tokio::select! {
                biased;
                command = commands.recv() => match command {
                    Some(command) if !commands.is_closed() => {
                        driving.heed(command);
                        continue;
                    }
                    Some(_) | None => {
                        driving.leave();
                        return;
                    }
                },
                connected = session.next_connected() => {
                    driving.connected(&connected);
                    continue;
                }
                () = settles.notified() => {
                    driving.confirm_all();
                    continue;
                }
                _ = devices.tick() => Work::Refresh,
                _ = microphone.tick(), if driving.wants.watched.microphone => Work::SampleMicrophone,
                _ = connections.tick(), if driving.wants.watched.connections => Work::SampleConnections,
            }
        };
        let starts = work.starts();
        let ended = driving
            .beside(perform(session, work), starts, commands)
            .await;
        if ended == Ended::Left {
            return;
        }
        driving.confirm_all();
    }
}

async fn forward_media(
    events: &EventSender,
    call: u64,
    mut media_rx: mpsc::UnboundedReceiver<MediaEvent>,
) {
    while let Some(event) = media_rx.recv().await {
        if events
            .send(AppEvent::Call(CallEvent::Media { call, event }))
            .is_err()
        {
            return;
        }
    }
}

async fn perform(session: &mut dyn MediaSession, work: Work) {
    match work {
        Work::Command(command) => apply(session, command).await,
        Work::Refresh => session.refresh_devices().await,
        Work::SampleMicrophone => session.sample_microphone().await,
        Work::SampleConnections => session.sample_connections().await,
    }
}

async fn apply(session: &mut dyn MediaSession, command: MediaCommand) {
    match command {
        MediaCommand::Connect(grant) => session.dial(*grant),
        MediaCommand::Disconnect(sfu) => session.disconnect(&sfu).await,
        MediaCommand::Microphone(switch) => session.set_microphone(switch.is_on()).await,
        MediaCommand::Camera(switch) => session.set_camera(switch.is_on()).await,
        MediaCommand::ScreenShare(switch) => session.set_screen_share(switch.is_on()).await,
        MediaCommand::Device(kind, choice) => session.use_device(kind, choice).await,
        MediaCommand::RefreshDevices => session.refresh_devices().await,
        MediaCommand::OwnKey(index, key) => session.set_own_key(index, &key).await,
        MediaCommand::UseOwnKey(index) => session.use_own_key(index).await,
        MediaCommand::Key(identities, index, key) => {
            session.set_key(&identities, index, &key).await;
        }
        MediaCommand::Unheard(identities) => session.set_unheard(&identities).await,
        MediaCommand::WatchMicrophone(_) | MediaCommand::WatchConnections(_) => {}
    }
}
