use std::fmt::Write;
#[cfg(feature = "demo")]
use std::sync::OnceLock;
#[cfg(feature = "demo")]
use std::time::Instant;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "demo")]
static SET_CLOCK: OnceLock<(SystemTime, Instant)> = OnceLock::new();

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").ok();
    }
    out
}

pub fn hex_encode_id(s: &str) -> String {
    hex_encode(s.as_bytes())
}

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(buf.as_mut_slice());
    hex_encode(&buf)
}

#[cfg(feature = "demo")]
pub fn set_clock(to: SystemTime) {
    SET_CLOCK.set((to, Instant::now())).ok();
}

#[cfg(feature = "demo")]
pub fn now() -> SystemTime {
    SET_CLOCK
        .get()
        .map_or_else(SystemTime::now, |(set_to, set_at)| {
            *set_to + set_at.elapsed()
        })
}

#[cfg(not(feature = "demo"))]
pub fn now() -> SystemTime {
    SystemTime::now()
}

pub fn unix_now_ms() -> u64 {
    now().duration_since(UNIX_EPOCH).map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

const BYTE_UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
const BYTE_STEP: f64 = 1024.0;

pub fn format_bytes(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= BYTE_STEP && unit + 1 < BYTE_UNITS.len() {
        size /= BYTE_STEP;
        unit += 1;
    }
    let label = BYTE_UNITS.get(unit).copied().unwrap_or("B");
    if unit == 0 {
        format!("{bytes} {label}")
    } else {
        format!("{size:.1} {label}")
    }
}

pub fn lookup<K: PartialEq<Q>, Q, V: Copy>(table: &[(K, V)], key: &Q) -> Option<V> {
    table
        .iter()
        .find(|(entry, _)| entry == key)
        .map(|(_, value)| *value)
}

pub fn saturating_i32<T: TryInto<i32>>(value: T) -> i32 {
    value.try_into().unwrap_or(i32::MAX)
}
