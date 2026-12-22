use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use arboard::{Clipboard, Error, ImageData};
use image::RgbaImage;

#[derive(Default)]
pub struct ImageClipboard {
    newest: Arc<AtomicU64>,
    held: Arc<Mutex<Option<Clipboard>>>,
}

impl ImageClipboard {
    pub fn next_copy(&self) -> ImageCopy {
        ImageCopy {
            number: self.newest.fetch_add(1, Ordering::Relaxed).wrapping_add(1),
            newest: Arc::clone(&self.newest),
            held: Arc::clone(&self.held),
        }
    }
}

pub struct ImageCopy {
    number: u64,
    newest: Arc<AtomicU64>,
    held: Arc<Mutex<Option<Clipboard>>>,
}

impl ImageCopy {
    pub fn hold(self, image: RgbaImage) -> Result<(), Error> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if self.newest.load(Ordering::Relaxed) != self.number {
            tracing::debug!("a later copy replaced this image before it reached the clipboard");
            return Ok(());
        }
        let mut clipboard = match held.take() {
            Some(clipboard) => clipboard,
            None => Clipboard::new()?,
        };
        clipboard.set_image(ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Owned(image.into_raw()),
        })?;
        *held = Some(clipboard);
        Ok(())
    }
}
