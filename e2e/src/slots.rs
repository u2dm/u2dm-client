use std::num::NonZero;
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::{env, thread};

use crate::failure::Failure;

pub(crate) const JOBS_VAR: &str = "U2DM_E2E_JOBS";
const MOST_JOBS_BY_DEFAULT: usize = 6;

struct Slots {
    free: Mutex<usize>,
    freed: Condvar,
}

static SLOTS: OnceLock<Result<Slots, String>> = OnceLock::new();

pub(crate) struct Slot {
    slots: &'static Slots,
}

pub(crate) fn take() -> Result<Slot, Failure> {
    let slots = SLOTS
        .get_or_init(|| {
            capacity().map(|capacity| Slots {
                free: Mutex::new(capacity),
                freed: Condvar::new(),
            })
        })
        .as_ref()
        .map_err(|e| Failure::new(e.clone()))?;
    let mut free = slots.free.lock().unwrap_or_else(PoisonError::into_inner);
    while *free == 0 {
        free = slots
            .freed
            .wait(free)
            .unwrap_or_else(PoisonError::into_inner);
    }
    *free = free.saturating_sub(1);
    Ok(Slot { slots })
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut free = self
            .slots
            .free
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *free = free.saturating_add(1);
        self.slots.freed.notify_one();
    }
}

fn capacity() -> Result<usize, String> {
    match env::var(JOBS_VAR) {
        Ok(text) => text
            .parse::<NonZero<usize>>()
            .map(NonZero::get)
            .map_err(|_| format!("{JOBS_VAR} must be a whole number above 0, not {text:?}")),
        Err(_) => Ok(thread::available_parallelism()
            .map_or(1, NonZero::get)
            .min(MOST_JOBS_BY_DEFAULT)),
    }
}
