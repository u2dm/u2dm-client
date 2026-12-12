use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundRule {
    Free,
    NeedsPermission,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundGrant {
    pub runs: bool,
    pub starts_at_login: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundRefusal {
    Denied,
    NoPortal,
    NotInstalled,
    Failed,
}

#[async_trait]
pub trait BackgroundPort: Send + Sync {
    fn rule(&self) -> BackgroundRule;
    fn starts_at_login(&self) -> Option<bool>;
    async fn request(&self, start_at_login: bool) -> Result<BackgroundGrant, BackgroundRefusal>;
}
