use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, STICKERS};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::STICKER_SPAM;

const PACK_IMAGES: usize = 24;
const MISSING_STICKER: &str = "demo-sticker-missing";

#[test]
fn pack_images_trickle_in_over_a_slow_catalog_in_an_encrypted_room() -> Outcome {
    let app = App::launch(Demo::new().with(STICKERS, "trickle,slow,encrypted"))?;
    app.select_room(STICKER_SPAM)?;
    app.until("the slow catalog loading", |view| {
        view.image_packs.loading.then_some(())
    })?;

    let mut landed: Vec<usize> = Vec::new();
    let packs = app.until("every pack image", |view| {
        let ready = view.image_packs.ready_images;
        if landed.last() != Some(&ready) {
            landed.push(ready);
        }
        (!view.image_packs.loading && ready == PACK_IMAGES).then(|| view.image_packs.clone())
    })?;
    assert!(packs.room_encrypted);
    assert!(!packs.packs.is_empty());
    assert!(
        landed
            .iter()
            .any(|ready| *ready > 0 && *ready < PACK_IMAGES),
        "the images landed all at once: {landed:?}"
    );

    let timeline = app.until_timeline("every sticker settled", |timeline| {
        let stickers: Vec<_> = timeline
            .rows
            .iter()
            .filter(|row| row.message_type == "sticker")
            .collect();
        let settled = !stickers.is_empty()
            && stickers
                .iter()
                .all(|row| row.media_state == "ready" || row.media_state == "failed");
        settled.then(|| timeline.clone())
    })?;
    for sticker in timeline
        .rows
        .iter()
        .filter(|row| row.message_type == "sticker")
    {
        if sticker.event_id == MISSING_STICKER {
            assert_eq!(sticker.media_failure, "no-source");
        } else {
            assert_eq!(sticker.media_state, "ready", "{}", sticker.event_id);
        }
    }
    Ok(())
}
