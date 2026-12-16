use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_INFO};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::{DESIGN, NADIA, PRIYA};
use u2dm_probe::command::{ProbeCommand as Op, SuggestMentions};
use u2dm_probe::view::people::MentionsDto;

fn people(mentions: &MentionsDto) -> Vec<&str> {
    mentions
        .rows
        .iter()
        .map(|person| person.user_id.as_str())
        .collect()
}

fn suggest(app: &App, query: &str, recent: &[&str]) -> Outcome {
    app.op(Op::SuggestMentions(SuggestMentions {
        query: query.to_owned(),
        recent: recent.iter().map(|&user| user.to_owned()).collect(),
        ..SuggestMentions::default()
    }))
    .map(drop)
}

#[test]
fn suggestions_wait_for_a_slow_roster_then_put_recent_speakers_first_and_offer_the_room() -> Outcome
{
    let app = App::launch(Demo::new().with(ROOM_INFO, "slow"))?;
    app.select_room(DESIGN)?;

    suggest(&app, "pr", &[])?;
    let priya = app.until("Priya suggested once the roster loads", |view| {
        (!view.mentions.rows.is_empty()).then(|| view.mentions.clone())
    })?;
    assert_eq!(priya.room_id.as_deref(), Some(DESIGN));
    assert_eq!(people(&priya), [PRIYA]);
    assert!(!priya.offers_room);

    suggest(&app, "", &[NADIA, PRIYA])?;
    let everyone = app.until("the recent speakers first", |view| {
        (people(&view.mentions).len() > 2).then(|| view.mentions.clone())
    })?;
    assert_eq!(people(&everyone).get(..2), Some([NADIA, PRIYA].as_slice()));
    assert!(everyone.offers_room);

    suggest(&app, "ro", &[])?;
    let room = app.until("the room offered", |view| {
        view.mentions.rows.is_empty().then(|| view.mentions.clone())
    })?;
    assert!(room.offers_room);
    Ok(())
}
