use std::time::Duration;

use super::device_test::{PERCENT, decibel_loudness, level_percent, loudness_percent};

const SPEAKING_DECIBELS: f64 = -35.0;
const SPEAKING_HOLD: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Voice {
    loud_at: Option<Duration>,
    shown: Option<u8>,
}

impl Voice {
    pub fn heard(&mut self, percent: u8, at: Duration) -> bool {
        if percent >= loudness_percent(decibel_loudness(SPEAKING_DECIBELS)) {
            self.loud_at = Some(at);
        }
        let speaking = self
            .loud_at
            .is_some_and(|loud_at| at.saturating_sub(loud_at) < SPEAKING_HOLD);
        let shown = speaking.then(|| level_percent(f32::from(percent) / PERCENT));
        let changed = shown != self.shown;
        self.shown = shown;
        changed
    }

    pub const fn shown(&self) -> Option<u8> {
        self.shown
    }
}
