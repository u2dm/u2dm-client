use std::io::Read;

use wl_clipboard_rs::paste::{self, ClipboardType, MimeType, Seat};

const PLAIN_TEXT_TYPES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

pub fn plain_text() -> Result<Option<String>, paste::Error> {
    let offered = paste::get_mime_types_ordered(ClipboardType::Regular, Seat::Unspecified)?;
    Ok(PLAIN_TEXT_TYPES
        .into_iter()
        .find(|plain| offered.iter().any(|offer| offer == plain))
        .and_then(read_text))
}

fn read_text(mime_type: &str) -> Option<String> {
    let (mut pipe, _) = paste::get_contents(
        ClipboardType::Regular,
        Seat::Unspecified,
        MimeType::Specific(mime_type),
    )
    .inspect_err(|e| tracing::debug!(mime_type, "the clipboard's text was refused: {e}"))
    .ok()?;
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes)
        .inspect_err(|e| tracing::debug!(mime_type, "the clipboard's text could not be read: {e}"))
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
