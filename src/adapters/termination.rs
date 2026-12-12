#[cfg(unix)]
use std::io;

#[cfg(unix)]
use tokio::signal::unix::{Signal, SignalKind, signal};

#[cfg(unix)]
pub fn on_request(stop: impl Fn() + Send + 'static) {
    match signals() {
        Ok((mut terminate, mut interrupt)) => {
            tokio::spawn(async move {
                tokio::select! {
                    _ = terminate.recv() => tracing::info!("told to terminate"),
                    _ = interrupt.recv() => tracing::info!("interrupted"),
                }
                stop();
            });
        }
        Err(e) => tracing::warn!("a signal to stop will end U2DM without a goodbye: {e}"),
    }
}

#[cfg(unix)]
fn signals() -> io::Result<(Signal, Signal)> {
    Ok((
        signal(SignalKind::terminate())?,
        signal(SignalKind::interrupt())?,
    ))
}

#[cfg(not(unix))]
pub fn on_request(_stop: impl Fn() + Send + 'static) {
    tracing::debug!("this platform sends no signals to stop");
}
