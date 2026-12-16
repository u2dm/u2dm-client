use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, TIMELINE};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::SARAH_DM;
use u2dm_e2e::lookup::row;
use u2dm_probe::command::ProbeCommand as Op;

const FAILING_PHOTOS: [(&str, &str); 7] = [
    ("demo-sarah-pano-missing-large-copy5", "too-large"),
    ("demo-sarah-thumb-missing-copy5", "no-source"),
    ("demo-sarah-view-missing-download-copy5", "download"),
    (
        "demo-sarah-camera-undecodable-oversized-copy5",
        "too-large-to-display",
    ),
    (
        "demo-sarah-poster-undecodable-drawing-copy5",
        "too-large-to-display",
    ),
    (
        "demo-sarah-hdr-undecodable-format-copy5",
        "unsupported-format",
    ),
    ("demo-sarah-receipt-undecodable-truncated-copy5", "damaged"),
];

#[test]
fn each_fetch_and_decode_failure_shows_as_its_own_reason_on_one_timeline() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep"))?;
    app.select_room(SARAH_DM)?;
    app.until_timeline("the opening rows", |timeline| {
        (!timeline.rows.is_empty()).then_some(())
    })?;
    for (event_id, _) in FAILING_PHOTOS {
        app.op(Op::LoadMedia {
            event_id: event_id.to_owned(),
        })?;
    }
    let reasons = app.until_timeline("every failing photo failed", |timeline| {
        FAILING_PHOTOS
            .iter()
            .map(|(event_id, _)| {
                row(timeline, event_id)
                    .filter(|row| row.media_state == "failed")
                    .map(|row| row.media_failure.clone())
            })
            .collect::<Option<Vec<String>>>()
    })?;
    let expected: Vec<&str> = FAILING_PHOTOS.iter().map(|(_, reason)| *reason).collect();
    assert_eq!(reasons, expected);
    Ok(())
}
