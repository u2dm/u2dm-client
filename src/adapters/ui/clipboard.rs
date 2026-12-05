#[cfg(target_os = "linux")]
mod data_control;

use std::path::PathBuf;

use arboard::Clipboard;
use url::Url;

use crate::domain::media::{PastedImage, PastedMedia};

pub fn pasted_media() -> Option<PastedMedia> {
    let mut clipboard = Clipboard::new()
        .inspect_err(|e| tracing::debug!("the clipboard is unavailable: {e}"))
        .ok()?;
    if let Some(file) = copied_file(&mut clipboard) {
        return Some(PastedMedia::File(file));
    }
    if pasted_text(&mut clipboard).is_some_and(|text| says_more_than_a_link(&text)) {
        return None;
    }
    copied_image(&mut clipboard).map(PastedMedia::Image)
}

#[cfg(target_os = "linux")]
fn pasted_text(clipboard: &mut Clipboard) -> Option<String> {
    match data_control::plain_text() {
        Ok(text) => text,
        Err(e) => {
            tracing::debug!(
                "the clipboard's offer cannot be listed, so arboard reads its text: {e}"
            );
            clipboard.get_text().ok()
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn pasted_text(clipboard: &mut Clipboard) -> Option<String> {
    clipboard.get_text().ok()
}

fn copied_file(clipboard: &mut Clipboard) -> Option<PathBuf> {
    clipboard
        .get()
        .file_list()
        .ok()?
        .into_iter()
        .find(|path| path.is_file())
}

fn copied_image(clipboard: &mut Clipboard) -> Option<PastedImage> {
    let image = clipboard.get_image().ok()?;
    PastedImage::new(
        u32::try_from(image.width).ok()?,
        u32::try_from(image.height).ok()?,
        image.bytes.into_owned(),
    )
}

fn says_more_than_a_link(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && (text.contains(char::is_whitespace) || Url::parse(text).is_err())
}
