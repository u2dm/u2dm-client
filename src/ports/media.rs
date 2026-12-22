use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::domain::media::{AttachmentPick, ContentKey, MediaFailure, PickedAttachment, Waveform};
use crate::error::Result;

#[async_trait]
pub trait MediaFilePort: Send + Sync {
    async fn open_media(&self, data: &[u8]) -> Result<()>;
    async fn open_path(&self, path: &Path) -> Result<()>;
    async fn pick_attachment(&self, pick: AttachmentPick) -> Result<Option<PickedAttachment>>;
    async fn release_attachment(&self, picked: PickedAttachment);
    async fn choose_save_path(
        &self,
        filename: &str,
        mimetype: Option<&str>,
    ) -> Result<Option<PathBuf>>;
    async fn save_to(&self, path: &Path, data: Vec<u8>) -> Result<()>;
    async fn image_extension(&self, path: &Path) -> Option<&'static str>;
    async fn copy_image(&self, path: &Path) -> Result<()>;
    async fn choose_key_export(&self, default_filename: &str) -> Result<Option<PathBuf>>;
    async fn pick_key_file(&self) -> Result<Option<PathBuf>>;
    async fn clear_session(&self);
}

pub trait MediaCache: Send + Sync {
    fn thumbnail_path(&self, content: &ContentKey) -> Option<PathBuf>;
    fn thumbnail_failure(&self, content: &ContentKey) -> Option<MediaFailure>;
    fn withholds(&self, content: &ContentKey) -> bool;
    fn user_avatar_path(&self, mxc: &str) -> Option<PathBuf>;
    fn encrypted_avatar_path(&self, content: &ContentKey) -> Option<PathBuf>;
    fn room_avatar_path(&self, mxc: &str) -> Option<PathBuf>;
    fn space_avatar_path(&self, mxc: &str) -> Option<PathBuf>;
    fn banner_path(&self, mxc: &str) -> Option<PathBuf>;
    fn profile_banner_path(&self, mxc: &str) -> Option<PathBuf>;
    fn sticker_path(&self, mxc: &str) -> Option<PathBuf>;
    fn sticker_failed(&self, mxc: &str) -> bool;
    fn custom_emoji_path(&self, mxc: &str) -> Option<PathBuf>;
    fn audio_path(&self, content: &ContentKey) -> Option<PathBuf>;
    fn audio_failure(&self, content: &ContentKey) -> Option<MediaFailure>;
    fn audio_waveform(&self, content: &ContentKey) -> Option<Waveform>;
}
