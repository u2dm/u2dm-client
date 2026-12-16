use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, RICHTEXT};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{ALEX, DESIGN, MATRIX_HQ, NADIA, SARAH};
use u2dm_e2e::lookup::row;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::timeline::row::TimelineRowDump;

const MESSAGE: &str = "TextMessage";
const CHAT: &str = "TimelineView";
const EMOJI_ROWS: usize = 7;
const SMALL: &str = "mxc://demo.local/demo-sticker-small";
const SHIP: &str = "mxc://demo.local/demo-sticker-ship";
const ANIMATED: &str = "mxc://demo.local/demo-sticker-anim";
const TALL: &str = "mxc://demo.local/demo-sticker-tall";
const WIDE: &str = "mxc://demo.local/demo-rust-chart";
const SPOILER_ROWS: usize = 8;
const QUOTING_A_SPOILER: &str = "demo-richtext-spoilers-reply-0";
const COVERED_ONCE: &str = "Alice Spoiler in the movie.";
const COVERED_TWICE: &str =
    "The killer is Spoiler, with Spoiler: weapon. Reviews at the review site.";
const BROWSER: &str = "demo mode: not opening a real browser";
const ROOM_ANNOUNCEMENT: &str = "demo-matrixhq-11";

fn injected(timeline: &TimelineDump, kind: &str) -> Vec<TimelineRowDump> {
    let prefix = format!("demo-richtext-{kind}-");
    timeline
        .rows
        .iter()
        .filter(|message| message.event_id.starts_with(&prefix))
        .cloned()
        .collect()
}

fn numbered<'a>(
    rows: &'a [TimelineRowDump],
    kind: &str,
    number: usize,
) -> Result<&'a TimelineRowDump, Failure> {
    let event_id = format!("demo-richtext-{kind}-{number}");
    rows.iter()
        .find(|message| message.event_id == event_id)
        .ok_or_else(|| Failure::new(format!("no row {event_id}")))
}

fn emoji_keys(message: &TimelineRowDump) -> Vec<&str> {
    message
        .body_emoji
        .iter()
        .map(|emoji| emoji.key.as_str())
        .collect()
}

fn targets(message: &TimelineRowDump) -> Vec<(&str, &str)> {
    message
        .links
        .iter()
        .map(|link| (link.target.as_str(), link.kind.as_str()))
        .collect()
}

fn message_labelled(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_labelled(label)?
        .into_iter()
        .find(|element| element.is(MESSAGE))
        .ok_or_else(|| Failure::new(format!("no message reads {label:?}")))
}

#[test]
fn custom_emoji_flow_among_the_words_and_a_body_of_emoji_alone_is_large() -> Outcome {
    let app = App::launch(Demo::new().with(RICHTEXT, "emoji").window(900, 1400))?;
    app.select_room(DESIGN)?;
    let rows = app.until_timeline("every custom emoji drawn", |timeline| {
        let rows = injected(timeline, "emoji");
        (rows.len() == EMOJI_ROWS
            && rows
                .iter()
                .all(|message| message.body_emoji.iter().all(|emoji| emoji.art == "ready")))
        .then_some(rows)
    })?;
    let alone = numbered(&rows, "emoji", 0)?;
    assert!(alone.emote_only);
    assert_eq!(emoji_keys(alone), [SMALL]);
    let four_alone = numbered(&rows, "emoji", 1)?;
    assert!(four_alone.emote_only);
    assert_eq!(emoji_keys(four_alone), [SHIP, ANIMATED, TALL, WIDE]);
    let among_words = numbered(&rows, "emoji", 2)?;
    assert!(!among_words.emote_only);
    assert_eq!(emoji_keys(among_words), [ANIMATED, WIDE]);
    let in_lists = numbered(&rows, "emoji", 5)?;
    let lines: Vec<usize> = in_lists.body_emoji.iter().map(|emoji| emoji.line).collect();
    assert_eq!(lines, [0, 1, 2, 3, 4, 6]);
    let unresolved = numbered(&rows, "emoji", 6)?;
    assert!(unresolved.body_emoji.is_empty());
    assert_eq!(
        unresolved.body,
        "missing :missing:, remote :remote: and not an emote :plain:"
    );

    app.op(Op::SetSetting {
        name: "play-animations".to_owned(),
        value: "false".to_owned(),
    })?;
    app.until("animations held on their first frame", |view| {
        (!view.settings.values.play_animations).then_some(())
    })?;
    app.focus_composer()?;
    app.golden_of("custom-emoji", CHAT)
}

#[test]
fn every_spoiler_is_a_chip_with_its_reason_until_its_message_is_revealed() -> Outcome {
    let app = App::launch(Demo::new().with(RICHTEXT, "spoilers").window(900, 1400))?;
    app.select_room(DESIGN)?;
    let timeline = app.until_timeline("the spoilers and their quote", |timeline| {
        (injected(timeline, "spoilers").len() == SPOILER_ROWS + 1).then(|| timeline.clone())
    })?;
    let rows = injected(&timeline, "spoilers");
    let bodies: Vec<&str> = (0..SPOILER_ROWS)
        .filter_map(|number| numbered(&rows, "spoilers", number).ok())
        .map(|message| message.body.as_str())
        .collect();
    assert_eq!(
        bodies,
        [
            COVERED_ONCE,
            "Alice Spoiler: health of Alice in the movie.",
            "Spoiler",
            COVERED_TWICE,
            "And the winner is Spoiler!",
            "Read Spoiler or run Spoiler.",
            "• season one: Spoiler: S1\n• season two: Spoiler: S2\n> they said Spoiler",
            "Spoiler",
        ]
    );
    for number in 0..SPOILER_ROWS {
        let message = numbered(&rows, "spoilers", number)?;
        assert_eq!(message.spoilers, "covered", "{}", message.event_id);
    }
    let with_a_link = numbered(&rows, "spoilers", 3)?;
    assert_eq!(
        targets(with_a_link),
        [("https://example.invalid/reviews", "web")]
    );
    assert!(numbered(&rows, "spoilers", 4)?.links.is_empty());
    assert!(numbered(&rows, "spoilers", 5)?.links.is_empty());
    let quoting = row(&timeline, QUOTING_A_SPOILER)
        .ok_or_else(|| Failure::new("no reply quoting a spoiler"))?;
    assert_eq!(quoting.reply_body, COVERED_ONCE);
    app.focus_composer()?;
    app.golden_of("covered", CHAT)?;

    app.activate(&message_labelled(&app, COVERED_ONCE)?)?;
    let revealed = app.until_timeline("the first message revealed", |timeline| {
        row(timeline, "demo-richtext-spoilers-0")
            .filter(|message| message.spoilers == "shown")
            .map(|_| timeline.clone())
    })?;
    assert_eq!(
        row(&revealed, "demo-richtext-spoilers-0").map(|message| message.body.as_str()),
        Some("Alice lived happily ever after in the movie.")
    );
    assert!(
        row(&revealed, "demo-richtext-spoilers-1")
            .is_some_and(|message| message.spoilers == "covered")
    );
    assert_eq!(
        row(&revealed, QUOTING_A_SPOILER).map(|message| message.reply_body.as_str()),
        Some(COVERED_ONCE)
    );

    app.activate(&message_labelled(&app, COVERED_TWICE)?)?;
    let both = app.until_timeline("both spoilers of a message revealed", |timeline| {
        row(timeline, "demo-richtext-spoilers-3")
            .filter(|message| message.spoilers == "shown")
            .map(|message| message.body.clone())
    })?;
    assert_eq!(
        both,
        "The killer is the butler, with the candlestick. Reviews at the review site."
    );
    Ok(())
}

#[test]
fn tags_naming_you_are_marked_and_a_matrix_to_user_link_opens_their_sheet() -> Outcome {
    let app = App::launch(Demo::new().with(RICHTEXT, "links,bare"))?;
    app.select_room(DESIGN)?;
    let timeline = app.until_timeline("the links and bare text", |timeline| {
        row(timeline, "demo-richtext-bare-4").map(|_| timeline.clone())
    })?;
    let naming_you: Vec<&str> = timeline
        .rows
        .iter()
        .filter(|message| message.mentions_you)
        .map(|message| message.event_id.as_str())
        .collect();
    assert_eq!(
        naming_you,
        [
            "demo-design-3",
            "demo-richtext-links-3",
            "demo-richtext-links-4",
            "demo-richtext-bare-3"
        ]
    );
    let people = [(SARAH, "person"), (ALEX, "person"), (NADIA, "person")];
    assert!(
        row(&timeline, "demo-richtext-links-3").is_some_and(|message| targets(message) == people)
    );
    assert!(
        row(&timeline, "demo-richtext-bare-3").is_some_and(|message| targets(message) == people)
    );

    app.op(Op::OpenLink {
        url: format!("https://matrix.to/#/{ALEX}"),
    })?;
    let yours = app.until("your own sheet", |view| {
        (view.user_info.open && view.user_info.user_id.as_deref() == Some(ALEX))
            .then(|| view.user_info.clone())
    })?;
    assert!(yours.is_self);
    app.op(Op::CloseUserInfo)?;
    app.until("your sheet closed", |view| {
        (!view.user_info.open).then_some(())
    })?;

    app.op(Op::OpenLink {
        url: "https://matrix.to/#/%40sarah%3Amatrix.org?via=matrix.org".to_owned(),
    })?;
    let sarahs = app.until("Sarah's sheet with her name", |view| {
        (view.user_info.user_id.as_deref() == Some(SARAH)
            && view.user_info.status.as_deref() == Some("loaded")
            && view.user_info.name.as_deref() == Some("Sarah Chen"))
        .then(|| view.user_info.clone())
    })?;
    assert!(sarahs.open);
    assert!(!sarahs.is_self);
    assert!(!app.logged(BROWSER));
    Ok(())
}

#[test]
fn a_message_to_the_whole_room_mentions_you() -> Outcome {
    let app = App::launch(Demo::new())?;
    app.select_room(MATRIX_HQ)?;
    let timeline = app.until_timeline("the announcement", |timeline| {
        row(timeline, ROOM_ANNOUNCEMENT).map(|_| timeline.clone())
    })?;
    let naming_you: Vec<&str> = timeline
        .rows
        .iter()
        .filter(|message| message.mentions_you)
        .map(|message| message.event_id.as_str())
        .collect();
    assert_eq!(naming_you, [ROOM_ANNOUNCEMENT]);
    assert!(
        row(&timeline, ROOM_ANNOUNCEMENT).is_some_and(|message| message.body.starts_with("@room "))
    );
    assert!(
        row(&timeline, "demo-matrixhq-4")
            .is_some_and(|message| message.body.starts_with(NADIA) && !message.mentions_you)
    );
    Ok(())
}
