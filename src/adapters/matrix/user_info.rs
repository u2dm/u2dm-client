use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures_util::stream::{SelectAll, select_all};
use futures_util::{Stream, StreamExt};
use matrix_sdk::config::RequestConfig;
use matrix_sdk::encryption::identities::{Device, UserIdentity};
use matrix_sdk::room::RoomMember;
use matrix_sdk::ruma::api::Metadata;
use matrix_sdk::ruma::api::client::config::{get_global_account_data, set_global_account_data};
use matrix_sdk::ruma::api::client::membership::{ban_user, kick_user, unban_user};
use matrix_sdk::ruma::api::client::profile::{delete_profile_field, set_profile_field};
use matrix_sdk::ruma::api::client::room::create_room;
use matrix_sdk::ruma::events::direct::DirectEventContent;
use matrix_sdk::ruma::events::ignored_user_list::{IgnoredUser, IgnoredUserListEventContent};
use matrix_sdk::ruma::events::room::encryption::RoomEncryptionEventContent;
use matrix_sdk::ruma::events::room::member::MembershipState;
use matrix_sdk::ruma::events::{GlobalAccountDataEventType, InitialStateEvent};
use matrix_sdk::ruma::profile::{AvatarUrl, DisplayName, ProfileFieldName, ProfileFieldValue};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{OwnedRoomId, OwnedUserId};
use matrix_sdk::{Client, Room};
use serde_json::Value as JsonValue;
use tokio::sync::{Semaphore, mpsc};

use super::account::capabilities;
use super::encryption::names;
use super::member_name::member_name;
use super::permissions::{member_role, moderation_powers};
use super::profile::{
    CachedProfile, GlobalProfileCache, PROFILE_BANNER_FIELD, PROFILE_BANNER_FIELD_UNSTABLE,
};
use super::requests::absent_as_none;
use super::rooms::uploaded_picture;
use super::session::ClientHandle;
use crate::domain::banner::Banner;
use crate::domain::media::PickedAttachment;
use crate::domain::member_name::MemberName;
use crate::domain::room::RoomId;
use crate::domain::room_info::MemberRole;
use crate::domain::user_info::{
    DeviceTrust, GlobalProfile, IdentityTrust, IgnoreChange, Moderation, ModerationPowers,
    Pronouns, RoomMembership, UserDevice, UserId, UserProfile, UserTrust,
};
use crate::error::{AppError, Result};
use crate::ports::matrix::UserInfoPort;

const BANNER_FIELDS_STABLE_FIRST: [&str; 2] = [PROFILE_BANNER_FIELD, PROFILE_BANNER_FIELD_UNSTABLE];

pub(super) struct MatrixUserInfo {
    matrix: Arc<ClientHandle>,
    profiles: Arc<GlobalProfileCache>,
    direct_writes: Semaphore,
}

impl MatrixUserInfo {
    pub(super) fn new(matrix: Arc<ClientHandle>, profiles: Arc<GlobalProfileCache>) -> Self {
        Self {
            matrix,
            profiles,
            direct_writes: Semaphore::new(1),
        }
    }

    async fn mark_direct(
        &self,
        client: &Client,
        room_id: &OwnedRoomId,
        user: &OwnedUserId,
    ) -> Result<()> {
        let _write = self
            .direct_writes
            .acquire()
            .await
            .map_err(AppError::other)?;
        let own = own_user(client)?;
        let mut direct = current_direct(client, &own).await?;
        direct.entry(user.into()).or_default().push(room_id.clone());
        let request =
            set_global_account_data::v3::Request::new(own, &direct).map_err(AppError::other)?;
        client
            .send(request)
            .with_request_config(RequestConfig::short_retry())
            .await
            .map_err(AppError::other)?;
        Ok(())
    }

    async fn trust(&self, user: &OwnedUserId) -> IdentityTrust {
        let Ok(client) = self.matrix.client().await else {
            return IdentityTrust::Unverified;
        };
        match client.encryption().get_user_identity(user).await {
            Ok(identity) => identity_trust(identity.as_ref()),
            Err(e) => {
                tracing::debug!(%user, "could not read the user's identity: {e}");
                IdentityTrust::Unverified
            }
        }
    }

    fn cached_pronouns(&self, user_id: &UserId) -> Pronouns {
        if self.profiles.needs_fetch(user_id) {
            Pronouns::Unknown
        } else {
            Pronouns::Known(self.profiles.pronouns(user_id))
        }
    }

    async fn profile_without_room(
        &self,
        client: &Client,
        user: &OwnedUserId,
        user_id: &UserId,
    ) -> UserProfile {
        let is_self = client.user_id() == Some(&**user);
        let trust = if is_self {
            IdentityTrust::Unverified
        } else {
            self.trust(user).await
        };
        UserProfile {
            user_id: user_id.clone(),
            name: MemberName::Unset,
            avatar_mxc: None,
            role: MemberRole::Member,
            membership: RoomMembership::Unknown,
            trust,
            is_self,
            pronouns: self.cached_pronouns(user_id),
            banner: self.profiles.banner(user_id),
            link: user.matrix_to_uri().to_string(),
            direct_room: client
                .get_dm_room(user)
                .map(|direct| RoomId::new(direct.room_id().to_string())),
            ignored: client.is_user_ignored(user).await,
            powers: ModerationPowers::default(),
        }
    }
}

#[async_trait]
impl UserInfoPort for MatrixUserInfo {
    async fn profile(&self, room_id: Option<&RoomId>, user_id: &UserId) -> Result<UserProfile> {
        let user = parse_user(user_id)?;
        let Some(room_id) = room_id else {
            let client = self.matrix.client().await?;
            let profile = self.profile_without_room(&client, &user, user_id).await;
            let avatar_mxc = if profile.is_self {
                cached_own_avatar(&client).await
            } else {
                None
            };
            return Ok(UserProfile {
                avatar_mxc,
                ..profile
            });
        };
        let room = self.matrix.room(room_id).await?;
        let member = room
            .get_member_no_sync(&user)
            .await
            .map_err(AppError::other)?;
        let levels = room.power_levels_or_default().await;
        let name = match &member {
            Some(member) => member_name(&room, member).await,
            None => MemberName::Unset,
        };
        let profile = self
            .profile_without_room(&room.client(), &user, user_id)
            .await;
        Ok(UserProfile {
            name,
            avatar_mxc: member
                .as_ref()
                .and_then(|member| member.avatar_url())
                .map(ToString::to_string),
            role: member_role(levels.for_user(&user)),
            membership: membership(&room, member.as_ref()),
            powers: moderation_powers(&levels, room.own_user_id(), &user),
            ..profile
        })
    }

    async fn global_profile(&self, user_id: &UserId) -> Result<GlobalProfile> {
        let client = self.matrix.client().await?;
        let user = parse_user(user_id)?;
        let profile = client
            .account()
            .fetch_user_profile_of(&user)
            .await
            .map_err(AppError::other)?;
        let fields = CachedProfile::of(&profile);
        tracing::debug!(%user, banner = ?fields.banner, "read the person's profile");
        self.profiles.remember(user_id, fields.clone());
        Ok(GlobalProfile {
            display_name: profile.get_static::<DisplayName>().ok().flatten(),
            avatar_mxc: profile
                .get_static::<AvatarUrl>()
                .ok()
                .flatten()
                .map(|mxc| mxc.to_string()),
            pronouns: fields.pronouns,
            banner: fields.banner,
        })
    }

    async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        self.matrix.fetch_avatars(mxcs).await
    }

    async fn fetch_banner(&self, banner: &Banner) -> bool {
        let Ok(client) = self.matrix.client().await else {
            return false;
        };
        self.matrix
            .media()
            .fetch_profile_banner_by_mxc(&client, banner.mxc.as_str().into())
            .await
            .is_some()
    }

    async fn may_change_own_banner(&self) -> bool {
        let Ok(client) = self.matrix.client().await else {
            return false;
        };
        let routes = speaks_extended_profiles(&client).await;
        let allowed = capabilities(&client)
            .await
            .profile_fields
            .can_set(PROFILE_BANNER_FIELD_UNSTABLE);
        tracing::debug!(routes, allowed, "asked whether your banner can be changed");
        routes && allowed
    }

    async fn set_own_banner(&self, picked: &PickedAttachment) -> Result<Banner> {
        let client = self.matrix.client().await?;
        let own = own_user(&client)?;
        let banner = Banner {
            mxc: uploaded_picture(&client, picked).await?,
        };
        tracing::debug!(mxc = banner.mxc, "uploaded your new banner");
        let value = ProfileFieldValue::new(
            PROFILE_BANNER_FIELD_UNSTABLE,
            JsonValue::from(banner.mxc.as_str()),
        )
        .map_err(AppError::other)?;
        client
            .send(set_profile_field::v3::Request::new(own.clone(), value))
            .with_request_config(RequestConfig::short_retry())
            .await
            .map_err(AppError::other)?;
        self.profiles
            .change_banner(own.as_str(), Some(banner.clone()));
        Ok(banner)
    }

    async fn remove_own_banner(&self) -> Result<()> {
        let client = self.matrix.client().await?;
        let own = own_user(&client)?;
        let profile = client
            .account()
            .fetch_user_profile_of(&own)
            .await
            .map_err(AppError::other)?;
        for field in BANNER_FIELDS_STABLE_FIRST {
            if profile.get(field).is_some() {
                delete_own_field(&client, &own, field).await?;
                tracing::debug!(field, "deleted a banner field of your profile");
            }
        }
        self.profiles.change_banner(own.as_str(), None);
        Ok(())
    }

    async fn start_dm(&self, user_id: &UserId) -> Result<RoomId> {
        let client = self.matrix.client().await?;
        let user = parse_user(user_id)?;
        if let Some(existing) = client.get_dm_room(&user) {
            return Ok(RoomId::new(existing.room_id().to_string()));
        }
        let response = client
            .send(direct_room_request(&user))
            .with_request_config(RequestConfig::short_retry().disable_retry())
            .await
            .map_err(AppError::other)?;
        let room_id = response.room_id;
        if let Err(e) = self.mark_direct(&client, &room_id, &user).await {
            tracing::warn!(%room_id, %user, "started a chat but could not mark it direct: {e}");
        }
        Ok(RoomId::new(room_id.to_string()))
    }

    async fn set_ignored(&self, user_id: &UserId, change: IgnoreChange) -> Result<()> {
        write_ignore_change(&self.matrix.client().await?, user_id, change).await
    }

    async fn follow_ignored(&self, ignored_tx: mpsc::Sender<Vec<UserId>>) -> Result<()> {
        follow_ignore_list(&self.matrix.client().await?, ignored_tx).await
    }

    async fn moderate(
        &self,
        room_id: &RoomId,
        user_id: &UserId,
        action: Moderation,
        reason: Option<&str>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        let user = parse_user(user_id)?;
        let levels = room.power_levels_or_default().await;
        let powers = moderation_powers(&levels, room.own_user_id(), &user);
        let allowed = match action {
            Moderation::Kick => powers.kick,
            Moderation::Ban => powers.ban,
            Moderation::Unban => powers.unban,
        };
        if !allowed {
            return Err(AppError::Other(
                "the room's power levels do not allow that".to_owned(),
            ));
        }
        send_moderation(&room, user, action, reason).await
    }

    async fn follow_trust(
        &self,
        user_id: &UserId,
        trust_tx: mpsc::Sender<UserTrust>,
    ) -> Result<()> {
        let client = self.matrix.client().await?;
        let user = parse_user(user_id)?;
        let own = own_user(&client)?;
        let mut wakes = trust_wakes(&client, [user.clone(), own]).await?;
        learn_keys_of(&client, &user).await?;
        let mut reported = None;
        loop {
            match user_trust(&client, &user).await {
                Ok(trust) if reported.as_ref() != Some(&trust) => {
                    tracing::debug!(
                        %user,
                        identity = ?trust.identity,
                        devices = trust.devices.len(),
                        "read the user's identity and sessions"
                    );
                    if trust_tx.send(trust.clone()).await.is_err() {
                        return Ok(());
                    }
                    reported = Some(trust);
                }
                Ok(_) => {}
                Err(e) => tracing::debug!(%user, "could not read the user's sessions: {e}"),
            }
            if !next_wake(&mut wakes).await {
                return Ok(());
            }
        }
    }
}

fn identity_trust(identity: Option<&UserIdentity>) -> IdentityTrust {
    match identity {
        None => IdentityTrust::NoIdentity,
        Some(identity) if identity.is_verified() => IdentityTrust::Verified,
        Some(identity) if identity.has_verification_violation() => IdentityTrust::NoLongerVerified,
        Some(_) => IdentityTrust::Unverified,
    }
}

pub(super) fn device_trust(device: &Device) -> DeviceTrust {
    if device.is_verified_with_cross_signing() {
        DeviceTrust::Verified
    } else if device.is_cross_signed_by_owner() {
        DeviceTrust::SignedByOwner
    } else {
        DeviceTrust::NotSignedByOwner
    }
}

async fn user_trust(client: &Client, user: &OwnedUserId) -> Result<UserTrust> {
    let encryption = client.encryption();
    let identity = encryption
        .get_user_identity(user)
        .await
        .map_err(AppError::other)?;
    let devices = encryption
        .get_user_devices(user)
        .await
        .map_err(AppError::other)?;
    let devices = devices
        .devices()
        .filter(|device| !device.is_deleted() && !device.is_dehydrated())
        .map(|device| UserDevice {
            device_id: device.device_id().to_string(),
            name: device.display_name().map(ToOwned::to_owned),
            trust: device_trust(&device),
        })
        .collect();
    Ok(UserTrust::new(identity_trust(identity.as_ref()), devices))
}

async fn keys_kept_for(client: &Client, user: &OwnedUserId) -> bool {
    match client.encryption().tracked_users().await {
        Ok(tracked) => tracked.contains(user),
        Err(e) => {
            tracing::debug!(%user, "could not list the users whose keys are kept: {e}");
            true
        }
    }
}

async fn learn_keys_of(client: &Client, user: &OwnedUserId) -> Result<()> {
    if keys_kept_for(client, user).await {
        return Ok(());
    }
    tracing::debug!(%user, "nobody keeps this user's keys up to date; asking the homeserver");
    client
        .encryption()
        .request_user_identity(user)
        .await
        .map(drop)
        .map_err(|e| AppError::Other(format!("could not ask the homeserver for the keys: {e}")))
}

pub(super) type TrustWakes = SelectAll<Pin<Box<dyn Stream<Item = bool> + Send>>>;

pub(super) async fn trust_wakes(client: &Client, people: [OwnedUserId; 2]) -> Result<TrustWakes> {
    let encryption = client.encryption();
    let watched = people.clone();
    let identities = encryption
        .user_identities_stream()
        .await
        .map_err(AppError::other)?
        .map(move |update| {
            watched
                .iter()
                .any(|user| names(&update.new, &update.changed, user))
        });
    let devices = encryption
        .devices_stream()
        .await
        .map_err(AppError::other)?
        .map(move |update| {
            people
                .iter()
                .any(|user| names(&update.new, &update.changed, user))
        });
    let own_session = encryption.verification_state().map(|_| true);
    let streams: Vec<Pin<Box<dyn Stream<Item = bool> + Send>>> = vec![
        Box::pin(identities),
        Box::pin(devices),
        Box::pin(own_session),
    ];
    Ok(select_all(streams))
}

pub(super) async fn next_wake(wakes: &mut TrustWakes) -> bool {
    while let Some(concerns) = wakes.next().await {
        if concerns {
            return true;
        }
    }
    false
}

async fn send_moderation(
    room: &Room,
    user: OwnedUserId,
    action: Moderation,
    reason: Option<&str>,
) -> Result<()> {
    let client = room.client();
    let room_id = room.room_id().to_owned();
    let config = RequestConfig::short_retry();
    let reason = reason.map(ToOwned::to_owned);
    let sent = match action {
        Moderation::Kick => {
            let mut request = kick_user::v3::Request::new(room_id, user);
            request.reason = reason;
            client
                .send(request)
                .with_request_config(config)
                .await
                .map(drop)
        }
        Moderation::Ban => {
            let mut request = ban_user::v3::Request::new(room_id, user);
            request.reason = reason;
            client
                .send(request)
                .with_request_config(config)
                .await
                .map(drop)
        }
        Moderation::Unban => {
            let mut request = unban_user::v3::Request::new(room_id, user);
            request.reason = reason;
            client
                .send(request)
                .with_request_config(config)
                .await
                .map(drop)
        }
    };
    sent.map_err(AppError::other)
}

pub(super) async fn write_ignore_change(
    client: &Client,
    user_id: &UserId,
    change: IgnoreChange,
) -> Result<()> {
    let user = parse_user(user_id)?;
    let own = own_user(client)?;
    if user == own {
        return Err(AppError::Other("you cannot ignore yourself".to_owned()));
    }
    let mut list = stored_ignore_list(client)
        .await?
        .map(|raw| raw.deserialize())
        .transpose()
        .map_err(AppError::other)?
        .unwrap_or_default();
    let changed = match change {
        IgnoreChange::Ignore => list
            .ignored_users
            .insert(user, IgnoredUser::new())
            .is_none(),
        IgnoreChange::Unignore => list.ignored_users.remove(&user).is_some(),
    };
    if !changed {
        return Ok(());
    }
    let request = set_global_account_data::v3::Request::new(own, &list).map_err(AppError::other)?;
    client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await
        .map_err(AppError::other)?;
    Ok(())
}

pub(super) async fn follow_ignore_list(
    client: &Client,
    ignored_tx: mpsc::Sender<Vec<UserId>>,
) -> Result<()> {
    let mut changes = client.subscribe_to_ignore_user_list_changes();
    loop {
        if ignored_tx.send(ignored_users(client).await?).await.is_err() {
            return Ok(());
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

async fn stored_ignore_list(client: &Client) -> Result<Option<Raw<IgnoredUserListEventContent>>> {
    client
        .account()
        .account_data::<IgnoredUserListEventContent>()
        .await
        .map_err(AppError::other)
}

async fn ignored_users(client: &Client) -> Result<Vec<UserId>> {
    let parsed = stored_ignore_list(client)
        .await?
        .map(|raw| raw.deserialize())
        .transpose();
    let list = parsed.unwrap_or_else(|e| {
        tracing::warn!(
            "the ignore list does not parse, so it reads as nobody, as the SDK reads it: {e}"
        );
        None
    });
    Ok(list
        .unwrap_or_default()
        .ignored_users
        .into_keys()
        .map(|user| UserId::new(user.as_str()))
        .collect())
}

pub(super) fn own_user(client: &Client) -> Result<OwnedUserId> {
    client
        .user_id()
        .map(ToOwned::to_owned)
        .ok_or_else(|| AppError::Other("the session has no user id".to_owned()))
}

async fn speaks_extended_profiles(client: &Client) -> bool {
    match client.supported_versions().await {
        Ok(supported) => delete_profile_field::v3::Request::PATH_BUILDER.is_supported(&supported),
        Err(e) => {
            tracing::debug!("could not read the homeserver's versions: {e}");
            false
        }
    }
}

async fn delete_own_field(client: &Client, own: &OwnedUserId, field: &str) -> Result<()> {
    let request =
        delete_profile_field::v3::Request::new(own.clone(), ProfileFieldName::from(field));
    let deleted = client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await;
    absent_as_none(deleted).map(drop)
}

async fn cached_own_avatar(client: &Client) -> Option<String> {
    client
        .account()
        .get_cached_avatar_url()
        .await
        .inspect_err(|e| tracing::debug!("could not read your cached avatar: {e}"))
        .ok()
        .flatten()
        .map(|mxc| mxc.to_string())
}

fn direct_room_request(user: &OwnedUserId) -> create_room::v3::Request {
    let mut request = create_room::v3::Request::new();
    request.invite = vec![user.clone()];
    request.is_direct = true;
    request.preset = Some(create_room::v3::RoomPreset::TrustedPrivateChat);
    request.initial_state = vec![
        InitialStateEvent::with_empty_state_key(
            RoomEncryptionEventContent::with_recommended_defaults(),
        )
        .to_raw_any(),
    ];
    request
}

async fn current_direct(client: &Client, own: &OwnedUserId) -> Result<DirectEventContent> {
    let request =
        get_global_account_data::v3::Request::new(own.clone(), GlobalAccountDataEventType::Direct);
    let sent = client
        .send(request)
        .with_request_config(RequestConfig::short_retry())
        .await;
    let Some(response) = absent_as_none(sent)? else {
        return Ok(DirectEventContent::default());
    };
    response
        .account_data
        .deserialize_as_unchecked::<DirectEventContent>()
        .map_err(AppError::other)
}

pub(super) fn parse_user(user_id: &UserId) -> Result<OwnedUserId> {
    OwnedUserId::try_from(user_id.as_ref())
        .map_err(|e| AppError::Other(format!("not a user id: {e}")))
}

pub(super) fn membership(room: &Room, member: Option<&RoomMember>) -> RoomMembership {
    let Some(member) = member else {
        return if room.are_members_synced() {
            RoomMembership::Outside
        } else {
            RoomMembership::Unknown
        };
    };
    match member.membership() {
        MembershipState::Join => RoomMembership::Joined,
        MembershipState::Invite => RoomMembership::Invited,
        MembershipState::Knock => RoomMembership::Knocking,
        MembershipState::Leave => RoomMembership::Left,
        MembershipState::Ban => RoomMembership::Banned,
        _ => RoomMembership::Unknown,
    }
}
