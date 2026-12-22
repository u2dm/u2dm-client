use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::fs;

use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::Toast;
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

    fn spawn_media_action<F, Fut>(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
        download_failure: UserMessageKind,
        act: F,
    ) where
        F: FnOnce(Arc<dyn MediaFilePort>, Arc<dyn AppOutputPort>, String, Vec<u8>) -> Fut
            + Send
            + 'static,
        Fut: Future<Output = ()> + Send,
    {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            match media
                .download_media(&room_id, &event_id, MediaRendition::FullFile)
                .await
            {
                Ok(data) => act(media_files, output, event_id, data).await,
                Err(e) => {
                    tracing::warn!("failed to download media: {e}");
                    show_toast(
                        output.as_ref(),
                        Toast::Error(UserMessage::new(download_failure)),
                    );
                }
            }
        });
    }

    pub(super) fn open_media(
        &mut self,
        media: Arc<dyn MediaPort>,
        room_id: RoomId,
        event_id: String,
    ) {
        self.spawn_media_action(
            media,
            room_id,
            event_id,
            UserMessageKind::MediaDownloadFailed,
            |media_files, output, event_id, data| async move {
                if let Err(e) = media_files.open_media(&event_id, &data).await {
                    tracing::warn!("failed to open media: {e}");
                    let kind = match e {
                        AppError::UnviewableMedia => UserMessageKind::MediaNotViewable,
                        _ => UserMessageKind::MediaOpenFailed,
                    };
                    show_toast(output.as_ref(), Toast::Error(UserMessage::new(kind)));
                }
            },
        );
    }

    pub(super) fn open_copy(&mut self, path: PathBuf, event_id: String) {
        let media_files = Arc::clone(&self.media_files);
        let output = Arc::clone(&self.output);
        self.spawn_cancellable(async move {
            let opened = match fs::read(&path).await {
                Ok(data) => media_files.open_media(&event_id, &data).await,
                Err(e) => Err(AppError::from(e)),
            };
            if let Err(e) = opened {
                tracing::warn!("failed to open the viewed file: {e}");
                let kind = match e {
                    AppError::UnviewableMedia => UserMessageKind::MediaNotViewable,
                    _ => UserMessageKind::MediaOpenFailed,
                };
                show_toast(output.as_ref(), Toast::Error(UserMessage::new(kind)));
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
            let saved = match media_files
                .choose_save_path(&filename, mimetype.as_deref())
                .await
            {
                Ok(Some(path)) => copy_into(media_files.as_ref(), &from, path).await,
                Ok(None) => return,
                Err(e) => {
                    tracing::warn!("the save chooser failed: {e}");
                    SaveOutcome::WriteFailed
                }
            };
            show_toast(output.as_ref(), saved.toast());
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
