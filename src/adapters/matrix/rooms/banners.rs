use std::sync::Arc;

use async_trait::async_trait;
use matrix_sdk::Room;
use matrix_sdk::ruma::OwnedRoomId;
use matrix_sdk::ruma::api::client::state::get_state_event_for_key::v3::Request as StateRequest;
use matrix_sdk::ruma::events::room::redaction::SyncRoomRedactionEvent;
use matrix_sdk::ruma::events::{AnySyncStateEvent, StateEventType};
use matrix_sdk::ruma::serde::Raw;
use serde::Deserialize;
use serde_json::{Map, Value};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc};

use super::pictures::{picture_content, uploaded_picture};
use super::state_writes::{refuse_unpermitted, write_setting};
use crate::adapters::matrix::requests::absent_as_none;
use crate::adapters::matrix::session::ClientHandle;
use crate::adapters::room_banner::{BANNER_STATE_KEY, BannerType, banner_in};
use crate::domain::banner::Banner;
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::domain::room_edit::RoomSetting;
use crate::error::{AppError, Result};
use crate::ports::matrix::RoomBannerPort;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Slot {
    #[default]
    Absent,
    Present(Option<Banner>),
}

#[derive(Debug, Default)]
struct BannerSlots {
    unstable: Slot,
    stable: Slot,
}

impl BannerSlots {
    fn resolve(&self) -> Option<Banner> {
        match (&self.unstable, &self.stable) {
            (Slot::Present(banner), _) | (Slot::Absent, Slot::Present(banner)) => banner.clone(),
            (Slot::Absent, Slot::Absent) => None,
        }
    }

    fn set(&mut self, kind: BannerType, slot: Slot) {
        match kind {
            BannerType::Unstable => self.unstable = slot,
            BannerType::Stable => self.stable = slot,
        }
    }
}

struct SeenBanner {
    kind: BannerType,
    banner: Option<Banner>,
}

const WRITTEN_CAP: usize = 8;

enum Seen {
    Banner(SeenBanner),
    Redaction,
    Written,
}

#[derive(Deserialize)]
struct StateEventJson {
    #[serde(rename = "type")]
    event_type: String,
    state_key: String,
    #[serde(default)]
    content: Option<Value>,
}

fn seen_banner(event: &Raw<AnySyncStateEvent>) -> Option<SeenBanner> {
    let state = event.deserialize_as_unchecked::<StateEventJson>().ok()?;
    let kind = BannerType::of(&state.event_type)?;
    (state.state_key == BANNER_STATE_KEY).then(|| SeenBanner {
        kind,
        banner: banner_in(state.content.as_ref()),
    })
}

async fn fetch_slot(room: &Room, kind: BannerType) -> Result<Slot> {
    let request = StateRequest::new(
        room.room_id().to_owned(),
        StateEventType::from(kind.name()),
        BANNER_STATE_KEY.to_owned(),
    );
    let Some(response) = absent_as_none(room.client().send(request).await)? else {
        return Ok(Slot::Absent);
    };
    let content =
        serde_json::from_str::<Value>(response.event_or_content.get()).map_err(AppError::other)?;
    Ok(Slot::Present(banner_in(Some(&content))))
}

async fn fetch_slots(room: &Room) -> Result<BannerSlots> {
    let (unstable, stable) = tokio::join!(
        fetch_slot(room, BannerType::Unstable),
        fetch_slot(room, BannerType::Stable)
    );
    Ok(BannerSlots {
        unstable: unstable?,
        stable: stable?,
    })
}

async fn read_again(
    room: &Room,
    slots: &mut BannerSlots,
    seen: &mut mpsc::UnboundedReceiver<Seen>,
) {
    while let Ok(next) = seen.try_recv() {
        if let Seen::Banner(SeenBanner { kind, banner }) = next {
            slots.set(kind, Slot::Present(banner));
        }
    }
    match fetch_slots(room).await {
        Ok(fresh) => *slots = fresh,
        Err(e) => {
            tracing::debug!(room = %room.room_id(), "could not read the room's banner again: {e}");
        }
    }
}

async fn follow(
    room: &Room,
    banner_tx: mpsc::Sender<Option<Banner>>,
    mut written: broadcast::Receiver<OwnedRoomId>,
) -> Result<()> {
    let client = room.client();
    let (seen_tx, mut seen) = mpsc::unbounded_channel();
    let banners = client.add_room_event_handler(room.room_id(), {
        let seen_tx = seen_tx.clone();
        move |event: Raw<AnySyncStateEvent>| {
            let seen_tx = seen_tx.clone();
            async move {
                if let Some(banner) = seen_banner(&event) {
                    drop(seen_tx.send(Seen::Banner(banner)));
                }
            }
        }
    });
    let _banners = client.event_handler_drop_guard(banners);
    let redactions = client.add_room_event_handler(room.room_id(), {
        move |_: SyncRoomRedactionEvent| {
            let seen_tx = seen_tx.clone();
            async move { drop(seen_tx.send(Seen::Redaction)) }
        }
    });
    let _redactions = client.event_handler_drop_guard(redactions);
    let mut slots = fetch_slots(room).await?;
    let mut sent = slots.resolve();
    tracing::debug!(room = %room.room_id(), banner = ?sent, "fetched the room's banner");
    if banner_tx.send(sent.clone()).await.is_err() {
        return Ok(());
    }
    loop {
        let next = tokio::select! {
            () = banner_tx.closed() => return Ok(()),
            next = seen.recv() => next,
            told = written.recv() => match told {
                Ok(room_id) if room_id.as_str() != room.room_id().as_str() => continue,
                Ok(_) | Err(RecvError::Lagged(_)) => Some(Seen::Written),
                Err(RecvError::Closed) => return Ok(()),
            },
        };
        match next {
            None => return Ok(()),
            Some(Seen::Banner(SeenBanner { kind, banner })) => {
                slots.set(kind, Slot::Present(banner));
            }
            Some(Seen::Redaction | Seen::Written) => read_again(room, &mut slots, &mut seen).await,
        }
        let resolved = slots.resolve();
        if resolved == sent {
            continue;
        }
        tracing::debug!(room = %room.room_id(), banner = ?resolved, "the room's banner changed");
        sent.clone_from(&resolved);
        if banner_tx.send(resolved).await.is_err() {
            return Ok(());
        }
    }
}

async fn set_banner_of(room: &Room, picked: &PickedAttachment) -> Result<Banner> {
    refuse_unpermitted(room, RoomSetting::Banner).await?;
    let mxc = uploaded_picture(&room.client(), picked).await?;
    tracing::debug!(room = %room.room_id(), mxc, "uploaded the room's new banner");
    write_setting(room, RoomSetting::Banner, &picture_content(&mxc, picked)?).await?;
    Ok(Banner { mxc })
}

async fn remove_banner_of(room: &Room) -> Result<()> {
    refuse_unpermitted(room, RoomSetting::Banner).await?;
    write_setting(room, RoomSetting::Banner, &Map::<String, Value>::new()).await
}

pub(in crate::adapters::matrix) struct MatrixRoomBanners {
    matrix: Arc<ClientHandle>,
    written: broadcast::Sender<OwnedRoomId>,
}

impl MatrixRoomBanners {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self {
            matrix,
            written: broadcast::channel(WRITTEN_CAP).0,
        }
    }

    fn tell_written(&self, room: &Room) {
        drop(self.written.send(room.room_id().to_owned()));
    }
}

#[async_trait]
impl RoomBannerPort for MatrixRoomBanners {
    async fn follow_banner(
        &self,
        room_id: &RoomId,
        banner_tx: mpsc::Sender<Option<Banner>>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        follow(&room, banner_tx, self.written.subscribe()).await
    }

    async fn fetch_banner(&self, banner: &Banner) -> bool {
        let Ok(client) = self.matrix.client().await else {
            return false;
        };
        self.matrix
            .media()
            .fetch_banner_by_mxc(&client, banner.mxc.as_str().into())
            .await
            .is_some()
    }

    async fn set_banner(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<Banner> {
        let room = self.matrix.room(room_id).await?;
        let banner = set_banner_of(&room, picked).await?;
        self.tell_written(&room);
        Ok(banner)
    }

    async fn remove_banner(&self, room_id: &RoomId) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        remove_banner_of(&room).await?;
        self.tell_written(&room);
        Ok(())
    }
}
