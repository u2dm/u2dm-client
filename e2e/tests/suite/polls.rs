use serde_json::json;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, POLLS, TIMELINE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    BOOK, DEVOPS, KAI, MARCUS, SARAH, TRIP, demo_data_with, word_longer_than_a_line,
};
use u2dm_e2e::lookup::{room, row, timeline_effects};
use u2dm_probe::command::{EditPoll, ProbeCommand as Op};
use u2dm_probe::timeline::row::TimelineRowDump;

const POLLS_IN_THE_DEEP_TRIP: usize = 12;
const POLLS_IN_THE_BOOK_CLUB: usize = 3;
const TRAIN_POLL: &str = "demo-trip-poll-copy5";
const SNACKS_POLL: &str = "demo-trip-snacks-copy5";
const VENUE_POLL: &str = "demo-book-venue";
const VENUE_QUESTION: &str = "where do we meet next month";
const VENUE_ANSWERS: [&str; 3] = [
    "the café again",
    "the library basement",
    "the park, weather permitting",
];
const VIEW_VOTES: &str = "View votes";
const VOTES_LIST: &str = "PollVoters";
const TEXT: &str = "Text";

fn mine(poll: &TimelineRowDump) -> Vec<&str> {
    poll.poll_answers
        .iter()
        .filter(|answer| answer.mine)
        .map(|answer| answer.id.as_str())
        .collect()
}

fn every_late_tally(app: &App, polls: usize) -> Result<(), Failure> {
    app.until_journal("every poll's late tally", |records| {
        (timeline_effects(records, "Set") >= polls).then_some(())
    })
}

#[test]
fn tallies_arrive_as_sets_while_members_keep_voting_in_the_newest_poll() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep").with(POLLS, "late,live"))?;
    app.select_room(TRIP)?;
    let opened = app.until_timeline("the opening rows", |timeline| {
        row(timeline, SNACKS_POLL).cloned()
    })?;
    assert_eq!(opened.poll_voters, 0);

    every_late_tally(&app, POLLS_IN_THE_DEEP_TRIP)?;
    let tallied = app.until_timeline("the newest poll's tally", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| poll.poll_voters > 0)
            .map(|poll| poll.poll_voters)
    })?;
    app.until_timeline("another member voting", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| poll.poll_voters > tallied)
            .map(drop)
    })?;
    Ok(())
}

#[test]
fn an_own_vote_and_a_multiple_choice_change_land_then_the_own_poll_ends() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep").with(POLLS, "late"))?;
    app.select_room(TRIP)?;
    every_late_tally(&app, POLLS_IN_THE_DEEP_TRIP)?;
    let snacks = app.until_timeline("the own poll's own votes", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| !mine(poll).is_empty())
            .cloned()
    })?;
    assert_eq!(mine(&snacks), ["trail-mix", "cheese"]);

    app.op(Op::VotePoll {
        event_id: TRAIN_POLL.to_owned(),
        answer_id: "train".to_owned(),
    })?;
    let voted = app.until_timeline("your vote for the train", |timeline| {
        row(timeline, TRAIN_POLL)
            .filter(|poll| mine(poll) == ["train"])
            .cloned()
    })?;
    assert_eq!(voted.poll_phase, "open");

    app.op(Op::VotePoll {
        event_id: SNACKS_POLL.to_owned(),
        answer_id: "pierogi".to_owned(),
    })?;
    app.until_timeline("pierogi added to your choices", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| mine(poll) == ["trail-mix", "cheese", "pierogi"])
            .map(drop)
    })?;

    app.op(Op::EndPoll {
        event_id: SNACKS_POLL.to_owned(),
    })?;
    let ended = app.until_timeline("your poll ended", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| poll.poll_phase == "ended")
            .cloned()
    })?;
    assert!(!ended.poll_editable);
    assert!(ended.poll_answers.iter().all(|answer| !answer.votable));
    Ok(())
}

#[test]
fn the_newest_open_poll_ends_when_its_creator_ends_it() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep").with(POLLS, "ended"))?;
    app.select_room(TRIP)?;
    let opened = app.until_timeline("the opening rows", |timeline| {
        row(timeline, SNACKS_POLL).cloned()
    })?;
    assert_eq!(opened.poll_phase, "open");
    app.until_timeline("the newest poll ended", |timeline| {
        row(timeline, SNACKS_POLL)
            .filter(|poll| poll.poll_phase == "ended")
            .map(drop)
    })?;
    let older = app.timeline()?;
    assert!(row(&older, TRAIN_POLL).is_some_and(|poll| poll.poll_phase == "open"));
    Ok(())
}

#[test]
fn an_unanswered_own_poll_edit_keeps_two_answers_then_the_room_bars_voting() -> Outcome {
    let app = App::launch(Demo::new().with(POLLS, "late,revoked"))?;
    app.select_room(BOOK)?;
    every_late_tally(&app, POLLS_IN_THE_BOOK_CLUB)?;
    let before = app.until_timeline("the venue poll", |timeline| {
        row(timeline, VENUE_POLL)
            .filter(|poll| poll.poll_editable)
            .cloned()
    })?;
    let kept: Vec<String> = before
        .poll_answers
        .iter()
        .take(2)
        .map(|answer| answer.id.clone())
        .collect();

    app.op(Op::EditPoll(EditPoll {
        event_id: VENUE_POLL.to_owned(),
        question: VENUE_QUESTION.to_owned(),
        answers: VENUE_ANSWERS.map(str::to_owned).to_vec(),
        multiple: true,
        ..EditPoll::default()
    }))?;
    let edited = app.until_timeline("the edited venue poll", |timeline| {
        row(timeline, VENUE_POLL)
            .filter(|poll| poll.body == VENUE_QUESTION)
            .cloned()
    })?;
    let labels: Vec<&str> = edited
        .poll_answers
        .iter()
        .map(|answer| answer.label.as_str())
        .collect();
    assert_eq!(labels, VENUE_ANSWERS);
    let ids: Vec<&str> = edited
        .poll_answers
        .iter()
        .map(|answer| answer.id.as_str())
        .collect();
    let first_two: Vec<&str> = ids.iter().take(2).copied().collect();
    assert_eq!(first_two, kept);
    assert!(
        ids.get(2)
            .is_some_and(|new| !kept.iter().any(|id| id == new))
    );
    assert_eq!(edited.poll_choices, 3);

    app.until_timeline("voting barred in the room", |timeline| {
        let permissions = &timeline.poll_permissions;
        (!permissions.vote && !permissions.end && !permissions.start).then_some(())
    })?;
    app.until("voting barred in the room list", |view| {
        room(view, BOOK)
            .filter(|book| {
                let permissions = &book.poll_permissions;
                !permissions.vote && !permissions.end && !permissions.start
            })
            .map(drop)
    })?;
    Ok(())
}

#[test]
fn a_long_answer_and_a_long_voter_wrap_in_the_votes_list_beside_every_count() -> Outcome {
    let word = word_longer_than_a_line();
    let poll = json!({
        "id": "poll",
        "sender": KAI,
        "name": "Kai",
        "body": "Which one?",
        "poll": {
            "max": 1,
            "answers": [
                { "id": "long", "text": word, "voters": [SARAH, MARCUS] },
                { "id": "short", "text": "no", "voters": [format!("@{word}:matrix.org")] },
            ],
        },
    });
    let app = App::launch(Demo::new().fixture(demo_data_with(DEVOPS, &[poll])?))?;
    app.select_room(DEVOPS)?;
    app.click(VIEW_VOTES)?;
    app.until_shown(VOTES_LIST)?;

    let list = app.element(VOTES_LIST)?;
    let past = app.reaching_past(&list, &[TEXT])?;
    assert!(past.is_empty(), "{past:#?}");
    let texts = app.descendants(&list, TEXT)?;
    for count in ["2", "1"] {
        assert!(
            texts
                .iter()
                .filter(|text| text.shown())
                .any(|text| text.label.as_deref() == Some(count)),
            "no count {count}: {texts:#?}"
        );
    }
    Ok(())
}
