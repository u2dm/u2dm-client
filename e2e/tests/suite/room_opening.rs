use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, TIMELINE};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::RUST;
use u2dm_e2e::lookup::{anchor_row, first_unread, recorded, timeline_effects};
use u2dm_e2e::scroll::Scroll;
use u2dm_probe::command::{ProbeCommand as Op, TimelineTarget};
use u2dm_probe::timeline::TimelineDump;

const MOST_PAGES_TO_THE_NEWEST: usize = 30;

fn settled_on_its_anchor(scroll: &Scroll) -> Option<Scroll> {
    let settled = !scroll.is("anchor-held")
        && !scroll.is("settling")
        && scroll.value("anchor-scrolls") >= Some(1);
    settled.then(|| scroll.clone())
}

fn read_down_to_live(app: &App, focused: &TimelineDump) -> Result<TimelineDump, Failure> {
    let mut shown = focused.clone();
    for _ in 0..MOST_PAGES_TO_THE_NEWEST {
        app.op(Op::PaginateForwards(TimelineTarget {
            room_id: Some(RUST.to_owned()),
            generation: Some(focused.generation),
        }))?;
        let before = shown.rows.len();
        shown = app.until_timeline("a page further down, or the live room", |timeline| {
            (timeline.generation != focused.generation || timeline.rows.len() > before)
                .then(|| timeline.clone())
        })?;
        if shown.generation != focused.generation {
            return Ok(shown);
        }
    }
    Err(Failure::new(format!(
        "{MOST_PAGES_TO_THE_NEWEST} pages down never reached the newest message"
    )))
}

#[test]
fn a_repeated_reset_keeps_one_divider_on_the_anchor_and_the_badge_it_first_counted() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,late-reset"))?;
    app.select_room(RUST)?;
    let counted = app.until("the unread badge", |view| {
        (view.pagination.new_messages > 0).then_some(view.pagination.new_messages)
    })?;
    app.until_journal("the repeated Reset", |records| {
        (timeline_effects(records, "Reset") >= 2).then_some(())
    })?;
    let scroll = app.until_scroll("the view held on the anchor", settled_on_its_anchor)?;

    let timeline = app.timeline()?;
    let anchor = anchor_row(&timeline);
    assert!(anchor.is_some());
    assert_eq!(first_unread(&timeline), Vec::from_iter(anchor));
    assert_eq!(
        scroll.value("anchor-index"),
        Some(i64::from(timeline.anchor_index))
    );
    let badge = app.view()?.pagination.new_messages;
    assert!(
        badge > 0 && badge <= counted,
        "{badge} after the first count of {counted}"
    );
    Ok(())
}

#[test]
fn with_every_loaded_message_unread_the_room_opens_on_its_top_row() -> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,all-unread"))?;
    app.select_room(RUST)?;
    let scroll = app.until_scroll("the view held on the top row", |scroll| {
        settled_on_its_anchor(scroll).filter(|scroll| scroll.value("anchor-index") == Some(0))
    })?;
    assert!(scroll.is("at-top"));
    let timeline = app.timeline()?;
    assert_eq!(timeline.anchor_index, 0);
    assert_eq!(first_unread(&timeline), [0]);
    Ok(())
}

#[test]
fn a_first_unread_message_beyond_the_search_opens_a_detached_window_and_reading_down_goes_live()
-> Outcome {
    let app = App::launch(Demo::new().with(TIMELINE, "deep,unread-far"))?;
    app.select_room(RUST)?;
    app.until_journal("the unread pill", |records| {
        recorded(records, "timeline-status", "LoadingUnread").then_some(())
    })?;
    let opened = app.until_timeline("the room opened again around its divider", |timeline| {
        (timeline.generation >= 2 && !timeline.rows.is_empty() && timeline.anchor_index >= 0)
            .then(|| timeline.clone())
    })?;
    let anchor = anchor_row(&opened);
    assert!(anchor.is_some());
    assert_eq!(first_unread(&opened), Vec::from_iter(anchor));
    let scroll = app.until_scroll("the view held on the divider", settled_on_its_anchor)?;
    assert!(scroll.is("detached"));
    assert_eq!(app.view()?.pagination.new_messages, 0);
    app.until_logged("the room opened again", "opening the room again")?;

    let live = read_down_to_live(&app, &opened)?;
    assert!(live.generation > opened.generation);
    assert!(live.focus_event_id.is_empty());
    app.until_scroll("the live room", |scroll| {
        (!scroll.is("detached")).then_some(())
    })?;
    Ok(())
}
