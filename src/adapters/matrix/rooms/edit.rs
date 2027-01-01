use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use matrix_sdk::Room;
use matrix_sdk::ruma::events::room::history_visibility::RoomHistoryVisibilityEventContent;
use matrix_sdk::ruma::events::room::name::RoomNameEventContent;
use matrix_sdk::ruma::room::JoinRuleSummary;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::encrypting::turn_on_encryption;
use super::pictures::{picture_content, uploaded_picture};
use super::roles::{give_role, require_role};
use super::state_writes::{current_content, refuse_unpermitted, write_setting};
use crate::adapters::markdown::topic_content;
use crate::adapters::matrix::permissions::edit_powers;
use crate::adapters::matrix::room_state::{
    history_visibility, join_rule, readable_by, room_version,
};
use crate::adapters::matrix::session::ClientHandle;
use crate::adapters::matrix::user_info::parse_user;
use crate::domain::media::PickedAttachment;
use crate::domain::room::RoomId;
use crate::domain::room_access::{HistoryReaders, JoinRule};
use crate::domain::room_addresses::RoomAddresses;
use crate::domain::room_creation::RoomKind;
use crate::domain::room_edit::{RoomSetting, RoomSettings};
use crate::domain::room_info::MemberRole;
use crate::domain::room_permissions::Permission;
use crate::domain::room_roles::GivenRole;
use crate::domain::user_info::UserId;
use crate::error::{AppError, Result};
use crate::ports::matrix::RoomEditPort;

const NEW_AVATAR_WAIT: Duration = Duration::from_secs(5);
const RULE_FIELD: &str = "join_rule";
const ALLOW_FIELD: &str = "allow";
const MEMBERSHIP_CONDITION: &str = "m.room_membership";

fn kind_of(room: &Room) -> RoomKind {
    if room.is_space() {
        RoomKind::Space
    } else {
        RoomKind::Room
    }
}

async fn settings_of(room: &Room) -> RoomSettings {
    let levels = room.power_levels_or_default().await;
    RoomSettings {
        name: room.name().unwrap_or_default(),
        topic: room.topic().unwrap_or_default(),
        avatar_mxc: room.avatar_url().map(|mxc| mxc.to_string()),
        join_rule: room
            .join_rule()
            .map(|rule| join_rule(&JoinRuleSummary::from(rule)))
            .unwrap_or_default(),
        addresses: RoomAddresses::new(
            room.canonical_alias().map(|alias| alias.to_string()),
            room.alt_aliases().iter().map(ToString::to_string),
        ),
        version: room_version(room.version().as_ref()),
        history: HistoryReaders::from(history_visibility(&room.history_visibility_or_default())),
        encrypted: room.encryption_state().is_encrypted(),
        powers: edit_powers(kind_of(room), &levels, room.own_user_id()),
    }
}

fn admitted_room(condition: &Value) -> Option<&str> {
    (condition.get("type")?.as_str()? == MEMBERSHIP_CONDITION)
        .then(|| condition.get("room_id")?.as_str())
        .flatten()
}

fn conditions_admitting(present: &[Value], allowed: &[RoomId]) -> Vec<Value> {
    let kept = present
        .iter()
        .filter(|condition| {
            admitted_room(condition).is_none_or(|room| allowed.iter().any(|id| id.as_ref() == room))
        })
        .cloned();
    let added = allowed
        .iter()
        .filter(|id| {
            !present
                .iter()
                .any(|condition| admitted_room(condition) == Some(id.as_ref()))
        })
        .map(|id| json!({ "type": MEMBERSHIP_CONDITION, "room_id": id.as_ref() }));
    kept.chain(added).collect()
}

fn admitting(mut content: Map<String, Value>, allowed: &[RoomId]) -> Map<String, Value> {
    let conditions = conditions_admitting(
        content
            .get(ALLOW_FIELD)
            .and_then(Value::as_array)
            .map_or(&[] as &[_], Vec::as_slice),
        allowed,
    );
    content.insert(ALLOW_FIELD.to_owned(), Value::Array(conditions));
    content
}

async fn join_rule_content(room: &Room, rule: &JoinRule) -> Result<Map<String, Value>> {
    let (name, mut content) = match rule {
        JoinRule::Public => ("public", Map::new()),
        JoinRule::Invite => ("invite", Map::new()),
        JoinRule::Knock => ("knock", Map::new()),
        JoinRule::Restricted { allowed } => {
            let present = current_content(room, RoomSetting::Access).await?;
            ("restricted", admitting(present, allowed))
        }
        JoinRule::KnockRestricted { allowed } => {
            let present = current_content(room, RoomSetting::Access).await?;
            ("knock_restricted", admitting(present, allowed))
        }
        JoinRule::Private | JoinRule::Unsupported => {
            return Err(AppError::Other(format!("not a rule to write: {rule:?}")));
        }
    };
    content.insert(RULE_FIELD.to_owned(), Value::from(name));
    Ok(content)
}

async fn follow(room: &Room, settings_tx: mpsc::Sender<RoomSettings>) {
    let mut info = room.subscribe_info();
    let mut sent = settings_of(room).await;
    if settings_tx.send(sent.clone()).await.is_err() {
        return;
    }
    loop {
        let changed = tokio::select! {
            () = settings_tx.closed() => return,
            changed = info.next() => changed,
        };
        if changed.is_none() {
            return;
        }
        let settings = settings_of(room).await;
        if settings == sent {
            continue;
        }
        tracing::debug!(room = %room.room_id(), "the settings of the room being edited changed");
        sent.clone_from(&settings);
        if settings_tx.send(settings).await.is_err() {
            return;
        }
    }
}

pub(in crate::adapters::matrix) struct MatrixRoomEdit {
    matrix: Arc<ClientHandle>,
}

impl MatrixRoomEdit {
    pub(in crate::adapters::matrix) fn new(matrix: Arc<ClientHandle>) -> Self {
        Self { matrix }
    }

    async fn permitted_room(&self, room_id: &RoomId, setting: RoomSetting) -> Result<Room> {
        let room = self.matrix.room(room_id).await?;
        refuse_unpermitted(&room, setting).await?;
        Ok(room)
    }

    async fn fetch_new_avatar(&self, mxc: &str) {
        let wanted = [mxc.to_owned()];
        if timeout(NEW_AVATAR_WAIT, self.matrix.fetch_avatars(&wanted))
            .await
            .is_err()
        {
            tracing::debug!(mxc, "the new avatar is still downloading");
        }
    }
}

#[async_trait]
impl RoomEditPort for MatrixRoomEdit {
    async fn follow_room(
        &self,
        room_id: &RoomId,
        settings_tx: mpsc::Sender<RoomSettings>,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        follow(&room, settings_tx).await;
        Ok(())
    }

    async fn set_name(&self, room_id: &RoomId, name: &str) -> Result<()> {
        let room = self.permitted_room(room_id, RoomSetting::Name).await?;
        let content = RoomNameEventContent::new(name.to_owned());
        write_setting(&room, RoomSetting::Name, &content).await
    }

    async fn set_topic(&self, room_id: &RoomId, topic: &str) -> Result<()> {
        let room = self.permitted_room(room_id, RoomSetting::Topic).await?;
        write_setting(&room, RoomSetting::Topic, &topic_content(topic)).await
    }

    async fn set_avatar(&self, room_id: &RoomId, picked: &PickedAttachment) -> Result<String> {
        let room = self.permitted_room(room_id, RoomSetting::Avatar).await?;
        let mxc = uploaded_picture(&room.client(), picked).await?;
        tracing::debug!(%room_id, mxc, "uploaded the room's new avatar");
        let content = picture_content(&mxc, picked)?;
        let (written, ()) = tokio::join!(
            write_setting(&room, RoomSetting::Avatar, &content),
            self.fetch_new_avatar(&mxc)
        );
        written?;
        Ok(mxc)
    }

    async fn remove_avatar(&self, room_id: &RoomId) -> Result<()> {
        let room = self.permitted_room(room_id, RoomSetting::Avatar).await?;
        write_setting(&room, RoomSetting::Avatar, &Map::<String, Value>::new()).await
    }

    async fn set_join_rule(&self, room_id: &RoomId, rule: &JoinRule) -> Result<()> {
        let room = self.permitted_room(room_id, RoomSetting::Access).await?;
        let content = join_rule_content(&room, rule).await?;
        write_setting(&room, RoomSetting::Access, &content).await?;
        tracing::info!(%room_id, ?rule, "changed who can join the room");
        Ok(())
    }

    async fn set_history_readers(&self, room_id: &RoomId, readers: HistoryReaders) -> Result<()> {
        let room = self.permitted_room(room_id, RoomSetting::History).await?;
        let content = RoomHistoryVisibilityEventContent::new(readable_by(readers));
        write_setting(&room, RoomSetting::History, &content).await?;
        tracing::info!(%room_id, ?readers, "changed who can read the room's history");
        Ok(())
    }

    async fn turn_on_encryption(&self, room_id: &RoomId) -> Result<()> {
        let room = self
            .permitted_room(room_id, RoomSetting::Encryption)
            .await?;
        turn_on_encryption(&room).await?;
        tracing::info!(%room_id, "turned on the room's encryption");
        Ok(())
    }

    async fn give_role(&self, room_id: &RoomId, user_id: &UserId, role: GivenRole) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        give_role(&room, &parse_user(user_id)?, role).await?;
        tracing::info!(%room_id, %user_id, ?role, "changed someone's role in the room");
        Ok(())
    }

    async fn require_role(
        &self,
        room_id: &RoomId,
        permission: Permission,
        role: MemberRole,
    ) -> Result<()> {
        let room = self.matrix.room(room_id).await?;
        require_role(&room, permission, role).await?;
        tracing::info!(%room_id, ?permission, ?role, "changed what each role may do in the room");
        Ok(())
    }
}
