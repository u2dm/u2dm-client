use std::ffi::OsStr;
use std::io::{Cursor, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs, process};

use async_trait::async_trait;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{
    DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, RgbaImage, hooks,
};
use rfd::AsyncFileDialog;
use tokio::fs as async_fs;
use tokio::task::spawn_blocking;

use crate::adapters::image_clipboard::ImageClipboard;
use crate::adapters::image_codecs::upright::read_upright;
use crate::adapters::{container, image_codecs, private_fs, video};
use crate::domain::media::{
    AttachmentPick, PastedImage, PastedMedia, PickedAttachment, Waveform, file_extension,
};
use crate::domain::member_name::steers_direction;
use crate::error::{AppError, Result};
use crate::ports::media::MediaFilePort;
use crate::util::{lookup, random_hex};

const MEDIA_DIR: &str = "u2dm-media";
const MEDIA_RETENTION: Duration = Duration::from_hours(24);
const SESSION_TOKEN_BYTES: usize = 8;
const FILE_TOKEN_BYTES: usize = 16;
const ROOT_TOKEN_BYTES: usize = 16;
const ROOT_ATTEMPTS: usize = 8;
const FALLBACK_MIME: &str = "application/octet-stream";
const POSTER_MAX_EDGE: u32 = 800;
const POSTER_QUALITY: u8 = 80;
const PASTED_IMAGE_FILENAME: &str = "image.png";
const PASTED_IMAGE_COMPRESSION: CompressionType = CompressionType::Level(3);
const COPIED_SVG_EDGE: u32 = 4096;
const UNNAMED_SAVE: &str = "attachment";
const NAME_MAX_BYTES: usize = 255;
const SNIFFED_HEAD_BYTES: u64 = 8192;

const PICKABLE_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];
const PICKABLE_MEDIA_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff", "avif", "heic", "heif",
    "jxl", "mp4", "m4v", "mov", "3gp", "3g2", "webm", "mkv", "avi",
];

const LAUNCHER_SAFE_IMAGE_FORMATS: &[(ImageFormat, &str)] = &[
    (ImageFormat::Png, "png"),
    (ImageFormat::Jpeg, "jpg"),
    (ImageFormat::Gif, "gif"),
    (ImageFormat::WebP, "webp"),
    (ImageFormat::Bmp, "bmp"),
    (ImageFormat::Ico, "ico"),
    (ImageFormat::Tiff, "tiff"),
    (ImageFormat::Avif, "avif"),
    (ImageFormat::Qoi, "qoi"),
];

const HOOKED_IMAGE_TYPES: &[(&str, &str)] = &[
    ("image/heic", "heic"),
    ("image/heic-sequence", "heic"),
    ("image/heif", "heif"),
    ("image/heif-sequence", "heif"),
    ("image/jxl", "jxl"),
];

pub struct DesktopMediaFiles {
    session_dir: Option<PathBuf>,
    image_clipboard: ImageClipboard,
}

impl DesktopMediaFiles {
    pub fn new() -> Self {
        Self {
            session_dir: open_root().and_then(|root| open_session_dir(&root)),
            image_clipboard: ImageClipboard::default(),
        }
    }

    pub(crate) async fn describe(&self, path: &Path) -> Result<PickedAttachment> {
        describe_in(path, self.session_dir.as_deref()).await
    }

    async fn pick_from(&self, dialog: AsyncFileDialog) -> Result<Option<PickedAttachment>> {
        let Some(handle) = dialog.pick_file().await else {
            return Ok(None);
        };
        self.describe(handle.path()).await.map(Some)
    }

    async fn describe_pasted_image(&self, image: PastedImage) -> Result<PickedAttachment> {
        let session_dir = self.session_dir()?;
        let png = spawn_blocking(move || encode_png(&image))
            .await
            .map_err(|e| AppError::Other(format!("failed to encode the pasted image: {e}")))??;
        let path = write_session_file(session_dir, "png", &png).await?;
        let picked = self.describe(&path).await?;
        Ok(PickedAttachment {
            filename: PASTED_IMAGE_FILENAME.to_owned(),
            ..picked
        })
    }

    fn session_dir(&self) -> Result<&Path> {
        self.session_dir.as_deref().ok_or_else(|| {
            AppError::Other("no private directory is available to open media from".into())
        })
    }
}

#[async_trait]
impl MediaFilePort for DesktopMediaFiles {
    async fn open_media(&self, data: &[u8]) -> Result<()> {
        let session_dir = self.session_dir()?;
        let extension = launcher_safe_extension(data).ok_or(AppError::UnviewableMedia)?;
        let path = write_session_file(session_dir, extension, data).await?;
        spawn_blocking(move || open::that_detached(&path))
            .await
            .map_err(|e| AppError::Other(format!("failed to launch media viewer: {e}")))??;
        Ok(())
    }

    async fn open_path(&self, path: &Path) -> Result<()> {
        let path = path.to_path_buf();
        spawn_blocking(move || open::that_detached(&path))
            .await
            .map_err(|e| AppError::Other(format!("failed to launch media viewer: {e}")))??;
        Ok(())
    }

    async fn pick_attachment(&self, pick: AttachmentPick) -> Result<Option<PickedAttachment>> {
        match pick {
            AttachmentPick::Media => {
                self.pick_from(
                    AsyncFileDialog::new()
                        .set_title("Send a photo or video")
                        .add_filter("Photos and videos", PICKABLE_MEDIA_EXTENSIONS),
                )
                .await
            }
            AttachmentPick::Document => {
                self.pick_from(AsyncFileDialog::new().set_title("Send a document"))
                    .await
            }
            AttachmentPick::Image => {
                self.pick_from(
                    AsyncFileDialog::new()
                        .set_title("Choose an image")
                        .add_filter("Images", PICKABLE_IMAGE_EXTENSIONS),
                )
                .await
            }
            AttachmentPick::Pasted(PastedMedia::File(path)) => self.describe(&path).await.map(Some),
            AttachmentPick::Pasted(PastedMedia::Image(image)) => {
                self.describe_pasted_image(image).await.map(Some)
            }
        }
    }

    async fn release_attachment(&self, picked: PickedAttachment) {
        let Some(session_dir) = self.session_dir.as_deref() else {
            return;
        };
        let written_here = [Some(picked.path), picked.poster]
            .into_iter()
            .flatten()
            .filter(|path| path.parent() == Some(session_dir));
        for path in written_here {
            if let Err(e) = async_fs::remove_file(&path).await
                && e.kind() != ErrorKind::NotFound
            {
                tracing::debug!("failed to remove {}: {e}", path.display());
            }
        }
    }

    async fn choose_save_path(
        &self,
        filename: &str,
        mimetype: Option<&str>,
    ) -> Result<Option<PathBuf>> {
        let dialog = AsyncFileDialog::new().set_file_name(suggested_save_name(filename, mimetype));
        Ok(dialog
            .save_file()
            .await
            .map(|file_handle| file_handle.path().to_path_buf()))
    }

    async fn save_to(&self, path: &Path, data: Vec<u8>) -> Result<()> {
        async_fs::write(path, data).await?;
        Ok(())
    }

    async fn image_extension(&self, path: &Path) -> Option<&'static str> {
        match async_fs::read(path).await {
            Ok(data) => launcher_safe_image_extension(&data),
            Err(e) => {
                tracing::debug!("a picture could not be read to name its copy: {e}");
                None
            }
        }
    }

    async fn copy_image(&self, path: &Path) -> Result<()> {
        let copy = self.image_clipboard.next_copy();
        let image = image_to_copy(path).await?;
        spawn_blocking(move || copy.hold(image))
            .await
            .map_err(|e| AppError::Other(format!("failed to copy an image: {e}")))?
            .map_err(|e| AppError::Other(format!("the clipboard took no image: {e}")))
    }

    async fn choose_key_export(&self, default_filename: &str) -> Result<Option<PathBuf>> {
        let dialog = AsyncFileDialog::new()
            .set_title("Export room keys")
            .set_file_name(default_filename);
        Ok(dialog
            .save_file()
            .await
            .map(|file_handle| file_handle.path().to_path_buf()))
    }

    async fn pick_key_file(&self) -> Result<Option<PathBuf>> {
        let dialog = AsyncFileDialog::new().set_title("Import room keys");
        Ok(dialog
            .pick_file()
            .await
            .map(|file_handle| file_handle.path().to_path_buf()))
    }

    async fn clear_session(&self) {
        let Some(session_dir) = self.session_dir.as_deref() else {
            return;
        };
        match async_fs::remove_dir_all(session_dir).await {
            Ok(()) => tracing::debug!("cleared session media directory"),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("failed to clear session media directory: {e}"),
        }
        if let Err(e) = private_fs::create_dir(session_dir).await {
            tracing::debug!("failed to recreate session media directory: {e}");
        }
    }
}

pub(crate) async fn image_to_copy(path: &Path) -> Result<RgbaImage> {
    let path = path.to_path_buf();
    spawn_blocking(move || read_upright(&path, COPIED_SVG_EDGE).map(DynamicImage::into_rgba8))
        .await
        .map_err(|e| AppError::Other(format!("failed to decode an image to copy: {e}")))?
        .map_err(|e| AppError::Other(format!("an image to copy could not be decoded: {e}")))
}

fn encode_png(image: &PastedImage) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, PASTED_IMAGE_COMPRESSION, FilterType::Adaptive)
        .write_image(
            image.rgba(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| AppError::Other(format!("failed to encode the pasted image: {e}")))?;
    Ok(png)
}

async fn describe_in(path: &Path, poster_dir: Option<&Path>) -> Result<PickedAttachment> {
    let metadata = async_fs::metadata(path).await?;
    if !metadata.is_file() {
        return Err(AppError::Other(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::Other("the chosen file has no usable name".into()))?
        .to_owned();

    let (mimetype, inspected) = inspect(path, sniff_mimetype(path).await, poster_dir).await;

    Ok(PickedAttachment {
        path: path.to_path_buf(),
        filename,
        mimetype,
        size: metadata.len(),
        dimensions: inspected.dimensions,
        duration: inspected.duration,
        poster: inspected.poster,
        waveform: inspected.waveform,
    })
}

#[derive(Default)]
struct Inspected {
    dimensions: Option<(u32, u32)>,
    duration: Option<Duration>,
    poster: Option<PathBuf>,
    waveform: Option<Waveform>,
}

async fn inspect(path: &Path, mimetype: String, poster_dir: Option<&Path>) -> (String, Inspected) {
    if mimetype.starts_with("image/") {
        let dimensions = probe_dimensions(path.to_path_buf()).await;
        return (
            mimetype,
            Inspected {
                dimensions,
                ..Inspected::default()
            },
        );
    }
    if mimetype.starts_with("audio/") {
        let canonical = container::canonical_audio_mime(&mimetype).to_owned();
        return (canonical, inspect_audio(path).await.unwrap_or_default());
    }
    if !mimetype.starts_with("video/") {
        return (mimetype, Inspected::default());
    }
    if let Some(inspected) = inspect_video(path, poster_dir).await {
        return (mimetype, inspected);
    }
    match container::audio_only_mime(&mimetype) {
        Some(audio) => match inspect_audio(path).await {
            Some(inspected) => (audio.to_owned(), inspected),
            None => (mimetype, Inspected::default()),
        },
        None => (mimetype, Inspected::default()),
    }
}

async fn inspect_video(path: &Path, poster_dir: Option<&Path>) -> Option<Inspected> {
    let owned = path.to_path_buf();
    let probed = spawn_blocking(move || video::probe(&owned))
        .await
        .ok()
        .flatten()?;
    let poster = match poster_dir {
        Some(dir) => write_poster(path, dir).await,
        None => None,
    };
    Some(Inspected {
        dimensions: Some((probed.width, probed.height)),
        duration: probed.duration,
        poster,
        waveform: None,
    })
}

async fn inspect_audio(path: &Path) -> Option<Inspected> {
    let owned = path.to_path_buf();
    let probed = spawn_blocking(move || video::probe_audio(&owned))
        .await
        .ok()
        .flatten()?;
    Some(Inspected {
        duration: probed.duration,
        waveform: probed.waveform,
        ..Inspected::default()
    })
}

async fn write_poster(path: &Path, dir: &Path) -> Option<PathBuf> {
    let owned = path.to_path_buf();
    let jpeg = spawn_blocking(move || video::poster_jpeg(&owned, POSTER_MAX_EDGE, POSTER_QUALITY))
        .await
        .ok()
        .flatten()?;
    write_session_file(dir, "jpg", &jpeg).await.ok()
}

async fn write_session_file(dir: &Path, extension: &str, bytes: &[u8]) -> Result<PathBuf> {
    private_fs::create_dir(dir).await?;
    let path = dir.join(format!("{}.{extension}", random_hex(FILE_TOKEN_BYTES)));
    private_fs::write_private(&path, bytes).await?;
    Ok(path)
}

async fn sniff_mimetype(path: &Path) -> String {
    if let Some(inferred) = sniff_magic(path.to_path_buf()).await {
        return inferred;
    }
    mime_guess::from_path(path)
        .first_raw()
        .unwrap_or(FALLBACK_MIME)
        .to_owned()
}

async fn sniff_magic(path: PathBuf) -> Option<String> {
    spawn_blocking(move || {
        let mut head = Vec::new();
        fs::File::open(&path)
            .ok()?
            .take(SNIFFED_HEAD_BYTES)
            .read_to_end(&mut head)
            .ok()?;
        container::sniffed_mime(&head).map(str::to_owned)
    })
    .await
    .ok()
    .flatten()
}

async fn probe_dimensions(path: PathBuf) -> Option<(u32, u32)> {
    spawn_blocking(move || {
        ImageReader::open(&path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()
    })
    .await
    .ok()
    .flatten()
}

pub(crate) fn suggested_save_name(filename: &str, mimetype: Option<&str>) -> String {
    let readable: String = last_path_part(filename)
        .chars()
        .filter(|c| !c.is_control() && !steers_direction(*c))
        .collect();
    let visible = readable.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = if visible.is_empty() {
        UNNAMED_SAVE
    } else {
        visible
    };
    let named = match mimetype.and_then(declared_extension) {
        Some(extension) if file_extension(stem).is_empty() => format!("{stem}.{extension}"),
        _ => stem.to_owned(),
    };
    within_name_max(named)
}

fn last_path_part(filename: &str) -> &str {
    filename
        .rsplit(['/', '\\'])
        .find(|part| !part.trim().is_empty())
        .unwrap_or_default()
}

fn declared_extension(mimetype: &str) -> Option<&'static str> {
    let essence = mimetype
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    ImageFormat::from_mime_type(&essence)
        .and_then(|format| lookup(LAUNCHER_SAFE_IMAGE_FORMATS, &format))
        .or_else(|| lookup(HOOKED_IMAGE_TYPES, &essence.as_str()))
        .or_else(|| container::extension_of(&essence))
}

fn within_name_max(name: String) -> String {
    if name.len() <= NAME_MAX_BYTES {
        return name;
    }
    let extension = file_extension(&name);
    let suffix = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };
    let stem = name.strip_suffix(suffix.as_str()).unwrap_or(&name);
    let kept = stem.floor_char_boundary(NAME_MAX_BYTES - suffix.len());
    format!("{}{suffix}", stem.get(..kept).unwrap_or_default())
}

fn launcher_safe_extension(data: &[u8]) -> Option<&'static str> {
    launcher_safe_image_extension(data)
        .or_else(|| container::launcher_safe_video_extension(data))
        .or_else(|| container::launcher_safe_audio_extension(data))
}

fn launcher_safe_image_extension(data: &[u8]) -> Option<&'static str> {
    built_in_image_extension(data).or_else(|| hooked_image_extension(data))
}

fn built_in_image_extension(data: &[u8]) -> Option<&'static str> {
    let format = image::guess_format(data).ok()?;
    let extension = lookup(LAUNCHER_SAFE_IMAGE_FORMATS, &format)?;
    if format.reading_enabled() && !header_parses(data, format) {
        return None;
    }
    Some(extension)
}

fn hooked_image_extension(data: &[u8]) -> Option<&'static str> {
    let extension = image_codecs::hooked_extension(data)?;
    if hooks::decoding_hook_registered(OsStr::new(extension)) && !guessed_header_parses(data) {
        return None;
    }
    Some(extension)
}

fn header_parses(data: &[u8], format: ImageFormat) -> bool {
    ImageReader::with_format(Cursor::new(data), format)
        .into_dimensions()
        .is_ok()
}

fn guessed_header_parses(data: &[u8]) -> bool {
    ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .is_ok_and(|reader| reader.into_dimensions().is_ok())
}

fn open_root() -> Option<PathBuf> {
    let root = adopt_stable_root().or_else(unpredictable_root)?;
    sweep_stale(&root);
    let temp_root = env::temp_dir().join(MEDIA_DIR);
    if temp_root != root && private_fs::is_private_dir(&temp_root) {
        sweep_stale(&temp_root);
    }
    Some(root)
}

fn adopt_stable_root() -> Option<PathBuf> {
    let stable_root = per_user_dir().unwrap_or_else(env::temp_dir).join(MEDIA_DIR);
    match claim_dir(&stable_root) {
        Claim::Created | Claim::Adopted => Some(stable_root),
        Claim::Rejected => {
            tracing::warn!(
                path = %stable_root.display(),
                "media directory is not private to this user, falling back to an unpredictable one"
            );
            None
        }
    }
}

fn unpredictable_root() -> Option<PathBuf> {
    let parent = env::temp_dir();
    (0..ROOT_ATTEMPTS)
        .map(|_| parent.join(format!("{MEDIA_DIR}-{}", random_hex(ROOT_TOKEN_BYTES))))
        .find(|candidate| matches!(claim_dir(candidate), Claim::Created))
}

fn open_session_dir(root: &Path) -> Option<PathBuf> {
    let session_dir = root.join(format!(
        "session-{}-{}",
        process::id(),
        random_hex(SESSION_TOKEN_BYTES)
    ));
    matches!(claim_dir(&session_dir), Claim::Created).then_some(session_dir)
}

enum Claim {
    Created,
    Adopted,
    Rejected,
}

fn claim_dir(dir: &Path) -> Claim {
    match private_fs::create_dir_exclusive_blocking(dir) {
        Ok(()) => Claim::Created,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            if private_fs::is_private_dir(dir) {
                Claim::Adopted
            } else {
                Claim::Rejected
            }
        }
        Err(e) => {
            tracing::debug!("failed to create media directory {}: {e}", dir.display());
            Claim::Rejected
        }
    }
}

#[cfg(unix)]
fn per_user_dir() -> Option<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute() && private_fs::is_private_dir(dir))
}

#[cfg(not(unix))]
fn per_user_dir() -> Option<PathBuf> {
    None
}

fn sweep_stale(base_dir: &Path) {
    let Ok(entries) = fs::read_dir(base_dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(metadata) = own_stale_entry(&path, now) else {
            continue;
        };
        remove_entry(&path, metadata.is_dir());
    }
}

fn own_stale_entry(path: &Path, now: SystemTime) -> Option<fs::Metadata> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() || !private_fs::is_owned_by_current_user(&metadata) {
        return None;
    }
    let age = now.duration_since(metadata.modified().ok()?).ok()?;
    (age > MEDIA_RETENTION).then_some(metadata)
}

fn remove_entry(path: &Path, is_dir: bool) {
    let result = if is_dir {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = result {
        tracing::debug!("failed to remove stale media entry {}: {e}", path.display());
    }
}
