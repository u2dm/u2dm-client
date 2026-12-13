#[cfg(target_os = "linux")]
mod sni;

use std::sync::Arc;

use crate::ports::tray::TrayPort;
#[cfg(not(target_os = "linux"))]
use crate::ports::tray::{TrayLook, TraySink};

#[cfg(target_os = "linux")]
pub fn desktop() -> Arc<dyn TrayPort> {
    Arc::new(sni::SniTray::new())
}

#[cfg(not(target_os = "linux"))]
pub fn desktop() -> Arc<dyn TrayPort> {
    Arc::new(NoTray)
}

#[cfg(not(target_os = "linux"))]
struct NoTray;

#[cfg(not(target_os = "linux"))]
impl TrayPort for NoTray {
    fn on_activation(&self, _sink: TraySink) {}

    fn show(&self, _look: TrayLook) {
        tracing::debug!("this platform shows no tray icon");
    }

    fn hide(&self) {}
}
