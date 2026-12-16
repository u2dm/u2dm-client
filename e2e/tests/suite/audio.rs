use u2dm_e2e::app::App;
use u2dm_e2e::demo::{AUDIO, Demo};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{MUSIC, NINA_DM, RUST};
use u2dm_e2e::lookup::row;
use u2dm_probe::command::ProbeCommand as Op;

const TRACK: &str = "demo-music-interlude";
const FIRST_VOICE_NOTE: &str = "demo-nina-voice-1";
const SECOND_VOICE_NOTE: &str = "demo-nina-voice-2";
const UNDOWNLOADABLE_VOICE_NOTE: &str = "demo-nina-voice-3-missing-download";

#[test]
fn a_slow_track_downloads_plays_and_keeps_playing_after_switching_rooms() -> Outcome {
    let app = App::launch(Demo::new().with(AUDIO, "slow"))?;
    app.select_room(MUSIC)?;
    app.op(Op::PlayAudio {
        event_id: TRACK.to_owned(),
    })?;
    app.until_timeline("the track downloading", |timeline| {
        (timeline.audio.event_id == TRACK && timeline.audio.state == "loading").then_some(())
    })?;
    let waiting = app.view()?.audio;
    assert!(waiting.is_some_and(|audio| audio.event_id == TRACK && !audio.downloaded));

    let playing = app.until_timeline("the track playing without a device", |timeline| {
        (timeline.audio.event_id == TRACK
            && timeline.audio.state == "playing"
            && timeline.audio.output == "silent")
            .then(|| timeline.audio.clone())
    })?;

    app.select_room(RUST)?;
    let elsewhere = app.until_timeline("the track playing on in another room", |timeline| {
        (timeline.audio.state == "playing" && timeline.audio.position_ms > playing.position_ms)
            .then(|| timeline.audio.clone())
    })?;
    assert_eq!(elsewhere.event_id, TRACK);
    assert_eq!(elsewhere.room_id, MUSIC);
    let now_playing = app.view()?.audio;
    assert!(now_playing.is_some_and(|audio| audio.downloaded && audio.room_id == MUSIC));
    Ok(())
}

#[test]
fn a_voice_note_advances_to_the_next_until_one_fails_to_download() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(NINA_DM)?;
    app.op(Op::PlayAudio {
        event_id: FIRST_VOICE_NOTE.to_owned(),
    })?;
    app.until_timeline("the first voice note playing", |timeline| {
        (timeline.audio.event_id == FIRST_VOICE_NOTE && timeline.audio.state == "playing")
            .then_some(())
    })?;
    app.until_timeline("the second voice note playing", |timeline| {
        (timeline.audio.event_id == SECOND_VOICE_NOTE && timeline.audio.state == "playing")
            .then_some(())
    })?;

    let failure = app.until_timeline("the third voice note failed", |timeline| {
        row(timeline, UNDOWNLOADABLE_VOICE_NOTE)
            .filter(|row| row.media_state == "failed")
            .map(|row| row.media_failure.clone())
    })?;
    assert_eq!(failure, "download");
    app.until("the failure said", |view| {
        (view.toast.kind == "media-download-failed").then_some(())
    })?;
    app.until_timeline("the player gone", |timeline| {
        (timeline.audio.state == "hidden").then_some(())
    })?;
    app.until("nothing playing", |view| view.audio.is_none().then_some(()))?;
    Ok(())
}
