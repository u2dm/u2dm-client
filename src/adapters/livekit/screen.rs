use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, thread};

use ashpd::desktop::screencast::{Screencast, SourceType};
use ashpd::enumflags2::BitFlags;
use glib::MainContext;
use livekit::options::{TrackPublishOptions, VideoCodec, VideoEncoding};
use livekit::prelude::{LocalTrack, LocalVideoTrack, Room, TrackSource};
use livekit::webrtc::desktop_capturer::{
    CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions, DesktopFrame,
};
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::video_frame::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::error::Elapsed;
use tokio::time::timeout;
use tracing::{Instrument, Span};

use super::feeds::{Feeds, signed};
use crate::adapters::video::camera::CaptureGate;
use crate::domain::call::media::MediaEvent;
use crate::domain::call::video::{FeedId, FrameSize, Framing, ScreenRefusal, ScreenShare};

const TRACK_NAME: &str = "screen";
const OWN_FEED: &str = "own-screen";
const LARGEST: FrameSize = FrameSize::new(1920, 1080);
const FRAME_RATE: f64 = 30.0;
const TOP_BITRATE: u64 = 5_000_000;
const TICK: Duration = Duration::from_millis(33);
const BGRA: u32 = 4;
const STOP_WAIT: Duration = Duration::from_secs(2);
const PORTAL_WAIT: Duration = Duration::from_secs(5);
const SESSION_TYPE: &str = "XDG_SESSION_TYPE";
const WAYLAND_SESSION: &str = "wayland";
const WAYLAND_DISPLAY: &str = "WAYLAND_DISPLAY";

pub(super) async fn refusal() -> Option<ScreenRefusal> {
    if !wayland_session() {
        tracing::info!("screen sharing needs a Wayland session");
        return Some(ScreenRefusal::NotWayland);
    }
    let why = portal_refusal(timeout(PORTAL_WAIT, source_types()).await)?;
    tracing::info!("screen sharing is unavailable: {why}");
    Some(ScreenRefusal::NoPortal)
}

fn portal_refusal(answer: Result<ashpd::Result<BitFlags<SourceType>>, Elapsed>) -> Option<String> {
    match answer {
        Ok(Ok(types)) if !types.is_empty() => None,
        Ok(Ok(_)) => Some("the desktop portal can share no screen and no window".to_owned()),
        Ok(Err(e)) => Some(format!("no desktop portal answers: {e}")),
        Err(_) => Some("the desktop portal did not answer in time".to_owned()),
    }
}

fn wayland_session() -> bool {
    env::var(SESSION_TYPE).is_ok_and(|kind| kind.starts_with(WAYLAND_SESSION))
        && env::var_os(WAYLAND_DISPLAY).is_some()
}

async fn source_types() -> ashpd::Result<BitFlags<SourceType>> {
    Screencast::new().await?.available_source_types().await
}

pub(super) struct OwnScreen {
    gate: CaptureGate,
    stop_tx: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

pub(super) struct Start<L> {
    pub(super) room: Arc<Room>,
    pub(super) feeds: Arc<Feeds>,
    pub(super) events_tx: mpsc::UnboundedSender<MediaEvent>,
    pub(super) gate: CaptureGate,
    pub(super) capturing: L,
}

pub(super) fn start(start: Start<impl Send + 'static>) -> OwnScreen {
    let (stop_tx, stop_rx) = oneshot::channel();
    let gate = start.gate.clone();
    let task = tokio::spawn(share(start, stop_rx).in_current_span());
    OwnScreen {
        gate,
        stop_tx: Some(stop_tx),
        task,
    }
}

impl OwnScreen {
    pub(super) fn is_live(&self) -> bool {
        self.gate.is_open() && !self.task.is_finished()
    }

    pub(super) async fn stop(mut self) {
        if let Some(stop_tx) = self.stop_tx.take()
            && stop_tx.send(()).is_err()
        {
            tracing::debug!("the screen share had already ended");
        }
        if timeout(STOP_WAIT, &mut self.task).await.is_err() {
            tracing::warn!("the screen share did not stop in time");
            self.task.abort();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    NoCapturer,
    Refused,
    Closed { frames: u64 },
    Stopped { frames: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Asked,
    ByItself,
}

impl Stop {
    const fn report(self) -> Option<ScreenShare> {
        match self {
            Self::Asked => None,
            Self::ByItself => Some(ScreenShare::Off),
        }
    }
}

struct Share {
    events_tx: mpsc::UnboundedSender<MediaEvent>,
    stop_rx: oneshot::Receiver<()>,
    ended_rx: oneshot::Receiver<Ended>,
    gate: CaptureGate,
    capture: Capture,
}

async fn share(start: Start<impl Send + 'static>, stop_rx: oneshot::Receiver<()>) {
    let Start {
        room,
        feeds,
        events_tx,
        gate,
        capturing,
    } = start;
    let outlet = Arc::new(Outlet::new(feeds));
    let Some((mut share, first_rx)) = Share::open(&outlet, events_tx, stop_rx, gate, capturing)
    else {
        return;
    };
    let size = match share.first_frame(first_rx).await {
        Ok(size) => size,
        Err(stop) => {
            share.end(stop.report()).await;
            return;
        }
    };
    let published = publish(&room, &outlet, size).await;
    let track = match share.landed(&room, published).await {
        Ok(track) => track,
        Err(screen) => {
            share.end(screen).await;
            return;
        }
    };
    tracing::info!(
        width = size.width,
        height = size.height,
        "sharing your screen"
    );
    report(&share.events_tx, ScreenShare::On(outlet.preview.clone()));
    let stop = share.until_stopped().await;
    unpublish(&room, &track).await;
    share.end(stop.report()).await;
}

async fn publish(room: &Room, outlet: &Outlet, size: FrameSize) -> Result<LocalVideoTrack, String> {
    let source = NativeVideoSource::new(
        VideoResolution {
            width: size.width,
            height: size.height,
        },
        true,
    );
    outlet.install(source.clone());
    let track = LocalVideoTrack::create_video_track(TRACK_NAME, RtcVideoSource::Native(source));
    room.local_participant()
        .publish_track(LocalTrack::Video(track.clone()), publish_options())
        .await
        .map_err(|e| e.to_string())?;
    Ok(track)
}

impl Share {
    fn open(
        outlet: &Arc<Outlet>,
        events_tx: mpsc::UnboundedSender<MediaEvent>,
        stop_rx: oneshot::Receiver<()>,
        gate: CaptureGate,
        capturing: impl Send + 'static,
    ) -> Option<(Self, oneshot::Receiver<FrameSize>)> {
        if !gate.is_open() {
            tracing::debug!("the screen share was stopped before it asked the desktop");
            return None;
        }
        let (first_tx, first_rx) = oneshot::channel();
        let (ended_tx, ended_rx) = oneshot::channel();
        let going = Arc::new(Going::new(gate.clone()));
        match Capture::start(Arc::clone(outlet), going, capturing, first_tx, ended_tx) {
            Ok(capture) => {
                tracing::info!("asking the desktop what to share");
                let share = Self {
                    events_tx,
                    stop_rx,
                    ended_rx,
                    gate,
                    capture,
                };
                Some((share, first_rx))
            }
            Err(why) => {
                tracing::warn!("the screen share did not start: {why}");
                report(&events_tx, ScreenShare::Failed(why));
                None
            }
        }
    }

    async fn first_frame(
        &mut self,
        first_rx: oneshot::Receiver<FrameSize>,
    ) -> Result<FrameSize, Stop> {
        let first = tokio::select! {
            _ = &mut self.stop_rx => {
                tracing::info!("you stopped the screen share before choosing what to share");
                return Err(Stop::Asked);
            }
            ended = &mut self.ended_rx => return Err(unstarted(ended.ok())),
            size = first_rx => size,
        };
        if let Ok(size) = first {
            return Ok(size);
        }
        Err(unstarted((&mut self.ended_rx).await.ok()))
    }

    async fn landed(
        &self,
        room: &Room,
        published: Result<LocalVideoTrack, String>,
    ) -> Result<LocalVideoTrack, Option<ScreenShare>> {
        if self.gate.is_open() {
            return published.map_err(|why| {
                tracing::warn!("the screen share could not be published: {why}");
                Some(ScreenShare::Failed(why))
            });
        }
        take_back(room, published).await;
        Err(None)
    }

    async fn until_stopped(&mut self) -> Stop {
        let ended = tokio::select! {
            _ = &mut self.stop_rx => None,
            ended = &mut self.ended_rx => Some(ended.ok()),
        };
        match ended {
            None | Some(Some(Ended::Stopped { .. })) => {
                tracing::info!("stopping the screen share");
                Stop::Asked
            }
            Some(ended) => {
                log_ended(ended);
                Stop::ByItself
            }
        }
    }

    async fn end(mut self, screen: Option<ScreenShare>) {
        self.capture.stop().await;
        if let Ok(Ended::Stopped { frames }) = self.ended_rx.try_recv() {
            tracing::debug!(frames, "the screen capture stopped");
        }
        if let Some(screen) = screen {
            report(&self.events_tx, screen);
        }
    }
}

fn log_ended(ended: Option<Ended>) {
    if let Some(Ended::Closed { frames }) = ended {
        tracing::info!(frames, "the desktop ended the screen share");
    } else {
        tracing::info!(?ended, "the screen share ended");
    }
}

async fn take_back(room: &Room, published: Result<LocalVideoTrack, String>) {
    match published {
        Ok(track) => {
            unpublish(room, &track).await;
            tracing::info!(
                "the screen share was published after you stopped it, so it was taken back"
            );
        }
        Err(why) => tracing::debug!("a screen share you stopped could not be published: {why}"),
    }
}

fn unstarted(ended: Option<Ended>) -> Stop {
    if matches!(ended, Some(Ended::Stopped { .. })) {
        tracing::info!("you stopped the screen share before choosing what to share");
        return Stop::Asked;
    }
    log_unstarted(ended);
    Stop::ByItself
}

fn log_unstarted(ended: Option<Ended>) {
    match ended {
        Some(Ended::NoCapturer) => {
            tracing::warn!("the screen share did not start: no screen capturer for this desktop");
        }
        Some(Ended::Refused) => tracing::info!(
            "the screen share did not start: the picker was closed, or the desktop portal or PipeWire refused"
        ),
        other => tracing::info!(ended = ?other, "the screen share ended before its first picture"),
    }
}

fn report(events_tx: &mpsc::UnboundedSender<MediaEvent>, screen: ScreenShare) {
    if events_tx.send(MediaEvent::Screen(screen)).is_err() {
        tracing::debug!("the app stopped listening to the screen share");
    }
}

fn publish_options() -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::Screenshare,
        video_codec: VideoCodec::VP8,
        video_encoding: Some(VideoEncoding {
            max_bitrate: TOP_BITRATE,
            max_framerate: FRAME_RATE,
        }),
        simulcast: true,
        ..TrackPublishOptions::default()
    }
}

async fn unpublish(room: &Room, track: &LocalVideoTrack) {
    let unpublished = room.local_participant().unpublish_track(&track.sid()).await;
    if let Err(e) = unpublished {
        tracing::debug!("the screen track did not unpublish: {e}");
    }
}

struct Outlet {
    source: Mutex<Option<NativeVideoSource>>,
    feeds: Arc<Feeds>,
    preview: FeedId,
}

impl Outlet {
    fn new(feeds: Arc<Feeds>) -> Self {
        Self {
            source: Mutex::new(None),
            feeds,
            preview: FeedId::new(OWN_FEED),
        }
    }

    fn install(&self, source: NativeVideoSource) {
        if let Ok(mut slot) = self.source.lock() {
            *slot = Some(source);
        }
    }

    fn send(&self, frame: &VideoFrame<I420Buffer>) {
        if let Ok(slot) = self.source.lock()
            && let Some(source) = slot.as_ref()
        {
            source.capture_frame(frame);
        }
        self.feeds.push_local(&self.preview, &frame.buffer);
    }
}

struct Going {
    own: AtomicBool,
    gate: CaptureGate,
}

impl Going {
    const fn new(gate: CaptureGate) -> Self {
        Self {
            own: AtomicBool::new(true),
            gate,
        }
    }

    fn goes_on(&self) -> bool {
        self.own.load(Ordering::Acquire) && self.gate.is_open()
    }

    fn stop(&self) {
        self.own.store(false, Ordering::Release);
    }
}

struct Capture {
    going: Arc<Going>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Capture {
    fn start(
        outlet: Arc<Outlet>,
        going: Arc<Going>,
        capturing: impl Send + 'static,
        first_tx: oneshot::Sender<FrameSize>,
        ended_tx: oneshot::Sender<Ended>,
    ) -> Result<Self, String> {
        let span = Span::current();
        let thread = thread::Builder::new()
            .name("u2dm-screen".into())
            .spawn({
                let going = Arc::clone(&going);
                move || {
                    let _in_call = span.enter();
                    let ended = capture_on_own_context(&going, outlet, first_tx);
                    drop(capturing);
                    if ended_tx.send(ended).is_err() {
                        tracing::debug!("nobody waits for the screen capture any more");
                    }
                }
            })
            .map_err(|e| format!("no thread for the screen share: {e}"))?;
        Ok(Self {
            going,
            thread: Some(thread),
        })
    }

    async fn stop(mut self) {
        self.going.stop();
        let Some(thread) = self.thread.take() else {
            return;
        };
        let joined = spawn_blocking(move || thread.join().is_ok()).await;
        if !matches!(joined, Ok(true)) {
            tracing::warn!("the screen capture thread did not stop cleanly");
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.going.stop();
    }
}

fn capture_on_own_context(
    going: &Going,
    outlet: Arc<Outlet>,
    first_tx: oneshot::Sender<FrameSize>,
) -> Ended {
    let context = MainContext::new();
    match context.with_thread_default(|| capture(&context, going, outlet, first_tx)) {
        Ok(ended) => ended,
        Err(e) => {
            tracing::warn!("the screen share has no GLib main context of its own: {e}");
            Ended::NoCapturer
        }
    }
}

fn capture(
    context: &MainContext,
    going: &Going,
    outlet: Arc<Outlet>,
    first_tx: oneshot::Sender<FrameSize>,
) -> Ended {
    if !going.goes_on() {
        return Ended::Stopped { frames: 0 };
    }
    let mut options = DesktopCapturerOptions::new(DesktopCaptureSourceType::Generic);
    options.set_include_cursor(true);
    let Some(mut capturer) = DesktopCapturer::new(options) else {
        return Ended::NoCapturer;
    };
    let pump = Arc::new(Pump {
        outlet,
        first_tx: Mutex::new(Some(first_tx)),
        frames: AtomicU64::new(0),
        ended: AtomicBool::new(false),
    });
    capturer.start_capture(None, {
        let pump = Arc::clone(&pump);
        move |result| pump.take(result)
    });
    while going.goes_on() && !pump.ended.load(Ordering::Acquire) {
        while context.iteration(false) {}
        capturer.capture_frame();
        thread::sleep(TICK);
    }
    drop(capturer);
    while context.iteration(false) {}
    pump.outcome(going)
}

struct Pump {
    outlet: Arc<Outlet>,
    first_tx: Mutex<Option<oneshot::Sender<FrameSize>>>,
    frames: AtomicU64,
    ended: AtomicBool,
}

impl Pump {
    fn take(&self, result: Result<DesktopFrame, CaptureError>) {
        match result {
            Ok(frame) => self.frame(&frame),
            Err(CaptureError::Temporary) => {}
            Err(CaptureError::Permanent) => self.ended.store(true, Ordering::Release),
        }
    }

    fn frame(&self, frame: &DesktopFrame) {
        let Some(buffer) = converted(frame) else {
            return;
        };
        if self.frames.fetch_add(1, Ordering::AcqRel) == 0 {
            self.first(FrameSize::new(buffer.width(), buffer.height()));
        }
        self.outlet.send(&VideoFrame {
            rotation: VideoRotation::VideoRotation0,
            timestamp_us: 0,
            frame_metadata: None,
            buffer,
        });
    }

    fn first(&self, size: FrameSize) {
        let first_tx = self.first_tx.lock().ok().and_then(|mut slot| slot.take());
        if let Some(first_tx) = first_tx
            && first_tx.send(size).is_err()
        {
            tracing::debug!("nobody waits for the screen share's first picture");
        }
    }

    fn outcome(&self, going: &Going) -> Ended {
        let frames = self.frames.load(Ordering::Acquire);
        match (going.goes_on(), frames) {
            (false, _) => Ended::Stopped { frames },
            (true, 0) => Ended::Refused,
            (true, _) => Ended::Closed { frames },
        }
    }
}

fn converted(frame: &DesktopFrame) -> Option<I420Buffer> {
    let width = u32::try_from(frame.width()).ok().filter(|side| *side > 0)?;
    let height = u32::try_from(frame.height())
        .ok()
        .filter(|side| *side > 0)?;
    let stride = frame.stride();
    let data = frame.data();
    let needed = usize::try_from(u64::from(stride) * u64::from(height)).ok()?;
    if stride < width.checked_mul(BGRA)? || data.len() < needed {
        return None;
    }
    let mut i420 = I420Buffer::new(width, height);
    let (stride_y, stride_u, stride_v) = i420.strides();
    let (y, u, v) = i420.data_mut();
    yuv_helper::argb_to_i420(
        data,
        stride,
        y,
        stride_y,
        u,
        stride_u,
        v,
        stride_v,
        frame.width(),
        frame.height(),
    );
    let captured = FrameSize::new(width, height);
    let sent = captured.framed(LARGEST, Framing::Contain);
    Some(if sent == captured {
        i420
    } else {
        i420.scale(signed(sent.width), signed(sent.height))
    })
}
