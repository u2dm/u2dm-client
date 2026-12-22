use serde::{Deserialize, Serialize};

use crate::view::MessageDto;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IdentityAlertDto {
    pub kind: String,
    pub user_id: Option<String>,
    pub name: Option<String>,
    pub busy: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EncryptionDto {
    pub standing: String,
    pub verified_sessions: bool,
    pub recovery: String,
    pub key_storage: String,
    pub attention: String,
    pub open: bool,
    pub step: Option<String>,
    pub activity: Option<String>,
    pub recovery_key: Option<String>,
    pub key_file: Option<String>,
    pub keys_exported: Option<usize>,
    pub keys_imported: Option<(usize, usize)>,
    pub auth: Option<AuthDto>,
    pub error: Option<MessageDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AuthDto {
    pub stage: String,
    pub error: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AccountDto {
    pub step: String,
    pub activity: String,
    pub busy_session: Option<String>,
    pub auth: Option<AuthDto>,
    pub auth_for: Option<String>,
    pub this_session: Option<ThisSessionDto>,
    pub sessions: Option<Vec<OwnSessionDto>>,
    pub facts: Option<AccountFactsDto>,
    pub error: MessageDto,
    pub notice: MessageDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ThisSessionDto {
    pub device_id: String,
    pub name: Option<String>,
    pub fingerprint: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OwnSessionDto {
    pub device_id: String,
    pub name: Option<String>,
    pub last_seen_ms: Option<u64>,
    pub last_seen_ip: Option<String>,
    pub trust: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct AccountFactsDto {
    pub api: String,
    pub pages: bool,
    pub change_password: bool,
    pub display_name_settable: bool,
    pub avatar_settable: bool,
    pub default_room_version: String,
    pub forget_forced_upon_leave: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LogoutDto {
    pub keys_at_risk: bool,
    pub unsent: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KeyringDto {
    pub state: String,
    pub service: Option<String>,
    pub kept_by: Option<String>,
    pub manager: Option<String>,
    pub asking: bool,
    pub unsaved: bool,
    pub reminder: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LifecycleDto {
    pub step: String,
    pub reauth_reason: Option<String>,
    pub activity: String,
    pub method: String,
    pub resolved_homeserver: String,
    pub user_id: String,
    pub has_avatar: bool,
    pub messages: Vec<MessageDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ConnectionDto {
    pub status: String,
    pub detail: Option<String>,
}
