#[cfg(target_os = "linux")]
mod portal;

use std::path::PathBuf;
use std::sync::Arc;

#[cfg(not(target_os = "linux"))]
use async_trait::async_trait;

use crate::ports::background::BackgroundPort;
#[cfg(not(target_os = "linux"))]
use crate::ports::background::{BackgroundGrant, BackgroundRefusal, BackgroundRule};

#[cfg(target_os = "linux")]
pub fn desktop(autostart_entry: PathBuf) -> Arc<dyn BackgroundPort> {
    Arc::new(portal::PortalBackground::new(autostart_entry))
}

#[cfg(not(target_os = "linux"))]
pub fn desktop(_autostart_entry: PathBuf) -> Arc<dyn BackgroundPort> {
    Arc::new(NoBackground)
}

#[cfg(not(target_os = "linux"))]
struct NoBackground;

#[cfg(not(target_os = "linux"))]
#[async_trait]
impl BackgroundPort for NoBackground {
    fn rule(&self) -> BackgroundRule {
        BackgroundRule::Unsupported
    }

    fn starts_at_login(&self) -> Option<bool> {
        None
    }

    async fn request(&self, _start_at_login: bool) -> Result<BackgroundGrant, BackgroundRefusal> {
        Err(BackgroundRefusal::NoPortal)
    }
}
