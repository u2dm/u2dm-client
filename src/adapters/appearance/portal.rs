use ashpd::desktop::settings::{APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY, ReducedMotion, Settings};
use futures_util::StreamExt;

use crate::ports::appearance::{AppearancePort, MotionPreference, MotionSink};

const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const ENABLE_ANIMATIONS: &str = "enable-animations";

pub(super) struct PortalAppearance;

impl AppearancePort for PortalAppearance {
    fn follow_motion(&self, sink: MotionSink) {
        tokio::spawn(async move {
            if let Err(e) = follow(&sink).await {
                tracing::debug!("not following the desktop's motion preference: {e}");
            }
        });
    }
}

async fn follow(sink: &MotionSink) -> ashpd::Result<()> {
    let settings = Settings::new().await?;
    let mut changes = settings.receive_setting_changed().await?;
    let mut reported = motion(&settings).await;
    if let Some(preference) = reported {
        tracing::debug!(?preference, "read the desktop's motion preference");
        sink(preference);
    }
    while let Some(change) = changes.next().await {
        if !names_motion(change.namespace(), change.key()) {
            continue;
        }
        let now = motion(&settings).await;
        if now != reported
            && let Some(preference) = now
        {
            tracing::debug!(?preference, "the desktop's motion preference changed");
            sink(preference);
        }
        reported = now;
    }
    Ok(())
}

fn names_motion(namespace: &str, key: &str) -> bool {
    (namespace, key) == (APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY)
        || (namespace, key) == (GNOME_INTERFACE, ENABLE_ANIMATIONS)
}

async fn motion(settings: &Settings) -> Option<MotionPreference> {
    if let Ok(motion) = settings.reduced_motion().await {
        return Some(match motion {
            ReducedMotion::ReducedMotion => MotionPreference::Reduced,
            ReducedMotion::NoPreference => MotionPreference::Full,
        });
    }
    let animated = settings
        .read::<bool>(GNOME_INTERFACE, ENABLE_ANIMATIONS)
        .await
        .ok()?;
    Some(if animated {
        MotionPreference::Full
    } else {
        MotionPreference::Reduced
    })
}
