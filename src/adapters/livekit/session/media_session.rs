use std::future::poll_fn;
use std::sync::Arc;

use async_trait::async_trait;
use livekit::webrtc::stats::RtcStats;
use tokio_util::task::AbortOnDropHandle;
use tracing::Instrument;

use super::{Dialling, LiveKitSession, abandon};
use crate::adapters::livekit::connection::{self, Connection, hear_as_chosen, use_own_index};
use crate::adapters::livekit::{e2ee, stats};
use crate::domain::call::device_test::{amplitude_loudness, loudness_percent};
use crate::domain::call::devices::{DeviceChoice, DeviceKind};
use crate::domain::call::identity::MediaIdentity;
use crate::domain::call::keys::{KeyIndex, MediaKey};
use crate::domain::call::media::{MediaEvent, OwnMedia, SfuState};
use crate::domain::call::sfu::{SfuGrant, SfuId};
use crate::ports::call::{CaptureSwitch, ConnectedSfu, MediaSession};

#[async_trait]
impl MediaSession for LiveKitSession {
    fn capture(&self) -> Arc<dyn CaptureSwitch> {
        Arc::clone(&self.capture) as Arc<dyn CaptureSwitch>
    }

    fn dial(&mut self, grant: SfuGrant) {
        let sfu = grant.sfu.clone();
        if self.connections.contains_key(&sfu) || self.dialling.contains_key(&sfu) {
            tracing::debug!(%sfu, "already connected or connecting to this call media server");
            return;
        }
        self.emit(MediaEvent::Sfu {
            sfu: sfu.clone(),
            state: SfuState::Connecting,
        });
        let role = grant.role;
        let keys = self.keys_for_new_connection();
        let handle = tokio::spawn(connection::dial(grant, keys.clone()).in_current_span());
        self.dialling.insert(
            sfu,
            Dialling {
                role,
                keys,
                handle: AbortOnDropHandle::new(handle),
            },
        );
    }

    async fn next_connected(&mut self) -> ConnectedSfu {
        loop {
            let finished = poll_fn(|cx| self.finished_dial(cx)).await;
            match finished.dialled {
                Ok(dialled) => return self.adopt(finished.sfu, finished.role, dialled),
                Err(why) => self.dial_failed(finished.sfu, why),
            }
        }
    }

    async fn disconnect(&mut self, sfu: &SfuId) {
        if let Some(dialling) = self.dialling.remove(sfu) {
            abandon(sfu, dialling).await;
        }
        if let Some(connection) = self.connections.remove(sfu) {
            connection.close(sfu).await;
        }
        self.feeds.forget_server(sfu);
    }

    async fn set_microphone(&mut self, on: bool) {
        if on != self.capture.wants(OwnMedia::Microphone) {
            tracing::debug!(on, "a later microphone switch replaces this one");
        } else if !on {
            self.capture.stop_microphone();
            tracing::debug!("switched the microphone off");
        } else if self.microphone.is_some() {
            self.switch_microphone_on().await;
        } else {
            self.publish_microphone().await;
        }
    }

    async fn set_camera(&mut self, on: bool) {
        if on != self.capture.wants(OwnMedia::Camera) {
            tracing::debug!(on, "a later camera switch replaces this one");
        } else if on {
            self.failed.camera = None;
            self.start_camera().await;
        } else {
            self.stop_camera().await;
        }
    }

    async fn use_device(&mut self, kind: DeviceKind, choice: DeviceChoice) {
        *self.choices.of_mut(kind) = choice;
        *self.failed.of_mut(kind) = None;
        self.read_devices().await;
        match kind {
            DeviceKind::Camera => self.follow_camera().await,
            DeviceKind::Microphone | DeviceKind::Speaker => self.route(kind).await,
        }
    }

    async fn refresh_devices(&mut self) {
        self.read_devices().await;
        self.route(DeviceKind::Microphone).await;
        self.route(DeviceKind::Speaker).await;
        self.follow_camera().await;
        self.close_muted_microphone().await;
    }

    async fn set_screen_share(&mut self, on: bool) {
        if on != self.capture.wants(OwnMedia::Screen) {
            tracing::debug!(on, "a later screen share switch replaces this one");
        } else if on {
            self.start_screen().await;
        } else {
            tracing::debug!("the screen share stopped capturing when you switched it off");
        }
    }

    async fn set_own_key(&mut self, index: KeyIndex, key: &MediaKey) {
        self.own_keys.retain(|(known, _)| *known != index);
        self.own_keys.push((index, key.clone()));
        if !self.encrypted {
            return;
        }
        for connection in self.connections.values() {
            connection.install_own_key(index, key);
        }
        tracing::debug!(%index, "installed your call key");
    }

    async fn use_own_key(&mut self, index: KeyIndex) {
        if let Ok(mut current) = self.own_index.lock() {
            *current = Some(index);
        }
        for connection in self.connections.values() {
            use_own_index(&connection.room, index);
        }
        tracing::debug!(%index, "encrypting your call media with a new key");
    }

    async fn set_key(&mut self, identities: &[MediaIdentity], index: KeyIndex, key: &MediaKey) {
        if !self.encrypted {
            return;
        }
        for member in identities {
            self.member_keys
                .insert((member.clone(), index), key.clone());
        }
        for provider in self.key_providers() {
            for member in identities {
                e2ee::install_member_key(provider, member, index, key);
            }
        }
    }

    async fn sample_microphone(&mut self) {
        let Some(track) = self
            .microphone
            .as_ref()
            .filter(|_| self.capture.wants(OwnMedia::Microphone))
        else {
            return;
        };
        let stats = match track.get_stats().await {
            Ok(stats) => stats,
            Err(e) => {
                tracing::debug!("your microphone's level could not be read: {e}");
                return;
            }
        };
        let amplitude = stats.iter().find_map(|stats| match stats {
            RtcStats::MediaSource(source) if source.source.kind == "audio" => {
                Some(source.audio.audio_level)
            }
            _ => None,
        });
        if let Some(amplitude) = amplitude {
            self.emit(MediaEvent::MicrophoneLevel(loudness_percent(
                amplitude_loudness(amplitude),
            )));
        }
    }

    async fn sample_connections(&mut self) {
        let mut readings = Vec::new();
        for (sfu, connection) in &self.connections {
            if let Some(reading) = stats::reading(sfu, &connection.room).await {
                readings.push(reading);
            }
        }
        self.emit(MediaEvent::Connections(readings));
    }

    async fn set_unheard(&mut self, identities: &[MediaIdentity]) {
        if let Ok(mut unheard) = self.unheard.lock() {
            *unheard = identities.iter().cloned().collect();
        }
        for (sfu, connection) in &self.connections {
            hear_as_chosen(&connection.room, &self.unheard, sfu);
        }
    }

    async fn close(mut self: Box<Self>) {
        let dialling: Vec<(SfuId, Dialling)> = self.dialling.drain().collect();
        for (_, abandoned) in &dialling {
            abandoned.handle.abort();
        }
        for media in OwnMedia::ALL {
            self.capture.switch(media, false);
        }
        if let Some(screen) = self.screen.take() {
            screen.stop().await;
        }
        if let Some(own) = self.camera.take() {
            own.stop(None).await;
        }
        for (sfu, abandoned) in dialling {
            abandon(&sfu, abandoned).await;
        }
        let connections: Vec<(SfuId, Connection)> = self.connections.drain().collect();
        for (sfu, connection) in connections {
            connection.close(&sfu).await;
        }
        if let Err(e) = self.audio.stop_recording() {
            tracing::debug!("the microphone did not stop after the call closed: {e}");
        }
        self.feeds.clear();
    }
}
