use matrix_sdk::Client;
use matrix_sdk::encryption::verification::VerificationRequest;
use matrix_sdk::ruma::UserId;

use crate::domain::verification::VerificationRefusal;

pub(super) async fn refusal_of(
    client: &Client,
    request: &VerificationRequest,
) -> Option<VerificationRefusal> {
    if request.we_started() || request.is_self_verification() {
        return None;
    }
    if !signs_identities(client).await {
        return Some(VerificationRefusal::CannotSign);
    }
    identity_refusal(client, request.other_user_id()).await
}

pub(super) async fn signs_identities(client: &Client) -> bool {
    let holds_user_signing_key = client
        .encryption()
        .cross_signing_status()
        .await
        .is_some_and(|status| status.has_user_signing);
    holds_user_signing_key && trusts_own_identity(client).await
}

pub(super) async fn signs_sessions(client: &Client) -> bool {
    let holds_self_signing_key = client
        .encryption()
        .cross_signing_status()
        .await
        .is_some_and(|status| status.has_self_signing);
    holds_self_signing_key && trusts_own_identity(client).await
}

async fn trusts_own_identity(client: &Client) -> bool {
    let Some(own) = client.user_id() else {
        return false;
    };
    client
        .encryption()
        .get_user_identity(own)
        .await
        .ok()
        .flatten()
        .is_some_and(|identity| identity.is_verified())
}

async fn identity_refusal(client: &Client, user: &UserId) -> Option<VerificationRefusal> {
    let encryption = client.encryption();
    let identity = match encryption.get_user_identity(user).await {
        Ok(Some(identity)) => Ok(Some(identity)),
        Ok(None) => encryption.request_user_identity(user).await,
        Err(e) => {
            tracing::warn!(%user, "could not read the person's identity from the store: {e}");
            return Some(VerificationRefusal::IdentityUnknown);
        }
    };
    match identity {
        Ok(Some(_)) => None,
        Ok(None) => Some(VerificationRefusal::NoIdentity),
        Err(e) => {
            tracing::warn!(%user, "could not ask the homeserver for the person's identity: {e}");
            Some(VerificationRefusal::IdentityUnknown)
        }
    }
}
