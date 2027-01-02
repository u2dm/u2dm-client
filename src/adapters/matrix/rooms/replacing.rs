use std::time::Duration;

use futures_util::future::join_all;
use matrix_sdk::config::RequestConfig;
use matrix_sdk::deserialized_responses::RawSyncOrStrippedState;
use matrix_sdk::ruma::api::client::room::upgrade_room::v3::Request as UpgradeRequest;
use matrix_sdk::ruma::api::error::ErrorKind;
use matrix_sdk::ruma::events::StateEventType;
use matrix_sdk::ruma::events::direct::DirectEventContent;
use matrix_sdk::ruma::events::room::power_levels::RoomPowerLevels;
use matrix_sdk::ruma::events::space::parent::SpaceParentEventContent;
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{OwnedRoomId, OwnedUserId, RoomId as MatrixRoomId, RoomVersionId, UserId};
use matrix_sdk::{HttpError, Room};
use serde_json::{Map, Value, json};
use tokio::time::timeout;

use super::creation::may_add_children;
use super::state_writes::{send_state, state_content};
use super::upgrades::successor;
use crate::adapters::matrix::permissions::may_upgrade;
use crate::adapters::matrix::requests::in_time;
use crate::adapters::room_banner::{BANNER_STATE_KEY, BannerType};
use crate::domain::room::RoomId;
use crate::domain::room_upgrade::{UpgradeFailure, UpgradeResult, UpgradedRoom};
use crate::error::{AppError, Result as AppResult};

const ANSWER_WAIT: Duration = Duration::from_mins(2);
const TOMBSTONE_WAIT: Duration = Duration::from_mins(1);
const DIRECT_WAIT: Duration = Duration::from_secs(20);
const VIA_FIELD: &str = "via";

pub(super) async fn replace(room: &Room, version: &str, spaces: &[RoomId]) -> UpgradeResult {
    let room_id = room.room_id();
    let levels = room.power_levels_or_default().await;
    if !may_upgrade(&levels, room.own_user_id()) {
        tracing::warn!(%room_id, "the power levels do not let you upgrade the room");
        return Err(UpgradeFailure::Refused);
    }
    let version = RoomVersionId::try_from(version).map_err(|e| {
        tracing::warn!(version, "not a room version: {e}");
        UpgradeFailure::Failed
    })?;
    tracing::info!(%room_id, %version, "upgrading the room");
    let mut request = UpgradeRequest::new(room_id.to_owned(), version);
    request.additional_creators = other_owners(&levels, room.own_user_id());
    let replacement = send(room, request).await?;
    tracing::info!(%room_id, %replacement, "upgraded the room");
    let (listing, (), (), ()) = tokio::join!(
        replace_in_spaces(room, &replacement, spaces),
        bring_banner(room, &replacement),
        bring_parents(room, &replacement),
        keep_direct(room, &replacement),
    );
    let (added_to, not_added_to) = listing;
    Ok(UpgradedRoom {
        room_id: RoomId::new(replacement.as_str()),
        added_to,
        not_added_to,
    })
}

fn other_owners(levels: &RoomPowerLevels, own: &UserId) -> Vec<OwnedUserId> {
    let owners = levels.rules.privileged_creators.iter().flatten();
    let mut others: Vec<OwnedUserId> = owners.filter(|owner| *owner != own).cloned().collect();
    others.sort_unstable();
    others
}

async fn send(room: &Room, request: UpgradeRequest) -> Result<OwnedRoomId, UpgradeFailure> {
    let once = RequestConfig::new().disable_retry().timeout(ANSWER_WAIT);
    let sent = room.client().send(request).with_request_config(once).await;
    let error = match sent {
        Ok(response) => return Ok(response.replacement_room),
        Err(error) => error,
    };
    let room_id = room.room_id();
    if let Some(failure) = failure_told_by(&error) {
        tracing::warn!(%room_id, "the room is not upgraded: {error}");
        return Err(failure);
    }
    tracing::warn!(%room_id, "no answer to the upgrade, waiting for the room to name its replacement: {error}");
    replacement_you_named(room)
        .await
        .ok_or(UpgradeFailure::Failed)
}

fn failure_told_by(error: &HttpError) -> Option<UpgradeFailure> {
    if matches!(error, HttpError::Reqwest(e) if e.is_connect()) {
        return Some(UpgradeFailure::Failed);
    }
    Some(match error.client_api_error_kind()? {
        ErrorKind::Forbidden => UpgradeFailure::Refused,
        ErrorKind::LimitExceeded(_) => UpgradeFailure::RateLimited,
        _ => UpgradeFailure::Failed,
    })
}

async fn replacement_you_named(room: &Room) -> Option<OwnedRoomId> {
    let mut info = room.subscribe_info();
    let named = async {
        loop {
            if let Ok(successor) = successor(room).await
                && successor.named_by == room.own_user_id()
            {
                return Some(successor.room_id);
            }
            info.next().await?;
        }
    };
    timeout(TOMBSTONE_WAIT, named).await.ok().flatten()
}

async fn replace_in_spaces(
    room: &Room,
    replacement: &MatrixRoomId,
    spaces: &[RoomId],
) -> (Vec<RoomId>, Vec<RoomId>) {
    let replaced = join_all(
        spaces
            .iter()
            .map(|space| replace_in_space(room, replacement, space)),
    )
    .await;
    let mut added_to = Vec::new();
    let mut not_added_to = Vec::new();
    for (space, replaced) in spaces.iter().zip(replaced) {
        match replaced {
            Ok(Listed::Replaced) => added_to.push(space.clone()),
            Ok(Listed::NoLonger) => {}
            Err(e) => {
                tracing::warn!(%space, %replacement, "could not add the new room to the space: {e}");
                not_added_to.push(space.clone());
            }
        }
    }
    (added_to, not_added_to)
}

enum Listed {
    Replaced,
    NoLonger,
}

async fn replace_in_space(
    room: &Room,
    replacement: &MatrixRoomId,
    space: &RoomId,
) -> AppResult<Listed> {
    let client = room.client();
    let space_id = OwnedRoomId::try_from(space.as_ref()).map_err(AppError::other)?;
    let space = client
        .get_room(&space_id)
        .ok_or_else(|| AppError::Other("the space is not known".to_owned()))?;
    if !may_add_children(&client, &space_id).await {
        return Err(AppError::SendNotAllowed);
    }
    let old = room.room_id();
    let Some(mut link) = state_content(&space, StateEventType::SpaceChild, old.as_str())
        .await?
        .filter(links)
    else {
        return Ok(Listed::NoLonger);
    };
    let server = room.own_user_id().server_name();
    link.insert(VIA_FIELD.to_owned(), json!([server]));
    let child = StateEventType::SpaceChild;
    send_state(
        &client,
        &space_id,
        child.clone(),
        replacement.as_str(),
        &link,
    )
    .await?;
    if let Err(e) = send_state(&client, &space_id, child, old.as_str(), &Map::new()).await {
        tracing::warn!(space = %space_id, "could not take the old room off the space: {e}");
    }
    tracing::info!(space = %space_id, %replacement, "the space lists the new room");
    Ok(Listed::Replaced)
}

fn links(content: &Map<String, Value>) -> bool {
    content
        .get(VIA_FIELD)
        .and_then(Value::as_array)
        .is_some_and(|servers| !servers.is_empty())
}

async fn bring_banner(room: &Room, replacement: &MatrixRoomId) {
    for kind in [BannerType::Unstable, BannerType::Stable] {
        let kind = StateEventType::from(kind.name());
        match state_content(room, kind.clone(), BANNER_STATE_KEY).await {
            Ok(None) => {}
            Ok(Some(banner)) => {
                if !banner.is_empty() {
                    bring(room, replacement, kind, BANNER_STATE_KEY, &banner).await;
                }
                return;
            }
            Err(e) => {
                tracing::warn!(room_id = %room.room_id(), "could not read the banner to bring along: {e}");
                return;
            }
        }
    }
}

async fn bring_parents(room: &Room, replacement: &MatrixRoomId) {
    let parents = match room
        .get_state_events_static::<SpaceParentEventContent>()
        .await
    {
        Ok(parents) => parents,
        Err(e) => {
            tracing::warn!(room_id = %room.room_id(), "could not read the links to spaces to bring along: {e}");
            return;
        }
    };
    let kept = parents.iter().filter_map(|parent| match parent {
        RawSyncOrStrippedState::Sync(raw) => link_to_space(raw),
        RawSyncOrStrippedState::Stripped(_) => None,
    });
    for (space, link) in kept {
        bring(
            room,
            replacement,
            StateEventType::SpaceParent,
            &space,
            &link,
        )
        .await;
    }
}

fn link_to_space<T>(parent: &Raw<T>) -> Option<(String, Map<String, Value>)> {
    let space = parent.get_field::<String>("state_key").ok()??;
    let link = parent.get_field::<Map<String, Value>>("content").ok()??;
    links(&link).then_some((space, link))
}

async fn bring(
    room: &Room,
    replacement: &MatrixRoomId,
    kind: StateEventType,
    state_key: &str,
    content: &Map<String, Value>,
) {
    let sent = send_state(
        &room.client(),
        replacement,
        kind.clone(),
        state_key,
        content,
    )
    .await;
    match sent {
        Ok(()) => tracing::debug!(%replacement, %kind, "brought along to the new room"),
        Err(e) => tracing::warn!(%replacement, %kind, "could not bring along to the new room: {e}"),
    }
}

async fn keep_direct(room: &Room, replacement: &MatrixRoomId) {
    let people: Vec<OwnedUserId> = room
        .direct_targets()
        .iter()
        .filter_map(|person| person.as_user_id().map(ToOwned::to_owned))
        .collect();
    if people.is_empty() {
        return;
    }
    let account = room.client().account();
    let late = "it took too long";
    let marked = in_time(
        DIRECT_WAIT,
        late,
        account.fetch_account_data_static::<DirectEventContent>(),
    )
    .await
    .is_ok_and(|chats| {
        chats
            .and_then(|chats| chats.deserialize().ok())
            .is_some_and(|chats| chats.values().flatten().any(|chat| chat == replacement))
    });
    if marked {
        return;
    }
    if let Err(e) = in_time(DIRECT_WAIT, late, account.mark_as_dm(replacement, &people)).await {
        tracing::warn!(%replacement, "could not mark the new room as a direct chat: {e}");
    }
}
