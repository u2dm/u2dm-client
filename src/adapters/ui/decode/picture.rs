use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::{iter, thread};

use image::{RgbaImage, imageops};
use slint::{Rgba8Pixel, SharedPixelBuffer};

use super::VIEWER_MAX_DIMENSION;
use super::cache::{DecodeFailure, decode_upright};

const SMALLEST_SIZE: u32 = 512;

pub struct Picture {
    pub sizes: Vec<SharedPixelBuffer<Rgba8Pixel>>,
    pub source_width: u32,
    pub source_height: u32,
}

type Delivery = Box<dyn FnOnce(Result<Picture, DecodeFailure>) + Send>;

struct Job {
    path: PathBuf,
    deliver: Delivery,
}

#[derive(Default)]
struct Newest {
    job: Mutex<Option<Job>>,
    signal: Condvar,
}

thread_local! {
    static WORKER: RefCell<Option<Arc<Newest>>> = const { RefCell::new(None) };
}

fn lock(job: &Mutex<Option<Job>>) -> MutexGuard<'_, Option<Job>> {
    job.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn decode_picture(
    path: PathBuf,
    deliver: impl FnOnce(Result<Picture, DecodeFailure>) + Send + 'static,
) {
    let Some(newest) = worker() else {
        deliver(Err(DecodeFailure::Unreadable));
        return;
    };
    let superseded = lock(&newest.job).replace(Job {
        path,
        deliver: Box::new(deliver),
    });
    newest.signal.notify_one();
    if let Some(superseded) = superseded {
        tracing::debug!(
            "a newer picture replaced {} before it was decoded",
            superseded.path.display()
        );
    }
}

fn worker() -> Option<Arc<Newest>> {
    WORKER.with_borrow_mut(|slot| {
        if slot.is_none() {
            let newest = Arc::new(Newest::default());
            let decoding = Arc::clone(&newest);
            match thread::Builder::new()
                .name("u2dm-picture-decode".to_owned())
                .spawn(move || decode_newest(&decoding))
            {
                Ok(_) => *slot = Some(newest),
                Err(e) => tracing::warn!("failed to spawn the picture decode thread: {e}"),
            }
        }
        slot.clone()
    })
}

fn decode_newest(newest: &Newest) {
    loop {
        let Job { path, deliver } = next_job(newest);
        let picture = decode_upright(&path, VIEWER_MAX_DIMENSION).map(|upright| Picture {
            sizes: halving_sizes(upright.fitted)
                .map(|size| pixels_of(&size))
                .collect(),
            source_width: upright.source_width,
            source_height: upright.source_height,
        });
        deliver(picture);
    }
}

fn halving_sizes(largest: RgbaImage) -> impl Iterator<Item = RgbaImage> {
    iter::successors(Some(largest), |larger| {
        let (width, height) = larger.dimensions();
        (width.max(height) > SMALLEST_SIZE)
            .then(|| imageops::thumbnail(larger, width.div_ceil(2), height.div_ceil(2)))
    })
}

fn pixels_of(size: &RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(size.as_raw(), size.width(), size.height())
}

fn next_job(newest: &Newest) -> Job {
    let mut job = lock(&newest.job);
    loop {
        if let Some(taken) = job.take() {
            return taken;
        }
        job = newest
            .signal
            .wait(job)
            .unwrap_or_else(PoisonError::into_inner);
    }
}
