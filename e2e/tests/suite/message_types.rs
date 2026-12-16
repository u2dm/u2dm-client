use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, MSGTYPES};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{plain, row};
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::timeline::row::TimelineRowDump;

const APPENDED: usize = 20;
const LAST_APPENDED: &str = "demo-msgtypes-unknown-1";
const BIG_BEN_MAP: &str =
    "https://www.openstreetmap.org/?mlat=51.5007&mlon=-0.1246#map=16/51.5007/-0.1246";

fn of<'a>(timeline: &'a TimelineDump, event_id: &str) -> Result<&'a TimelineRowDump, Failure> {
    row(timeline, event_id).ok_or_else(|| Failure::new(format!("no row {event_id}")))
}

fn group<'a>(timeline: &'a TimelineDump, kind: &str) -> Vec<&'a TimelineRowDump> {
    let prefix = format!("demo-msgtypes-{kind}-");
    timeline
        .rows
        .iter()
        .filter(|message| message.event_id.starts_with(&prefix))
        .collect()
}

fn notices_read_as_notices(timeline: &TimelineDump) -> Outcome {
    for notice in group(timeline, "notice") {
        assert_eq!(notice.message_type, "notice", "{}", notice.event_id);
    }
    assert_eq!(
        of(timeline, "demo-msgtypes-notice-0")?.body,
        "Build #4521 passed on main in 3 min 12 s"
    );
    Ok(())
}

fn emotes_lead_with_their_sender(timeline: &TimelineDump) -> Outcome {
    for emote in group(timeline, "emote") {
        assert_eq!(emote.message_type, "emote", "{}", emote.event_id);
        let lead = format!("* {} ", plain(&emote.sender));
        assert!(plain(&emote.body).starts_with(&lead), "{}", emote.body);
    }
    assert_eq!(
        plain(&of(timeline, "demo-msgtypes-emote-0")?.body),
        "* Sarah Chen waves at everyone"
    );
    assert_eq!(
        plain(&of(timeline, "demo-msgtypes-emote-own")?.body),
        "* You is heading out, back in an hour"
    );
    Ok(())
}

fn files_keep_their_captions(timeline: &TimelineDump) -> Outcome {
    let report = of(timeline, "demo-msgtypes-file-0")?;
    assert_eq!(report.message_type, "file");
    assert_eq!(report.filename, "q3-report.pdf");
    assert_eq!(report.body, "Numbers for the Thursday review");
    assert_eq!(report.preview_body, "q3-report.pdf");
    assert_eq!(report.mimetype, "application/pdf");
    let uncaptioned = of(timeline, "demo-msgtypes-file-2")?;
    assert_eq!(uncaptioned.filename, "archive.tar.zst");
    assert_eq!(uncaptioned.body, "");
    Ok(())
}

fn earthly_locations_link_to_the_map(timeline: &TimelineDump) -> Outcome {
    let big_ben = of(timeline, "demo-msgtypes-location-0")?;
    assert_eq!(big_ben.message_type, "location");
    assert_eq!(big_ben.body, "Big Ben, London, UK");
    assert_eq!(big_ben.map_link, BIG_BEN_MAP);
    let on_mars = of(timeline, "demo-msgtypes-location-2")?;
    assert_eq!(on_mars.body, "Gale crater, Mars");
    assert_eq!(on_mars.map_link, "");
    assert!(
        group(timeline, "location")
            .iter()
            .filter(|location| location.event_id != on_mars.event_id)
            .all(|location| location
                .map_link
                .starts_with("https://www.openstreetmap.org/"))
    );
    Ok(())
}

fn unknown_types_keep_their_fallback(timeline: &TimelineDump) -> Outcome {
    let confetti = of(timeline, "demo-msgtypes-unknown-0")?;
    assert_eq!(confetti.message_type, "unsupported");
    assert_eq!(confetti.unsupported_kind, "nic.custom.confetti");
    assert_eq!(confetti.body, "sends confetti 🎉");
    let bodiless = of(timeline, "demo-msgtypes-unknown-1")?;
    assert_eq!(bodiless.unsupported_kind, "org.example.unknown");
    assert_eq!(bodiless.body, "");
    Ok(())
}

#[test]
fn notices_emotes_files_locations_and_unknown_types_each_read_as_their_kind() -> Outcome {
    let app = App::launch(Demo::new().with(MSGTYPES, "all").window(900, 1400))?;
    app.select_room(RUST)?;
    let timeline = app.until_timeline("every message type appended", |timeline| {
        row(timeline, LAST_APPENDED).map(|_| timeline.clone())
    })?;
    let appended: usize = ["notice", "emote", "file", "location", "unknown"]
        .iter()
        .map(|kind| group(&timeline, kind).len())
        .sum();
    assert_eq!(appended, APPENDED);
    notices_read_as_notices(&timeline)?;
    emotes_lead_with_their_sender(&timeline)?;
    files_keep_their_captions(&timeline)?;
    earthly_locations_link_to_the_map(&timeline)?;
    unknown_types_keep_their_fallback(&timeline)?;

    app.focus_composer()?;
    app.golden_of("every-type", "TimelineView")
}
