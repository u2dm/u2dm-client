use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handoff {
    pub link: Option<String>,
    pub token: Option<String>,
}

pub type HandoffSink = Arc<dyn Fn(Handoff) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffReach {
    Reachable,
    Unreachable,
}

pub trait HandoffPort: Send + Sync {
    fn on_handoff(&self, sink: HandoffSink) -> HandoffReach;
}
