use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use matrix_sdk::Client;
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::ruma::OwnedRoomId;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk_base::crypto::types::events::room::encrypted::EncryptedEvent;
use tokio::sync::{RwLock, mpsc};
use tracing::Instrument;

use super::account::MatrixAccount;
use super::encryption::MatrixEncryption;
use super::identity_alerts::MatrixIdentityAlerts;
use super::image_packs::MatrixImagePacks;
use super::media::{MatrixMedia, MediaService, fetch_avatar_thumbnails};
use super::opened_client::OpenedClient;
use super::profile::GlobalProfileCache;
use super::profiles::MatrixProfiles;
use super::rooms::{
    MatrixInvitePeople, MatrixInvites, MatrixLeaves, MatrixOutsiders, MatrixPresence, MatrixPush,
    MatrixRoomAddresses, MatrixRoomBanners, MatrixRoomCreation, MatrixRoomEdit, MatrixRoomInfo,
    MatrixRoomPreviews, MatrixServerRules, MatrixSpaceIndex, MatrixSpaceOrder, MatrixSync,
    MatrixThreads, MatrixTyping, MatrixUpgrades,
};
use super::rtc::{MatrixCallSignals, MatrixRtcMembership};
use super::store::StoreLayout;
use super::timeline::{MatrixPinned, MatrixTimeline};
use super::user_info::MatrixUserInfo;
use super::verification::MatrixVerification;
use super::{auth, server_logout};
use crate::domain::account::AccountScope;
use crate::domain::auth::Session;
use crate::domain::room::RoomId;
use crate::error::{AppError, Result};
use crate::ports::matrix::{AuthenticatedSession, CleanupReport, DeviceRemoval, SessionPort};

pub(super) struct ClientHandle {
    opened: RwLock<Option<OpenedClient>>,
    layout: StoreLayout,
    account: AccountScope,
    media: Arc<MediaService>,
}

impl ClientHandle {
    pub(super) async fn client(&self) -> Result<Client> {
        self.opened
            .read()
            .await
            .as_ref()
            .map(|opened| opened.client.clone())
            .ok_or_else(session_closed)
    }

    pub(super) async fn decrypt_from_any_device(
        self: &Arc<Self>,
        room_id: OwnedRoomId,
        event: Raw<EncryptedEvent>,
    ) -> Result<TimelineEvent> {
        let matrix = Arc::clone(self);
        let holding_off_teardown = async move {
            let opened = matrix.opened.read().await;
            opened
                .as_ref()
                .ok_or_else(session_closed)?
                .decrypt_from_any_device(&room_id, &event)
                .await
        };
        tokio::spawn(holding_off_teardown.in_current_span())
            .await
            .map_err(AppError::other)?
    }

    pub(super) fn media(&self) -> &Arc<MediaService> {
        &self.media
    }

    pub(super) async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        let Ok(client) = self.client().await else {
            return 0;
        };
        fetch_avatar_thumbnails(&client, &self.media, mxcs).await
    }

    pub(super) async fn room(&self, room_id: &RoomId) -> Result<matrix_sdk::Room> {
        known_room(&self.client().await?, room_id)
    }

    async fn release(&self) {
        self.media.detach().await;
        drop(self.opened.write().await.take());
    }

    async fn erase_account(&self) -> CleanupReport {
        let mut report = self.media.close(&self.account).await;
        drop(self.opened.write().await.take());
        report.merge(self.layout.purge_account(&self.account).await);
        report
    }
}

fn session_closed() -> AppError {
    AppError::Other("The session has been closed".into())
}

pub(super) fn known_room(client: &Client, room_id: &RoomId) -> Result<matrix_sdk::Room> {
    let room_id_parsed: OwnedRoomId = room_id.as_ref().try_into().map_err(AppError::other)?;
    client
        .get_room(&room_id_parsed)
        .ok_or_else(|| AppError::Other("Room not found".into()))
}

#[async_trait]
pub(super) trait SessionResource: Send + Sync {
    async fn release(&self);
}

struct MatrixLifecycle {
    matrix: Arc<ClientHandle>,
    resources: Vec<Arc<dyn SessionResource>>,
}

impl MatrixLifecycle {
    async fn release_session_resources(&self) {
        for resource in &self.resources {
            resource.release().await;
        }
    }
}

#[async_trait]
impl SessionPort for MatrixLifecycle {
    async fn subscribe_session_changes(
        &self,
        session_tx: mpsc::UnboundedSender<Session>,
    ) -> Result<()> {
        auth::subscribe_session_changes(&self.matrix.client().await?, session_tx).await
    }

    async fn fetch_user_avatar(&self) -> Result<Option<PathBuf>> {
        let client = self.matrix.client().await?;
        Ok(self.matrix.media().fetch_user_avatar(&client).await)
    }

    async fn logout(&self) -> DeviceRemoval {
        tracing::info!("logging out");
        self.release_session_resources().await;
        match self.matrix.client().await {
            Ok(client) => server_logout::logout(&client).await,
            Err(e) => {
                tracing::warn!("the homeserver cannot be asked to sign this device out: {e}");
                DeviceRemoval::Unconfirmed
            }
        }
    }

    async fn suspend(&self) {
        tracing::info!("suspending the session, keeping the local account data");
        self.release_session_resources().await;
        self.matrix.release().await;
    }

    async fn clear_store(&self) -> CleanupReport {
        tracing::info!("clearing local account data");
        self.release_session_resources().await;

        let report = self.matrix.erase_account().await;
        if report.is_clean() {
            tracing::info!("local account data cleared");
        } else {
            tracing::warn!("local account data not fully cleared: {}", report.summary());
        }
        report
    }
}

pub(super) async fn authenticate(
    layout: StoreLayout,
    media: Arc<MediaService>,
    opened: OpenedClient,
    session: Session,
    account: AccountScope,
) -> AuthenticatedSession {
    media.open(&account).await;
    let client = opened.client.clone();
    let matrix = Arc::new(ClientHandle {
        opened: RwLock::new(Some(opened)),
        layout,
        account,
        media,
    });

    let verification = Arc::new(MatrixVerification::new(Arc::clone(&matrix)));
    let typing = Arc::new(MatrixTyping::new(Arc::clone(&matrix), &client));
    let push = Arc::new(MatrixPush::new(Arc::clone(&matrix), &client).await);
    let call_signals = Arc::new(MatrixCallSignals::new(Arc::clone(&matrix), &client));
    let profiles = Arc::new(GlobalProfileCache::default());
    let resources: Vec<Arc<dyn SessionResource>> = vec![
        Arc::clone(&verification) as Arc<dyn SessionResource>,
        Arc::clone(&typing) as Arc<dyn SessionResource>,
        Arc::clone(&push) as Arc<dyn SessionResource>,
        Arc::clone(&call_signals) as Arc<dyn SessionResource>,
    ];

    AuthenticatedSession {
        session,
        sync: Arc::new(MatrixSync::new(Arc::clone(&matrix))),
        timeline: Arc::new(MatrixTimeline::new(
            Arc::clone(&matrix),
            Arc::clone(&profiles),
        )),
        pinned: Arc::new(MatrixPinned::new(Arc::clone(&matrix))),
        threads: Arc::new(MatrixThreads::new(Arc::clone(&matrix))),
        media: Arc::new(MatrixMedia::new(Arc::clone(&matrix))),
        server_rules: Arc::new(MatrixServerRules::new(Arc::clone(&matrix))),
        profiles: Arc::new(MatrixProfiles::new(Arc::clone(&matrix))),
        verification,
        identity: Arc::new(MatrixIdentityAlerts::new(Arc::clone(&matrix))),
        encryption: Arc::new(MatrixEncryption::new(Arc::clone(&matrix))),
        space_order: Arc::new(MatrixSpaceOrder::new(Arc::clone(&matrix))),
        space_index: Arc::new(MatrixSpaceIndex::new(Arc::clone(&matrix))),
        invites: Arc::new(MatrixInvites::new(Arc::clone(&matrix))),
        leaves: Arc::new(MatrixLeaves::new(Arc::clone(&matrix))),
        upgrades: Arc::new(MatrixUpgrades::new(Arc::clone(&matrix))),
        room_previews: Arc::new(MatrixRoomPreviews::new(Arc::clone(&matrix))),
        room_creation: Arc::new(MatrixRoomCreation::new(Arc::clone(&matrix))),
        invite_people: Arc::new(MatrixInvitePeople::new(Arc::clone(&matrix))),
        typing,
        presence: Arc::new(MatrixPresence::new(Arc::clone(&matrix))),
        call_signals,
        rtc_membership: Arc::new(MatrixRtcMembership::new(Arc::clone(&matrix))),
        push,
        room_info: Arc::new(MatrixRoomInfo::new(Arc::clone(&matrix))),
        room_banners: Arc::new(MatrixRoomBanners::new(Arc::clone(&matrix))),
        room_edit: Arc::new(MatrixRoomEdit::new(Arc::clone(&matrix))),
        room_addresses: Arc::new(MatrixRoomAddresses::new(Arc::clone(&matrix))),
        outsiders: Arc::new(MatrixOutsiders::new(Arc::clone(&matrix))),
        user_info: Arc::new(MatrixUserInfo::new(Arc::clone(&matrix), profiles)),
        image_packs: Arc::new(MatrixImagePacks::new(Arc::clone(&matrix))),
        account: Arc::new(MatrixAccount::new(Arc::clone(&matrix))),
        lifecycle: Arc::new(MatrixLifecycle { matrix, resources }),
    }
}
