use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{DemoAuthed, unavailable_if};
use crate::adapters::demo::saved_profiles;
use crate::adapters::demo::uploads::{UploadedAs, upload};
use crate::domain::media::PickedAttachment;
use crate::domain::profile_book::{DefaultProfile, ProfileBook, ProfileWrite};
use crate::domain::room::RoomId;
use crate::error::Result;
use crate::ports::matrix::ProfilePort;

#[async_trait]
impl ProfilePort for DemoAuthed {
    async fn follow_profiles(&self, book_tx: mpsc::Sender<ProfileBook>) -> Result<()> {
        let mut book = self.saved_profiles.subscribe();
        loop {
            let now = book.borrow_and_update().clone();
            if book_tx.send(now).await.is_err() || book.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn follow_room_profiles(
        &self,
        room_id: &RoomId,
        book_tx: mpsc::Sender<ProfileBook>,
    ) -> Result<()> {
        let mut books = self.room_profiles.subscribe();
        let mut sent = None;
        loop {
            let now = books
                .borrow_and_update()
                .get(room_id.as_ref())
                .cloned()
                .unwrap_or_default();
            if sent.as_ref() != Some(&now) {
                if book_tx.send(now.clone()).await.is_err() {
                    return Ok(());
                }
                sent = Some(now);
            }
            if books.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn room_profiles(&self, room_id: &RoomId) -> Result<ProfileBook> {
        Ok(self.room_profiles.book(room_id.as_ref()))
    }

    async fn set_room_default(&self, room_id: &RoomId, default: &DefaultProfile) -> Result<()> {
        unavailable_if(saved_profiles::writes_fail(), "choosing a room's profile")?;
        tracing::info!(%room_id, ?default, "demo: a room's default profile is written");
        self.room_profiles
            .echo_default(room_id.to_string(), default.clone());
        Ok(())
    }

    async fn save_profile(&self, write: &ProfileWrite) -> Result<()> {
        unavailable_if(saved_profiles::writes_fail(), "saving a profile")?;
        tracing::info!(
            id = %write.id,
            triggers = write.triggers.len(),
            by_default = write.by_default,
            "demo: a saved profile is written"
        );
        let write = write.clone();
        self.saved_profiles
            .echo(move |book| write.applied_to(book));
        Ok(())
    }

    async fn remove_profile(&self, id: &str) -> Result<()> {
        unavailable_if(saved_profiles::writes_fail(), "removing a profile")?;
        tracing::info!(%id, "demo: a saved profile is removed");
        let id = id.to_owned();
        self.saved_profiles
            .echo(move |book| without_profile(book, &id));
        Ok(())
    }

    async fn upload_avatar(&self, picked: &PickedAttachment) -> Result<String> {
        let mxc = upload(UploadedAs::Profile, picked.path.clone());
        tracing::info!(%mxc, "demo: a profile image is uploaded");
        Ok(mxc)
    }

    async fn fetch_avatars(&self, mxcs: &[String]) -> usize {
        mxcs.len()
    }
}

fn without_profile(book: &mut ProfileBook, id: &str) {
    book.profiles.retain(|profile| profile.id != id);
    if book.default.is(id) {
        book.default = DefaultProfile::Inherit;
    }
}
