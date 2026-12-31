use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy)]
pub enum UploadedAs {
    Banner,
    Profile,
    RoomAvatar,
}

impl UploadedAs {
    const fn prefix(self) -> &'static str {
        match self {
            Self::Banner => "mxc://demo.local/banner-upload-",
            Self::Profile => "mxc://demo.local/profile-upload-",
            Self::RoomAvatar => "mxc://demo.local/avatar-upload-",
        }
    }
}

static UPLOADS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

pub fn upload(kind: UploadedAs, file: PathBuf) -> String {
    let prefix = kind.prefix();
    let Ok(mut uploads) = UPLOADS.lock() else {
        return format!("{prefix}lost");
    };
    let earlier = uploads.keys().filter(|mxc| mxc.starts_with(prefix)).count();
    let mxc = format!("{prefix}{}", earlier + 1);
    uploads.insert(mxc.clone(), file);
    mxc
}

pub fn uploaded_file(mxc: &str) -> Option<PathBuf> {
    UPLOADS.lock().ok()?.get(mxc).cloned()
}
