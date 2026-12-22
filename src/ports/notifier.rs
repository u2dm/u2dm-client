use std::sync::Arc;

use crate::domain::push::NoticeButton;
use crate::domain::room::RoomId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NoticeKey {
    Room(RoomId),
    Keyring,
}

impl NoticeKey {
    pub const fn room(&self) -> Option<&RoomId> {
        match self {
            Self::Room(room_id) => Some(room_id),
            Self::Keyring => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelledButton {
    pub button: NoticeButton,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyField {
    pub label: String,
    pub placeholder: String,
    pub send_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeCategory {
    Received,
    Failed,
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopNotice {
    pub key: NoticeKey,
    pub summary: String,
    pub body: String,
    pub open_label: String,
    pub buttons: Vec<LabelledButton>,
    pub reply: Option<ReplyField>,
    pub category: NoticeCategory,
    pub sound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingNotice {
    pub key: RoomId,
    pub summary: String,
    pub body: String,
    pub open_label: String,
    pub decline_label: String,
    pub answer_label: Option<String>,
    pub sound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeAction {
    Open,
    Answer,
    Decline,
    Pressed(NoticeButton),
    Reply(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeActivation {
    pub key: NoticeKey,
    pub token: Option<String>,
    pub action: NoticeAction,
}

pub type ActivationSink = Arc<dyn Fn(NoticeActivation) + Send + Sync>;

pub trait NotifierPort: Send + Sync {
    fn show(&self, notice: DesktopNotice);
    fn withdraw(&self, key: &NoticeKey);
    fn withdraw_all(&self);
    fn ring(&self, notice: RingNotice);
    fn stop_ringing(&self, key: &RoomId);
    fn on_activation(&self, sink: ActivationSink);
}
