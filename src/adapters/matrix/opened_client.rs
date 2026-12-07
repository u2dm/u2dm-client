use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk::ruma::RoomId;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::{Client, SqliteCryptoStore, SqliteStoreConfig};
use matrix_sdk_base::crypto::types::events::room::encrypted::EncryptedEvent;
use matrix_sdk_base::crypto::{DecryptionSettings, OlmMachineBuilder, TrustRequirement};

use crate::error::{AppError, Result};

const FROM_ANY_DEVICE: DecryptionSettings = DecryptionSettings {
    sender_device_trust_requirement: TrustRequirement::Untrusted,
};

pub(super) struct OpenedClient {
    pub(super) client: Client,
    pub(super) store: SqliteStoreConfig,
}

impl OpenedClient {
    pub(super) async fn decrypt_from_any_device(
        &self,
        room_id: &RoomId,
        event: &Raw<EncryptedEvent>,
    ) -> Result<TimelineEvent> {
        let device = self
            .client
            .session_meta()
            .ok_or_else(|| AppError::Other("The client has no session".into()))?;
        let store = SqliteCryptoStore::open_with_config(&self.store)
            .await
            .map_err(AppError::other)?;
        let machine = OlmMachineBuilder::new(&device.user_id, &device.device_id)
            .with_crypto_store(store)
            .build()
            .await
            .map_err(AppError::other)?;
        let decrypted = machine
            .decrypt_room_event(event, room_id, &FROM_ANY_DEVICE)
            .await
            .map_err(AppError::other)?;
        Ok(TimelineEvent::from_decrypted(decrypted, None))
    }
}
