use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::sleep;

use super::profiles;
use crate::domain::profile_book::ProfileBook;

const ECHO_LAG: Duration = Duration::from_millis(400);
const UPLOAD_PREFIX: &str = "mxc://demo.local/profile-upload-";

pub struct SavedBook(watch::Sender<ProfileBook>);

impl Default for SavedBook {
    fn default() -> Self {
        Self(watch::Sender::new(profiles::saved_book()))
    }
}

impl SavedBook {
    pub fn subscribe(&self) -> watch::Receiver<ProfileBook> {
        self.0.subscribe()
    }

    pub fn echo(&self, change: impl FnOnce(&mut ProfileBook) + Send + 'static) {
        let book = self.0.clone();
        tokio::spawn(async move {
            sleep(ECHO_LAG).await;
            book.send_modify(change);
        });
    }
}

pub fn writes_fail() -> bool {
    profiles::scenario().saves_fail
}

fn uploads() -> &'static Mutex<HashMap<String, PathBuf>> {
    static UPLOADS: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
    UPLOADS.get_or_init(Mutex::default)
}

pub fn uploaded(path: PathBuf) -> String {
    let Ok(mut uploads) = uploads().lock() else {
        return format!("{UPLOAD_PREFIX}lost");
    };
    let mxc = format!("{UPLOAD_PREFIX}{}", uploads.len() + 1);
    uploads.insert(mxc.clone(), path);
    mxc
}

pub fn uploaded_avatar(mxc: &str) -> Option<PathBuf> {
    uploads().lock().ok()?.get(mxc).cloned()
}
