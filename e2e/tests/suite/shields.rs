use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, SHIELDS};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::DESIGN;
use u2dm_e2e::lookup::{plain, row};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::timeline::TimelineDump;

const MARKED: [(&str, &str, &str, &str); 9] = [
    (
        "demo-shields-unsigned",
        "text",
        "warning",
        "unsigned-device",
    ),
    ("demo-shields-unknown", "text", "warning", "unknown-device"),
    (
        "demo-shields-changed",
        "text",
        "warning",
        "verification-violation",
    ),
    (
        "demo-shields-mismatched",
        "text",
        "warning",
        "mismatched-sender",
    ),
    ("demo-shields-clear", "text", "warning", "sent-in-clear"),
    (
        "demo-shields-backup",
        "text",
        "notice",
        "authenticity-not-guaranteed",
    ),
    ("demo-shields-photo", "image", "warning", "unsigned-device"),
    (
        "demo-shields-sticker",
        "sticker",
        "notice",
        "authenticity-not-guaranteed",
    ),
    (
        "demo-shields-own-warned",
        "text",
        "warning",
        "unsigned-device",
    ),
];

const REFUSED: [(&str, &str); 4] = [
    ("demo-shields-hidden-unsigned", "unsigned-device"),
    ("demo-shields-hidden-unknown", "unknown-device"),
    ("demo-shields-hidden-changed", "verification-violation"),
    ("demo-shields-own-hidden", "unsigned-device"),
];

const UNREADABLE: [(&str, &str); 6] = [
    ("demo-shields-hidden-unexplained", "unexplained"),
    ("demo-shields-missing-before-join", "sent-before-joining"),
    (
        "demo-shields-missing-withheld-unverified",
        "withheld-from-unverified",
    ),
    ("demo-shields-missing-withheld", "withheld-by-sender"),
    (
        "demo-shields-missing-history-no-backup",
        "history-without-backup",
    ),
    (
        "demo-shields-missing-history-unverified",
        "history-needs-verification",
    ),
];

const PROPOSAL: &str = "https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4153-invisible-crypto.md";
const STICKER: &str = "demo-shields-sticker";
const PRIYAS_REPLY: &str = "demo-shields-hidden-changed";
const YOUR_REFUSED_SEND: &str = "demo-shields-own-hidden";

fn every_post_in(timeline: &TimelineDump) -> bool {
    MARKED
        .iter()
        .map(|(event_id, ..)| event_id)
        .chain(REFUSED.iter().map(|(event_id, _)| event_id))
        .chain(UNREADABLE.iter().map(|(event_id, _)| event_id))
        .all(|event_id| row(timeline, event_id).is_some())
}

fn pictured(timeline: &TimelineDump) -> bool {
    row(timeline, STICKER).is_some_and(|sticker| sticker.media_state == "ready")
        && timeline
            .rows
            .iter()
            .skip_while(|post| post.event_id != STICKER)
            .all(|post| post.has_avatar)
}

fn revealed(timeline: &TimelineDump) -> bool {
    [PRIYAS_REPLY, YOUR_REFUSED_SEND]
        .iter()
        .all(|event_id| row(timeline, event_id).is_some_and(|shown| shown.message_type == "text"))
        && row(timeline, PRIYAS_REPLY).is_some_and(|reply| !reply.reply_body.is_empty())
}

fn marks_read_their_shields(timeline: &TimelineDump) {
    for (event_id, kind, shield, reason) in MARKED {
        let marked = row(timeline, event_id);
        assert_eq!(
            marked.map(|marked| (
                marked.message_type.as_str(),
                marked.shield.as_str(),
                marked.shield_reason.as_str()
            )),
            Some((kind, shield, reason)),
            "{event_id}"
        );
    }
}

fn refusals_cite_the_proposal(timeline: &TimelineDump) {
    for (event_id, cause) in REFUSED {
        let refused = row(timeline, event_id);
        assert_eq!(
            refused.map(|refused| (
                refused.message_type.as_str(),
                refused.shield.as_str(),
                refused.decryption_failure.as_str()
            )),
            Some(("utd", "none", cause)),
            "{event_id}"
        );
        let links: Vec<(&str, &str)> = refused
            .iter()
            .flat_map(|refused| refused.links.iter())
            .map(|link| (link.label.as_str(), link.url.as_str()))
            .collect();
        assert_eq!(links, [("MSC4153", PROPOSAL)], "{event_id}");
    }
}

fn missing_keys_read_their_cause(timeline: &TimelineDump) {
    for (event_id, cause) in UNREADABLE {
        let unreadable = row(timeline, event_id);
        assert_eq!(
            unreadable.map(|unreadable| (
                unreadable.message_type.as_str(),
                unreadable.decryption_failure.as_str(),
                unreadable.links.len()
            )),
            Some(("utd", cause, 0)),
            "{event_id}"
        );
    }
}

fn shown_messages_carry_their_warning(timeline: &TimelineDump) {
    let reply = row(timeline, PRIYAS_REPLY);
    assert_eq!(
        reply.map(|reply| (
            reply.body.as_str(),
            reply.shield.as_str(),
            reply.shield_reason.as_str(),
            reply.reply_event_id.as_str(),
            reply.reply_body.as_str()
        )),
        Some((
            "love it, the second screen finally breathes",
            "warning",
            "verification-violation",
            "demo-design-1",
            "v3 of the onboarding flow is up, be gentle"
        ))
    );
    assert_eq!(
        reply.map(|reply| plain(&reply.reply_sender)),
        Some("Nadia".to_owned())
    );
    let yours = row(timeline, YOUR_REFUSED_SEND);
    assert_eq!(
        yours.map(|yours| (
            yours.body.as_str(),
            yours.is_own,
            yours.shield.as_str(),
            yours.shield_reason.as_str()
        )),
        Some((
            "can someone approve my tablet? it still says unverified",
            true,
            "warning",
            "unsigned-device"
        ))
    );
    for (event_id, cause) in REFUSED.iter().take(2) {
        assert_eq!(
            row(timeline, event_id).map(|still| (
                still.message_type.as_str(),
                still.decryption_failure.as_str()
            )),
            Some(("utd", *cause)),
            "{event_id}"
        );
    }
}

#[test]
fn every_shield_refusal_and_missing_key_reads_as_its_cause_and_show_message_reveals_one() -> Outcome
{
    let app = App::launch(Demo::new().with(SHIELDS, "all").window(900, 1400))?;
    app.select_room(DESIGN)?;
    let posted = app.until_timeline(
        "every shields post, the sticker and the avatars on screen landed",
        |timeline| (every_post_in(timeline) && pictured(timeline)).then(|| timeline.clone()),
    )?;
    marks_read_their_shields(&posted);
    refusals_cite_the_proposal(&posted);
    missing_keys_read_their_cause(&posted);
    app.focus_composer()?;
    app.golden_of("refused", "TimelineView")?;

    app.op(Op::ShowRefused {
        event_id: PRIYAS_REPLY.to_owned(),
    })?;
    app.op(Op::ShowRefused {
        event_id: YOUR_REFUSED_SEND.to_owned(),
    })?;
    let shown = app.until_timeline("the two messages shown", |timeline| {
        revealed(timeline).then(|| timeline.clone())
    })?;
    shown_messages_carry_their_warning(&shown);
    Ok(())
}
