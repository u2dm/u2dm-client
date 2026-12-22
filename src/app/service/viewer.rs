use super::AppService;
use crate::app::viewer::{ViewedMessage, ViewedTarget};
use crate::commands::view::{PictureRole, PictureSubject, ViewedPicture};
use crate::domain::room::RoomId;
use crate::domain::timeline::{MediaPlace, ViewedKind};

impl AppService {
    pub(super) fn settle_media_lookup(
        &mut self,
        room_id: &RoomId,
        generation: i32,
        request: u64,
        place: Option<Box<MediaPlace>>,
    ) {
        let Some(port) = self.port(|a| &a.media) else {
            return;
        };
        let place = place
            .filter(|_| self.active_timeline.is_current(room_id, generation))
            .map(|place| *place);
        self.viewer.located(port, request, place);
    }

    pub(super) fn view_picture(&mut self, subject: PictureSubject) {
        let Some(port) = self.port(|a| &a.media) else {
            return;
        };
        let Some(picture) = self.picture_of(subject) else {
            tracing::debug!(%subject, "there is no such picture on screen to view");
            return;
        };
        self.viewer.open_picture(port, picture);
    }

    fn picture_of(&self, subject: PictureSubject) -> Option<ViewedPicture> {
        match subject {
            PictureSubject::UserAvatar => self.user_info.viewed_avatar(),
            PictureSubject::ProfileBanner => self.user_info.viewed_banner(),
            PictureSubject::RoomAvatar => self.room_info.viewed_avatar(),
            PictureSubject::RoomBanner => {
                let banner = self
                    .room_banners
                    .sheet_banner(self.room_info.shown_room()?)?;
                Some(ViewedPicture {
                    role: PictureRole::Banner,
                    name: self.room_info.shown_name()?.to_owned(),
                    mxc: banner.mxc.clone(),
                })
            }
            PictureSubject::SpaceBanner => {
                let (space_id, banner) = self.room_banners.space_banner()?;
                Some(ViewedPicture {
                    role: PictureRole::Banner,
                    name: self.room_directory.space(space_id)?.name.clone(),
                    mxc: banner.mxc.clone(),
                })
            }
        }
    }

    pub(super) fn save_viewed(&mut self) {
        match self.viewer.target() {
            Some(ViewedTarget::Message(message)) => self.save_viewed_message(message),
            Some(ViewedTarget::Picture(picture)) => {
                if let Some(port) = self.port(|a| &a.media) {
                    self.media.save_picture(port, picture);
                }
            }
            None => {}
        }
    }

    fn save_viewed_message(&mut self, message: ViewedMessage) {
        let ViewedMessage {
            room_id,
            event_id,
            filename,
            mimetype,
            path,
            ..
        } = message;
        if let Some(path) = path {
            self.media.save_copy(path, filename, mimetype);
        } else if let Some(port) = self.port(|a| &a.media) {
            self.media
                .save_file(port, room_id, event_id, filename, mimetype);
        }
    }

    pub(super) fn open_viewed_externally(&mut self) {
        match self.viewer.target() {
            Some(ViewedTarget::Message(message)) => self.open_viewed_message(message),
            Some(ViewedTarget::Picture(picture)) => {
                if let Some(port) = self.port(|a| &a.media) {
                    self.media.open_picture(port, picture);
                }
            }
            None => {}
        }
    }

    fn open_viewed_message(&mut self, message: ViewedMessage) {
        let ViewedMessage {
            kind,
            room_id,
            event_id,
            path,
            ..
        } = message;
        match (kind, path) {
            (ViewedKind::Photo, Some(path)) => self.media.open_copy(path),
            (ViewedKind::Video, Some(path)) => self.media.play_file_externally(path),
            (kind, None) => {
                let Some(port) = self.port(|a| &a.media) else {
                    return;
                };
                match kind {
                    ViewedKind::Photo => self.media.open_media(port, room_id, event_id),
                    ViewedKind::Video => self.media.play_video_externally(port, room_id, event_id),
                }
            }
        }
    }
}
