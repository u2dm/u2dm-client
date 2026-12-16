use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, NAMES};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{KAI, LINUX, VERA};
use u2dm_e2e::lookup::{plain, room, row};
use u2dm_probe::command::{ProbeCommand as Op, SuggestMentions};
use u2dm_probe::timeline::TimelineDump;
use u2dm_probe::timeline::row::TimelineRowDump;

const IMPOSTOR: &str = "@kai:impostor.example";
const OVERRIDING: &str = "@mallory:impostor.example";
const NAMELESS: &str = "@ghost:impostor.example";
const RIGHT_TO_LEFT: &str = "@noa:impostor.example";
const RIGHT_TO_LEFT_NAME: &str = "נועה בן-דוד";
const LAST_INJECTED: &str = "demo-names-nameless";
const RIGHT_TO_LEFT_OVERRIDE: char = '\u{202e}';

fn of<'a>(timeline: &'a TimelineDump, event_id: &str) -> Result<&'a TimelineRowDump, Failure> {
    row(timeline, event_id).ok_or_else(|| Failure::new(format!("no row {event_id}")))
}

fn a_kai(user_id: &str) -> String {
    format!("Kai ({user_id})")
}

#[test]
fn members_sharing_a_name_carry_their_user_ids_and_no_name_reverses_one() -> Outcome {
    let app = App::launch(Demo::new().with(NAMES, "all"))?;
    app.select_room(LINUX)?;
    let timeline = app.until_timeline("every member's message", |timeline| {
        row(timeline, LAST_INJECTED).map(|_| timeline.clone())
    })?;
    for message in &timeline.rows {
        let named = plain(&message.sender);
        match message.sender_id.as_str() {
            KAI | IMPOSTOR | OVERRIDING => {
                assert_eq!(named, a_kai(&message.sender_id), "{}", message.event_id);
            }
            NAMELESS => assert_eq!(named, NAMELESS),
            RIGHT_TO_LEFT => assert_eq!(named, RIGHT_TO_LEFT_NAME),
            _ => assert!(!named.contains('('), "{}: {named}", message.event_id),
        }
        assert!(
            !message.sender.contains(RIGHT_TO_LEFT_OVERRIDE),
            "{}",
            message.event_id
        );
    }
    let question = of(&timeline, "demo-names-question")?;
    assert_eq!(question.sender_id, VERA);
    assert_eq!(plain(&question.reply_sender), a_kai(IMPOSTOR));
    assert!(
        question
            .reactions
            .iter()
            .any(|chip| plain(&chip.reactors).contains(&a_kai(IMPOSTOR)))
    );

    app.until("the room list naming the real Kai", |view| {
        room(view, LINUX)
            .and_then(|linux| linux.last_message_sender.as_deref())
            .filter(|sender| plain(sender) == a_kai(KAI))
            .map(drop)
    })?;

    app.op(Op::SuggestMentions(SuggestMentions {
        room_id: Some(LINUX.to_owned()),
        query: "ka".to_owned(),
        ..SuggestMentions::default()
    }))?;
    let suggested = app.until("the Kais suggested", |view| {
        (!view.mentions.rows.is_empty()).then(|| view.mentions.rows.clone())
    })?;
    let kais: Vec<(&str, String)> = suggested
        .iter()
        .map(|person| (person.user_id.as_str(), plain(&person.name)))
        .collect();
    assert_eq!(
        kais,
        [
            (IMPOSTOR, a_kai(IMPOSTOR)),
            (KAI, a_kai(KAI)),
            (OVERRIDING, a_kai(OVERRIDING)),
        ]
    );
    Ok(())
}
