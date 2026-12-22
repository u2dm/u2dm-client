use std::future::Future;
use std::path::{Path, PathBuf};
use std::result;
use std::sync::Arc;

use tokio::fs;

use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{PictureRole, Toast, ViewedPicture};
use crate::domain::media::{MediaRendition, WaveformNeed};
use crate::domain::room::RoomId;
use crate::error::{AppError, Result};
use crate::ports::matrix::MediaPort;
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;

pub(super) struct MediaActions {
    media_files: Arc<dyn MediaFilePort>,
    output: Arc<dyn AppOutputPort>,
    tasks: TaskGroup,
}

impl MediaActions {
    pub(super) fn new(media_files: Arc<dyn MediaFilePort>, output: Arc<dyn AppOutputPort>) -> Self {
        Self {
            media_files,
            output,
            tasks: TaskGroup::new("media"),
        }
    }

    fn spawn_cancellable<Fut>(&mut self, work: Fut)
    where
        Fut: Future<Output = ()> + Send + 'static,
    {
        let cancel = self.tasks.token();
        self.tasks.spawn(async move {
            tokio::select! {
                () = cancel.cancelled() => {}
                () = work => {}
            }
        });
    }

    fn open_fetched<Fut>(&mut self, fetch: Fut)
    where
        Fut: Future<Output = result::Result<Vec<u8>, UserMessageKind>> + Send + 'static,
    {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let opened = match fetch.await {
                Ok(data) => media_files.open_media(&data).await.map_err(|e| {
                    tracing::warn!("failed to open media: {e}");
                    match e {
                        AppError::UnviewableMedia => UserMessageKind::MediaNotViewable,
                        _ => UserMessageKind::MediaOpenFailed,
                    }
                }),
                Err(failure) => Err(failure),
            };
            if let Err(failure) = opened {
                show_toast(output.as_ref(), Toast::Error(UserMessage::new(failure)));
            }
        });
    }

    pub(super) fn open_media(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
    ) {
        self.open_fetched(async move {
            media
                .download_media(&room_id, &event_id, MediaRendition::FullFile)
                .await
                .map_err(|e| {
                    tracing::warn!("failed to download media: {e}");
                    UserMessageKind::MediaDownloadFailed
                })
        });
    }

    pub(super) fn open_copy(&mut self, path: PathBuf) {
        self.open_fetched(async move { viewed_bytes(&path).await });
    }

    pub(super) fn open_picture(&mut self, media: Arc<dyn MediaPort>, picture: ViewedPicture) {
        self.open_fetched(async move {
            match media.materialize_mxc_picture(&picture.mxc).await {
                Ok(path) => viewed_bytes(&path).await,
                Err(reason) => {
                    tracing::warn!(?reason, "failed to download a picture to open");
                    Err(UserMessageKind::MediaDownloadFailed)
                }
            }
        });
    }

    pub(super) fn play_video_externally(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
    ) {
        self.play_externally(async move {
            media
                .materialize_video(&room_id, &event_id)
                .await
                .map_err(|reason| {
                    AppError::Other(format!(
                        "video download for event {event_id} failed: {reason:?}"
                    ))
                })
        });
    }

    pub(super) fn play_file_externally(&mut self, path: PathBuf) {
        self.play_externally(async move { Ok(path) });
    }

    pub(super) fn play_audio_externally(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
    ) {
        self.play_externally(async move {
            media
                .materialize_audio(&room_id, &event_id, WaveformNeed::Skip)
                .await
        });
    }

    fn play_externally<Fut>(&mut self, fetch: Fut)
    where
        Fut: Future<Output = Result<PathBuf>> + Send + 'static,
    {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let outcome = match fetch.await {
                Ok(path) => media_files.open_path(&path).await,
                Err(e) => Err(e),
            };
            if let Err(e) = outcome {
                tracing::warn!("failed to play media externally: {e}");
                show_toast(
                    output.as_ref(),
                    Toast::Error(UserMessage::new(UserMessageKind::MediaOpenFailed)),
                );
            }
        });
    }

    pub(super) fn save_file(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
        filename: String,
        mimetype: Option<String>,
    ) {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let chosen = media_files
                .choose_save_path(&filename, mimetype.as_deref())
                .await;
            let saved = match chosen {
                Ok(Some(path)) => {
                    download_into(
                        media.as_ref(),
                        media_files.as_ref(),
                        &room_id,
                        &event_id,
                        path,
                    )
                    .await
                }
                Ok(None) => return,
                Err(e) => {
                    tracing::warn!("the save chooser failed: {e}");
                    SaveOutcome::WriteFailed
                }
            };
            show_toast(output.as_ref(), saved.toast());
        });
    }

    pub(super) fn save_copy(&mut self, from: PathBuf, filename: String, mimetype: Option<String>) {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let saved = save_as(media_files.as_ref(), &from, &filename, mimetype.as_deref()).await;
            if let Some(saved) = saved {
                show_toast(output.as_ref(), saved.toast());
            }
        });
    }

    pub(super) fn save_picture(&mut self, media: Arc<dyn MediaPort>, picture: ViewedPicture) {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let saved = match media.materialize_mxc_picture(&picture.mxc).await {
                Ok(from) => {
                    let filename =
                        picture_filename(media_files.as_ref(), picture.role, &from).await;
                    save_as(media_files.as_ref(), &from, &filename, None).await
                }
                Err(reason) => {
                    tracing::warn!(?reason, "failed to download a picture to save");
                    Some(SaveOutcome::DownloadFailed)
                }
            };
            if let Some(saved) = saved {
                show_toast(output.as_ref(), saved.toast());
            }
        });
    }

    pub(super) async fn cancel_and_drain(&mut self) {
        self.tasks.restart().await;
    }

    pub(super) async fn clear_session(&self) {
        self.media_files.clear_session().await;
    }

    pub(super) async fn drain(&mut self) {
        self.tasks.drain().await;
    }
}

enum SaveOutcome {
    Written(PathBuf),
    DownloadFailed,
    WriteFailed,
}

impl SaveOutcome {
    fn toast(self) -> Toast {
        match self {
            Self::Written(path) => Toast::FileSaved(path.display().to_string()),
            Self::DownloadFailed => {
                Toast::Error(UserMessage::new(UserMessageKind::FileDownloadFailed))
            }
            Self::WriteFailed => Toast::Error(UserMessage::new(UserMessageKind::FileSaveFailed)),
        }
    }
}

async fn picture_filename(
    media_files: &dyn MediaFilePort,
    role: PictureRole,
    file: &Path,
) -> String {
    let stem = match role {
        PictureRole::Avatar => "avatar",
        PictureRole::Banner => "banner",
    };
    match media_files.image_extension(file).await {
        Some(extension) => format!("{stem}.{extension}"),
        None => stem.to_owned(),
    }
}

async fn viewed_bytes(path: &Path) -> result::Result<Vec<u8>, UserMessageKind> {
    fs::read(path).await.map_err(|e| {
        tracing::warn!("the viewed file could not be read to open: {e}");
        UserMessageKind::MediaOpenFailed
    })
}

async fn save_as(
    media_files: &dyn MediaFilePort,
    from: &Path,
    filename: &str,
    mimetype: Option<&str>,
) -> Option<SaveOutcome> {
    match media_files.choose_save_path(filename, mimetype).await {
        Ok(Some(path)) => Some(copy_into(media_files, from, path).await),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!("the save chooser failed: {e}");
            Some(SaveOutcome::WriteFailed)
        }
    }
}

async fn copy_into(media_files: &dyn MediaFilePort, from: &Path, path: PathBuf) -> SaveOutcome {
    let data = match fs::read(from).await {
        Ok(data) => data,
        Err(e) => {
            tracing::warn!("the viewed file could not be read to save: {e}");
            return SaveOutcome::DownloadFailed;
        }
    };
    match media_files.save_to(&path, data).await {
        Ok(()) => SaveOutcome::Written(path),
        Err(e) => {
            tracing::warn!("failed to save file: {e}");
            SaveOutcome::WriteFailed
        }
    }
}

async fn download_into(
    media: &dyn MediaPort,
    media_files: &dyn MediaFilePort,
    room_id: &RoomId,
    event_id: &str,
    path: PathBuf,
) -> SaveOutcome {
    let data = match media
        .download_media(room_id, event_id, MediaRendition::FullFile)
        .await
    {
        Ok(data) => data,
        Err(e) => {
            tracing::warn!("failed to download media to save: {e}");
            return SaveOutcome::DownloadFailed;
        }
    };
    match media_files.save_to(&path, data).await {
        Ok(()) => SaveOutcome::Written(path),
        Err(e) => {
            tracing::warn!("failed to save file: {e}");
            SaveOutcome::WriteFailed
        }
    }
}
