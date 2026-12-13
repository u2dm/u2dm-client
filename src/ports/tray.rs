use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    Active,
    NeedsAttention,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayLook {
    pub status: TrayStatus,
    pub tooltip: String,
    pub open_label: String,
    pub quit_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayActivation {
    pub action: TrayAction,
    pub token: Option<String>,
}

pub type TraySink = Arc<dyn Fn(TrayActivation) + Send + Sync>;

pub trait TrayPort: Send + Sync {
    fn on_activation(&self, sink: TraySink);
    fn show(&self, look: TrayLook);
    fn hide(&self);
}
