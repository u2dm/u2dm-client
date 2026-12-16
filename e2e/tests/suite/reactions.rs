use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, REACTIONS, TIMELINE};
use u2dm_e2e::failure::Outcome;
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{row, timeline_effects};

const NEWEST_REACTED: &str = "demo-rust-25-copy5";
const CROWD_SIZE: i32 = 40;

#[test]
fn late_chips_reach_the_newest_message_with_an_overflow_run_and_a_crowd() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(TIMELINE, "deep")
            .with(REACTIONS, "late,overflow,crowd"),
    )?;
    app.select_room(RUST)?;
    let opened = app.until_timeline("the opening rows", |timeline| {
        row(timeline, NEWEST_REACTED).cloned()
    })?;
    assert!(opened.reactions.is_empty());

    let chips = app.until_timeline("the newest message's chips", |timeline| {
        row(timeline, NEWEST_REACTED)
            .filter(|row| !row.reactions.is_empty())
            .map(|row| row.reactions.clone())
    })?;
    let crowd = chips.first();
    assert!(crowd.is_some_and(|chip| chip.count == CROWD_SIZE && chip.hidden_reactors > 0));
    assert_eq!(chips.iter().filter(|chip| chip.overflow).count(), 1);
    assert!(
        chips
            .last()
            .is_some_and(|chip| chip.overflow && chip.count > 0)
    );

    let reacted = app
        .timeline()?
        .rows
        .iter()
        .filter(|row| !row.reactions.is_empty())
        .count();
    assert!(timeline_effects(&app.journal()?, "Set") >= reacted);
    Ok(())
}
