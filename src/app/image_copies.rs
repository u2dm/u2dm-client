use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use super::event::{ActionOutcome, AppEvent};
use super::input::EventSender;
use super::show_toast;
use super::task_group::TaskGroup;
use crate::commands::messages::{UserMessage, UserMessageKind};
use crate::commands::view::{AppViewState, ImageCopyView, Toast};
use crate::domain::media::MediaResult;
use crate::ports::media::MediaFilePort;
use crate::ports::output::AppOutputPort;

struct Copying {
    request: i32,
    source: String,
}

pub(super) struct ImageCopies {
    media_files: Arc<dyn MediaFilePort>,
    output: Arc<dyn AppOutputPort>,
    events: EventSender,
    tasks: TaskGroup,
    issued: i32,
    copying: Option<Copying>,
}

impl ImageCopies {
    pub(super) fn new(
        media_files: Arc<dyn MediaFilePort>,
        output: Arc<dyn AppOutputPort>,
        events: EventSender,
    ) -> Self {
        Self {
            media_files,
            output,
            events,
            tasks: TaskGroup::new("image copies"),
            issued: 0,
            copying: None,
        }
    }

    pub(super) fn copy<Fut>(&mut self, source: String, file: Fut)
    where
        Fut: Future<Output = MediaResult<PathBuf>> + Send + 'static,
    {
        if self
            .copying
            .as_ref()
            .is_some_and(|copying| copying.source == source)
        {
            tracing::debug!(source, "this image is already being copied");
            return;
        }
        self.tasks.cancel_and_detach();
        self.issued = self.issued.wrapping_add(1);
        let request = self.issued;
        self.copying = Some(Copying { request, source });
        self.output.publish(Box::new(|view| {
            view.image_copy.under_way = true;
            withdraw_failure(view);
        }));
        let media_files = Arc::clone(&self.media_files);
        self.tasks.spawn_reporting(&self.events, async move {
            let outcome = match file.await {
                Ok(path) => ActionOutcome::of(media_files.copy_image(&path).await, |e| {
                    tracing::warn!("failed to copy an image: {e}");
                }),
                Err(reason) => {
                    tracing::warn!(?reason, "failed to fetch an image to copy");
                    ActionOutcome::Failed
                }
            };
            AppEvent::ImageCopied { request, outcome }
        });
    }

    pub(super) fn settled(&mut self, request: i32, outcome: ActionOutcome) {
        if self
            .copying
            .take_if(|copying| copying.request == request)
            .is_none()
        {
            tracing::debug!(request, "dropping an image copy a later one replaced");
            return;
        }
        match outcome {
            ActionOutcome::Done => self.output.publish(Box::new(move |view| {
                view.image_copy = ImageCopyView {
                    under_way: false,
                    copied: request,
                };
            })),
            ActionOutcome::Failed => {
                self.output
                    .publish(Box::new(|view| view.image_copy.under_way = false));
                show_toast(
                    self.output.as_ref(),
                    Toast::Error(UserMessage::new(UserMessageKind::ImageCopyFailed)),
                );
            }
        }
    }

    pub(super) async fn restart(&mut self) {
        self.tasks.restart().await;
        self.copying = None;
    }

    pub(super) async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
    }
}

fn withdraw_failure(view: &mut AppViewState) {
    if matches!(&view.toast, Toast::Error(message) if message.kind == UserMessageKind::ImageCopyFailed)
    {
        view.toast = Toast::None;
    }
}
