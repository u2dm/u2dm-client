use u2dm_e2e::app::App;
use u2dm_e2e::demo::Demo;
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::DEVOPS;
use u2dm_probe::command::ProbeCommand as Op;

const NARROW: (u16, u16) = (900, 760);
const SIDEBAR: u16 = 340;
const ONE_SIDED_FROM: u16 = 880;
const TIMELINE: &str = "TimelineView";
const ROW: &str = "TimelineRow";
const BUBBLE: &str = "MessageBubble::bubble";
const TAIL: &str = "BubbleTail";
const AVATAR: &str = "SenderAvatar";
const YOUR_ROW: &str = "You, ";
const YOUR_AVATAR: &str = "View your profile";
const ROWS: usize = 5;
const YOUR_ROWS: usize = 2;
const SAME_PLACE: f64 = 0.5;

#[derive(Debug)]
struct Bubble {
    yours: bool,
    left: f64,
    right: f64,
    tail_on_left: bool,
}

fn resize(app: &App, (width, height): (u16, u16)) -> Outcome {
    app.op(Op::ResizeWindow {
        width: f32::from(width),
        height: f32::from(height),
    })?;
    Ok(())
}

fn same(first: f64, second: f64) -> bool {
    (first - second).abs() < SAME_PLACE
}

fn chat_column(app: &App, width: u16) -> Outcome {
    resize(app, (width + SIDEBAR, NARROW.1))?;
    app.until_inspected(&format!("a chat column {width} px wide"), |app| {
        Ok(app
            .elements(TIMELINE)?
            .iter()
            .any(|timeline| same(timeline.width, f64::from(width)))
            .then_some(()))
    })
}

fn bubbles(app: &App) -> Result<Vec<Bubble>, Failure> {
    let mut bubbles = Vec::new();
    for row in app.elements(ROW)?.iter().filter(|row| row.shown()) {
        let bubble = app
            .descendants(row, "Rectangle")?
            .into_iter()
            .find(|part| part.ids.iter().any(|id| id == BUBBLE));
        let tail = app.descendants(row, TAIL)?.into_iter().next();
        let (Some(bubble), Some(tail)) = (bubble, tail) else {
            continue;
        };
        bubbles.push(Bubble {
            yours: row
                .label
                .as_deref()
                .is_some_and(|label| label.starts_with(YOUR_ROW)),
            left: bubble.x,
            right: bubble.x + bubble.width,
            tail_on_left: tail.x < bubble.x,
        });
    }
    Ok(bubbles)
}

fn every_bubble(app: &App) -> Result<Vec<Bubble>, Failure> {
    app.until_inspected("every message of the room in its bubble", |app| {
        let bubbles = bubbles(app)?;
        Ok((bubbles.len() == ROWS).then_some(bubbles))
    })
}

fn shown_avatars(app: &App) -> Result<(Vec<Element>, Vec<Element>), Failure> {
    Ok(app
        .elements(AVATAR)?
        .into_iter()
        .filter(Element::shown)
        .partition(|avatar| avatar.label.as_deref() == Some(YOUR_AVATAR)))
}

fn yours_end_on_the_right_without_your_avatar(app: &App) -> Outcome {
    let bubbles = every_bubble(app)?;
    let (yours, theirs): (Vec<&Bubble>, Vec<&Bubble>) =
        bubbles.iter().partition(|bubble| bubble.yours);
    assert_eq!(yours.len(), YOUR_ROWS, "{bubbles:?}");
    let their_first = theirs
        .first()
        .ok_or_else(|| Failure::new("no message of someone else"))?;
    let your_first = yours
        .first()
        .ok_or_else(|| Failure::new("no message of yours"))?;
    assert!(
        theirs
            .iter()
            .all(|bubble| bubble.tail_on_left && same(bubble.left, their_first.left)),
        "{bubbles:?}"
    );
    assert!(
        yours.iter().all(|bubble| !bubble.tail_on_left
            && same(bubble.right, your_first.right)
            && bubble.left > their_first.left),
        "{bubbles:?}"
    );
    let (your_avatars, _) = shown_avatars(app)?;
    assert!(your_avatars.is_empty());
    Ok(())
}

#[test]
fn a_wide_timeline_lines_your_messages_up_on_the_left_beside_your_avatar_until_it_narrows()
-> Outcome {
    let (width, height) = NARROW;
    let app = App::launch(Demo::new().window(u32::from(width), u32::from(height)))?;
    app.select_room(DEVOPS)?;
    yours_end_on_the_right_without_your_avatar(&app)?;

    chat_column(&app, ONE_SIDED_FROM - 1)?;
    yours_end_on_the_right_without_your_avatar(&app)?;

    chat_column(&app, ONE_SIDED_FROM)?;
    let (yours, theirs) =
        app.until_inspected("your avatar beside both of your messages", |app| {
            let avatars = shown_avatars(app)?;
            Ok((avatars.0.len() == YOUR_ROWS).then_some(avatars))
        })?;
    let their_column = theirs
        .first()
        .ok_or_else(|| Failure::new("no avatar of someone else"))?;
    assert!(yours.iter().all(|avatar| same(avatar.x, their_column.x)));
    let bubbles = every_bubble(&app)?;
    let first = bubbles.first().ok_or_else(|| Failure::new("no message"))?;
    assert!(
        bubbles
            .iter()
            .all(|bubble| bubble.tail_on_left && same(bubble.left, first.left)),
        "{bubbles:?}"
    );
    app.until_timeline("every avatar of the room", |timeline| {
        timeline.rows.iter().all(|row| row.has_avatar).then_some(())
    })?;
    app.focus_composer()?;
    app.golden_of("wide", TIMELINE)?;

    resize(&app, NARROW)?;
    app.until_inspected("your avatar gone as the timeline narrowed", |app| {
        Ok(shown_avatars(app)?.0.is_empty().then_some(()))
    })?;
    yours_end_on_the_right_without_your_avatar(&app)
}
