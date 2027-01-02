use serde_json::{Value, json};
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, OUTSIDERS};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    ALEX, CATS, KAI, LEO, MUSIC, RUST, SPACE_SOCIAL, demo_data_ranking, word_longer_than_a_line,
};
use u2dm_e2e::key::{DOWN, END, ENTER, ESCAPE, F6, LEFT, RIGHT, SHIFT, TAB, UP};
use u2dm_e2e::lookup::plain;
use u2dm_e2e::room_form::{
    BACK, CANCEL, CARD, FORM, PANE, SHEET_WINDOW, WIDE_ENOUGH_FOR_THE_PANE, back, edit, form_where,
    open_form, open_info, open_space_form, past_a_harmless_command, press, refused, show_page,
    show_pane, shown_buttons, tab_to, take_the_pointer_away, until_button, until_closed,
    until_page,
};
use u2dm_e2e::sidebar::guards_presses;
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::people::UserInfoDto;
use u2dm_probe::view::rooms::sheets::{OutsiderDto, OutsiderListDto, OutsidersDto};

const MIKA: &str = "@mika:example.org";
const TOVE: &str = "@tove:matrix.org";
const RUNE: &str = "@rune:example.org";
const VICTOR: &str = "@victor:matrix.org";
const ROLF: &str = "@rolf:example.org";
const KIBBLE: &str = "@cheap-kibble:spam.example";
const SOMEONE_NEW: &str = "@visitor-7:demo.local";

const BANNED: &str = "banned";
const REQUESTS: &str = "requests";
const DECIDED: &str = "demo: decided about someone outside the room";
const VIEW_REQUESTS: &str = "View join requests";
const NO_REQUESTS: &str = "No join requests";
const SHOW_THE_REST: &str = "Show 39 more join requests";
const SEARCH_MEMBERS: &str = "Search members";
const SEARCH_BANNED: &str = "Search banned people";
const NOBODY_BANNED: &str = "No banned people";
const NO_MATCH: &str = "No banned person matches your search.";
const UNBANNING_IS_NOT_YOURS: &str = "You do not have permission to unban people";
const PROFILE: &str = "SheetCard";
const PERSON: &str = "OutsiderRow";

fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

fn accept(name: &str) -> String {
    format!("Accept the request of {}", isolated(name))
}

fn decline(name: &str) -> String {
    format!("Decline the request of {}", isolated(name))
}

fn unban(name: &str) -> String {
    format!("Unban {}", isolated(name))
}

fn person(name: &str, user_id: &str) -> String {
    format!("{}, {user_id}", isolated(name))
}

fn launch(window: (u32, u32), flags: &str) -> Result<App, Failure> {
    App::launch(demo(window, flags))
}

fn demo(window: (u32, u32), flags: &str) -> Demo {
    let demo = Demo::new().window(window.0, window.1);
    if flags.is_empty() {
        demo
    } else {
        demo.with(OUTSIDERS, flags)
    }
}

fn launch_ranking(room_id: &str, roles: &Value, permissions: &Value) -> Result<App, Failure> {
    App::launch(demo(SHEET_WINDOW, "").fixture(demo_data_ranking(room_id, roles, permissions)?))
}

fn names(list: &OutsiderListDto) -> Vec<String> {
    list.rows.iter().map(|row| plain(&row.name)).collect()
}

fn row<'a>(list: &'a OutsiderListDto, user_id: &str) -> Result<&'a OutsiderDto, Failure> {
    list.rows
        .iter()
        .find(|row| row.user_id == user_id)
        .ok_or_else(|| Failure::new(format!("{user_id} is not listed")))
}

fn outsiders_where(
    app: &App,
    what: &str,
    mut holds: impl FnMut(&OutsidersDto) -> bool,
) -> Result<OutsidersDto, Failure> {
    app.until(what, |view| {
        Some(view.outsiders.clone()).filter(|outsiders| holds(outsiders))
    })
}

fn until_asking(app: &App, wanted: &[&str]) -> Result<OutsidersDto, Failure> {
    outsiders_where(app, &format!("{wanted:?} asking"), |outsiders| {
        outsiders.room.status == "ready" && names(&outsiders.room) == wanted
    })
}

fn until_banned(app: &App, wanted: &[&str]) -> Result<OutsidersDto, Failure> {
    outsiders_where(app, &format!("{wanted:?} banned"), |outsiders| {
        outsiders.banned.status == "ready" && names(&outsiders.banned) == wanted
    })
}

fn open_banned(app: &App, room_id: &str) -> Result<OutsidersDto, Failure> {
    open_form(app, room_id)?;
    show_page(app, BANNED)?;
    outsiders_where(app, "the banned people", |outsiders| {
        outsiders.banned.status == "ready"
    })
}

fn banned_row_reads(app: &App, words: &str) -> Outcome {
    app.key(ESCAPE)?;
    until_page(app, FORM)?;
    ringed(app, words)
}

fn until_presses_are_taken(app: &App) -> Outcome {
    app.until_inspected("the list taking presses", |app| {
        Ok((!guards_presses(app)?).then_some(()))
    })
}

fn decide(app: &App, button: &str) -> Outcome {
    until_button(app, button)?;
    until_presses_are_taken(app)?;
    press(app, button)
}

fn until_sheet(app: &App, user_id: &str) -> Result<UserInfoDto, Failure> {
    app.until(&format!("{user_id}'s profile"), |view| {
        let sheet = &view.user_info;
        (sheet.status.as_deref() == Some("loaded") && sheet.user_id.as_deref() == Some(user_id))
            .then(|| sheet.clone())
    })
}

fn close_sheet(app: &App) -> Outcome {
    app.key(ESCAPE)?;
    app.until("the profile closed", |view| {
        (!view.user_info.open).then_some(())
    })?;
    app.until_inspected("no profile on screen", |app| {
        Ok(app.elements(PROFILE)?.is_empty().then_some(()))
    })
}

fn until_toast(app: &App, kind: &str) -> Result<ViewDto, Failure> {
    app.until(&format!("the {kind} toast"), |view| {
        (view.toast.kind == kind).then(|| view.clone())
    })
}

fn rows_on_screen(app: &App) -> Result<Vec<Element>, Failure> {
    Ok(app
        .elements(PERSON)?
        .into_iter()
        .filter(Element::shown)
        .collect())
}

fn asks(app: &App, room_id: &str, user_id: &str, reason: Option<&str>) -> Outcome {
    app.op(Op::PersonAsks {
        room_id: room_id.to_owned(),
        user_id: user_id.to_owned(),
        reason: reason.map(str::to_owned),
    })
    .map(drop)
}

fn withdraws(app: &App, room_id: &str, user_id: &str) -> Outcome {
    app.op(Op::PersonWithdraws {
        room_id: room_id.to_owned(),
        user_id: user_id.to_owned(),
    })
    .map(drop)
}

#[test]
fn requests_come_above_the_members_and_accepting_one_invites_them() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    let listed = until_asking(&app, &["Mika", "Tove"])?;
    let mika = row(&listed.room, MIKA)?;
    assert_eq!(mika.offers, ["accept", "decline"]);
    assert!(
        mika.reason
            .as_deref()
            .is_some_and(|reason| reason.starts_with("Leo mentioned"))
    );
    assert_eq!(row(&listed.room, TOVE)?.reason, None);
    until_button(&app, &accept("Mika"))?;
    app.golden_of("requests", CARD)?;

    decide(&app, &accept("Mika"))?;
    outsiders_where(&app, "the answer on its way", |outsiders| {
        row(&outsiders.room, MIKA).is_ok_and(|row| row.pending == "accept")
    })?;
    until_asking(&app, &["Tove"])?;
    app.set_text(SEARCH_MEMBERS, "mika")?;
    app.until("the invited person among the members", |view| {
        let mut rows = view.room_info.rows.iter();
        rows.any(|row| row.invited && row.user_id.as_deref() == Some(MIKA))
            .then_some(())
    })?;
    assert_eq!(app.logged_times(DECIDED), 1);
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn declining_the_last_request_takes_the_section_away() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    decide(&app, &decline("Tove"))?;
    until_asking(&app, &["Mika"])?;
    app.double_click(&until_button(&app, &decline("Mika"))?)?;
    until_asking(&app, &[])?;
    app.until_inspected("no join requests on screen", |app| {
        Ok(rows_on_screen(app)?.is_empty().then_some(()))
    })?;
    assert_eq!(app.logged_times(DECIDED), 2);
    let view = app.view()?;
    assert!(
        view.room_info
            .rows
            .iter()
            .all(|row| ![Some(MIKA), Some(TOVE)].contains(&row.user_id.as_deref()))
    );
    Ok(())
}

#[test]
fn an_answer_is_given_once_and_stays_busy_until_the_list_shows_it() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_info(&app, MUSIC)?;
    decide(&app, &accept("Mika"))?;
    app.until_logged("the answer accepted", DECIDED)?;
    outsiders_where(&app, "the row still busy", |outsiders| {
        row(&outsiders.room, MIKA).is_ok_and(|row| row.pending == "accept")
    })?;
    app.golden_of("answering", CARD)?;
    for button in [accept("Mika"), decline("Mika")] {
        let button = until_button(&app, &button)?;
        assert!(!button.enabled);
        app.click_element(&button)?;
    }
    past_a_harmless_command(&app)?;
    assert!(!app.view()?.user_info.open);
    app.op(Op::DeclineJoinRequest {
        room_id: None,
        user_id: MIKA.to_owned(),
    })?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.logged_times(DECIDED), 1);

    decide(&app, &decline("Tove"))?;
    outsiders_where(&app, "both answered", |outsiders| {
        row(&outsiders.room, TOVE).is_ok_and(|row| row.pending == "decline")
    })?;
    Ok(())
}

#[test]
fn rows_that_moved_up_take_no_press_at_once() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    let button = until_button(&app, &accept("Tove"))?;
    until_presses_are_taken(&app)?;
    withdraws(&app, MUSIC, MIKA)?;
    until_asking(&app, &["Tove"])?;
    app.click_element(&button)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("AcceptJoinRequest"), 0);
    decide(&app, &accept("Tove"))?;
    until_asking(&app, &[])?;
    assert_eq!(app.handled_times("AcceptJoinRequest"), 1);
    Ok(())
}

#[test]
fn a_refused_answer_is_told_above_the_requests() -> Outcome {
    for (flags, kind, words) in [
        (
            "accept-fails",
            "accept-request-failed",
            "Could not accept the request of \u{2068}Tove\u{2069}",
        ),
        (
            "accept-blocked",
            "invite-blocked",
            "\u{2068}Tove\u{2069} does not accept invites",
        ),
    ] {
        let app = launch(SHEET_WINDOW, flags)?;
        open_info(&app, MUSIC)?;
        decide(&app, &accept("Tove"))?;
        let told = outsiders_where(&app, kind, |outsiders| outsiders.room_error.kind == kind)?;
        assert_eq!(plain(&told.room_error.detail), "Tove");
        assert_eq!(row(&told.room, TOVE)?.pending, "none");
        app.until_labelled(words)?;
        if flags == "accept-fails" {
            take_the_pointer_away(&app)?;
            app.golden_of("refused", CARD)?;
        }
        decide(&app, &decline("Tove"))?;
        let gone = until_asking(&app, &["Mika"])?;
        assert_eq!(gone.room_error.kind, "none");
        assert_eq!(app.view()?.toast.kind, "none");
    }
    Ok(())
}

#[test]
fn an_answer_refused_once_the_room_info_is_closed_says_so_in_a_toast() -> Outcome {
    let app = App::launch(demo(SHEET_WINDOW, "slow,decline-fails").pace(1.0))?;
    open_info(&app, MUSIC)?;
    decide(&app, &decline("Mika"))?;
    app.op(Op::CloseRoomInfo)?;
    let told = until_toast(&app, "decline-request-failed")?;
    assert_eq!(
        told.toast.detail.as_deref().map(plain).as_deref(),
        Some("Mika")
    );
    assert_eq!(told.outsiders.room_error.kind, "none");
    Ok(())
}

#[test]
fn only_what_you_may_answer_is_offered() -> Outcome {
    let roles = json!({ LEO: "admin" });
    let app = launch_ranking(MUSIC, &roles, &json!({ "invite": 0 }))?;
    open_info(&app, MUSIC)?;
    let listed = until_asking(&app, &["Mika", "Tove"])?;
    assert_eq!(row(&listed.room, MIKA)?.offers, ["accept"]);
    until_button(&app, &accept("Mika"))?;
    assert!(shown_buttons(&app, &decline("Mika"))?.is_empty());
    app.op(Op::DeclineJoinRequest {
        room_id: None,
        user_id: MIKA.to_owned(),
    })?;
    past_a_harmless_command(&app)?;
    assert!(!app.logged(DECIDED));
    drop(app);

    let moderating = json!({ LEO: "admin", ALEX: "moderator" });
    let app = launch_ranking(MUSIC, &moderating, &json!({ "invite": 100 }))?;
    open_info(&app, MUSIC)?;
    let listed = until_asking(&app, &["Mika", "Tove"])?;
    assert_eq!(row(&listed.room, MIKA)?.offers, ["decline"]);
    decide(&app, &decline("Mika"))?;
    until_asking(&app, &["Tove"])?;
    assert!(shown_buttons(&app, &accept("Tove"))?.is_empty());
    drop(app);

    let app = launch_ranking(MUSIC, &roles, &json!({ "invite": 50 }))?;
    open_info(&app, MUSIC)?;
    app.until("the members", |view| {
        (!view.room_info.rows.is_empty()).then_some(())
    })?;
    past_a_harmless_command(&app)?;
    assert!(app.view()?.outsiders.asking.is_empty());
    assert!(app.labelled(VIEW_REQUESTS)?.is_empty());
    assert!(rows_on_screen(&app)?.is_empty());
    Ok(())
}

#[test]
fn a_request_shows_as_it_arrives_and_goes_when_it_is_taken_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    until_asking(&app, &["Mika", "Tove"])?;
    asks(&app, MUSIC, SOMEONE_NEW, Some("Passing through"))?;
    let listed = until_asking(&app, &["Mika", "Tove", "Visitor 7"])?;
    assert_eq!(
        row(&listed.room, SOMEONE_NEW)?.reason.as_deref(),
        Some("Passing through")
    );
    withdraws(&app, MUSIC, TOVE)?;
    until_asking(&app, &["Mika", "Visitor 7"])?;
    app.select_room(RUST)?;
    outsiders_where(&app, "the requests of the other room gone", |outsiders| {
        outsiders.asking.is_empty()
    })?;
    Ok(())
}

#[test]
fn three_requests_are_listed_until_the_rest_is_asked_for() -> Outcome {
    let app = launch(SHEET_WINDOW, "crowd")?;
    open_info(&app, MUSIC)?;
    let listed = until_asking(&app, &["Mika", "Tove", "Visitor 1"])?;
    assert_eq!(listed.room.total, 42);
    assert!(listed.room.has_more);
    tab_to(&app, SHOW_THE_REST)?;
    app.golden_of("more", CARD)?;
    app.key(ENTER)?;
    ringed(&app, &person("Visitor 2", "@visitor-2:demo.local"))?;
    let whole = app.view()?.outsiders.room;
    assert_eq!(whole.rows.len(), 42);
    assert!(shown_buttons(&app, SHOW_THE_REST)?.is_empty());
    Ok(())
}

#[test]
fn by_keyboard_an_answer_among_many_goes_on_to_the_next_person() -> Outcome {
    let app = launch(SHEET_WINDOW, "crowd")?;
    open_info(&app, MUSIC)?;
    until_asking(&app, &["Mika", "Tove", "Visitor 1"])?;
    until_presses_are_taken(&app)?;
    tab_to(&app, &person("Mika", MIKA))?;
    app.key(RIGHT)?;
    ringed(&app, &accept("Mika"))?;
    app.key(ENTER)?;
    until_asking(&app, &["Tove", "Visitor 1", "Visitor 2"])?;
    ringed(&app, &person("Tove", TOVE))?;
    announced(&app, "Accepted the request of Mika")?;

    app.key(DOWN)?;
    app.key(DOWN)?;
    ringed(&app, &person("Visitor 2", "@visitor-2:demo.local"))?;
    withdraws(&app, MUSIC, "@visitor-2:demo.local")?;
    until_asking(&app, &["Tove", "Visitor 1", "Visitor 3"])?;
    ringed(&app, &person("Visitor 3", "@visitor-3:demo.local"))
}

#[test]
fn a_long_reason_wraps_and_ends() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    withdraws(&app, MUSIC, MIKA)?;
    withdraws(&app, MUSIC, TOVE)?;
    let words = vec![word_longer_than_a_line(); 4].join(" ");
    asks(&app, MUSIC, SOMEONE_NEW, Some(&words))?;
    open_info(&app, MUSIC)?;
    until_asking(&app, &["Visitor 7"])?;
    until_button(&app, &accept("Visitor 7"))?;
    app.golden_of("long-reason", CARD)
}

#[test]
fn a_join_request_in_the_timeline_leads_to_the_list() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    app.select_room(MUSIC)?;
    app.until_inspected("both rows with a way to the requests", |app| {
        Ok((shown_buttons(app, VIEW_REQUESTS)?.len() == 2).then_some(()))
    })?;
    app.focus_composer()?;
    app.golden("timeline")?;
    press(&app, VIEW_REQUESTS)?;
    app.until("the room info", |view| view.room_info.open.then_some(()))?;
    ringed(&app, &person("Mika", MIKA))?;
    app.golden_of("sought", CARD)?;
    decide(&app, &accept("Mika"))?;
    until_asking(&app, &["Tove"])?;
    app.op(Op::CloseRoomInfo)?;
    app.until_inspected("one row with a way to the requests", |app| {
        Ok((shown_buttons(app, VIEW_REQUESTS)?.len() == 1).then_some(()))
    })
}

#[test]
fn in_the_pane_the_way_to_the_requests_leaves_the_keyboard_to_whoever_had_it() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, MUSIC)?;
    until_button(&app, &accept("Mika"))?;
    app.golden_of("pane", PANE)?;
    let before = until_button(&app, &accept("Mika"))?;
    app.focus_composer()?;
    press(&app, VIEW_REQUESTS)?;
    app.until_inspected("the list scrolled to the requests", |app| {
        Ok(shown_buttons(app, &accept("Mika"))?
            .first()
            .is_some_and(|now| now.centre().1 < before.centre().1)
            .then_some(()))
    })?;
    assert!(app.composer_focused()?);

    edit(&app, MUSIC)?;
    app.until_inspected("no way to the requests behind the form", |app| {
        Ok(shown_buttons(app, VIEW_REQUESTS)?.is_empty().then_some(()))
    })?;
    press(&app, CANCEL)?;
    until_closed(&app)?;
    app.until_inspected("the way to the requests again", |app| {
        Ok((shown_buttons(app, VIEW_REQUESTS)?.len() == 2).then_some(()))
    })
}

#[test]
fn by_keyboard_the_way_from_the_timeline_takes_the_focus_along() -> Outcome {
    for window in [SHEET_WINDOW, WIDE_ENOUGH_FOR_THE_PANE] {
        let app = launch(window, "")?;
        if window == SHEET_WINDOW {
            app.select_room(MUSIC)?;
        } else {
            show_pane(&app, MUSIC)?;
        }
        until_button(&app, VIEW_REQUESTS)?;
        app.focus_composer()?;
        for _ in 0..2 {
            app.chord(&[SHIFT], TAB)?;
        }
        app.key(DOWN)?;
        ringed(&app, &format!("{} requested to join", isolated("Mika")))?;
        app.key(ENTER)?;
        ringed(&app, VIEW_REQUESTS)?;
        app.key(ENTER)?;
        ringed(&app, &person("Mika", MIKA))?;
    }
    Ok(())
}

#[test]
fn by_keyboard_requests_are_answered_one_after_the_other() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    until_button(&app, &accept("Mika"))?;
    let (mika, tove) = (person("Mika", MIKA), person("Tove", TOVE));
    tab_to(&app, &mika)?;
    app.key(RIGHT)?;
    ringed(&app, &accept("Mika"))?;
    app.key(RIGHT)?;
    ringed(&app, &decline("Mika"))?;
    app.key(DOWN)?;
    ringed(&app, &decline("Tove"))?;
    app.key(LEFT)?;
    app.key(UP)?;
    ringed(&app, &accept("Mika"))?;
    app.key(ENTER)?;
    until_asking(&app, &["Tove"])?;
    ringed(&app, &tove)?;
    announced(&app, "Accepted the request of Mika")?;
    app.key(RIGHT)?;
    app.key(RIGHT)?;
    ringed(&app, &decline("Tove"))?;
    app.key(ENTER)?;
    until_asking(&app, &[])?;
    announced(&app, "Declined the request of Tove")?;
    app.type_text("leo")?;
    app.until("the search field typed in", |view| {
        let rows = &view.room_info.rows;
        (rows.len() == 1 && rows.iter().all(|row| row.user_id.as_deref() == Some(LEO)))
            .then_some(())
    })
}

#[test]
fn by_keyboard_a_refused_answer_keeps_its_button() -> Outcome {
    let app = launch(SHEET_WINDOW, "accept-fails")?;
    open_info(&app, MUSIC)?;
    until_button(&app, &accept("Mika"))?;
    tab_to(&app, &person("Mika", MIKA))?;
    app.key(RIGHT)?;
    ringed(&app, &accept("Mika"))?;
    app.key(ENTER)?;
    outsiders_where(&app, "the refusal", |outsiders| {
        outsiders.room_error.kind == "accept-request-failed"
    })?;
    ringed(&app, &accept("Mika"))
}

#[test]
fn the_profile_of_someone_asking_says_so_and_gives_the_focus_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, MUSIC)?;
    until_button(&app, &accept("Mika"))?;
    tab_to(&app, &person("Mika", MIKA))?;
    app.key(ENTER)?;
    let sheet = until_sheet(&app, MIKA)?;
    assert_eq!(sheet.membership.as_deref(), Some("knocking"));
    assert_eq!(sheet.room_id.as_deref(), Some(MUSIC));
    assert_eq!(sheet.name.as_deref().map(plain).as_deref(), Some("Mika"));
    close_sheet(&app)?;
    ringed(&app, &person("Mika", MIKA))
}

#[test]
fn a_space_lists_who_is_asking_on_a_page_of_its_form() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_space_form(&app, SPACE_SOCIAL)?;
    tab_to(&app, "Join requests: 1")?;
    app.golden_of("space-form", CARD)?;
    app.key(ENTER)?;
    until_page(&app, REQUESTS)?;
    ringed(&app, BACK)?;
    let listed = app.view()?.outsiders;
    assert_eq!(names(&listed.space), ["Rune"]);
    assert!(listed.room.rows.is_empty());
    app.golden_of("space-requests", CARD)?;

    app.key(TAB)?;
    ringed(&app, &person("Rune", RUNE))?;
    app.key(RIGHT)?;
    app.key(ENTER)?;
    outsiders_where(&app, "nobody asking", |outsiders| {
        outsiders.space.total == 0
    })?;
    app.until_labelled(NO_REQUESTS)?;
    ringed(&app, BACK)?;
    app.key(ENTER)?;
    until_page(&app, FORM)?;
    ringed(&app, "Who can join: Ask to join")?;
    assert!(shown_buttons(&app, "Join requests: 1")?.is_empty());

    asks(&app, SPACE_SOCIAL, SOMEONE_NEW, None)?;
    until_button(&app, "Join requests: 1").map(drop)
}

#[test]
fn an_answer_refused_for_a_space_is_told_on_the_page() -> Outcome {
    let app = launch(SHEET_WINDOW, "accept-fails")?;
    open_space_form(&app, SPACE_SOCIAL)?;
    show_page(&app, REQUESTS)?;
    decide(&app, &accept("Rune"))?;
    let told = refused(&app, "accept-request-failed")?;
    assert_eq!(plain(&told.page_error.detail), "Rune");
    let view = app.view()?;
    assert_eq!(view.outsiders.room_error.kind, "none");
    assert_eq!(view.toast.kind, "none");
    Ok(())
}

#[test]
fn the_rest_of_a_long_list_comes_as_its_end_comes_near() -> Outcome {
    let app = launch(SHEET_WINDOW, "crowd")?;
    let first = open_banned(&app, CATS)?;
    assert_eq!(first.banned.total, 123);
    assert_eq!(first.banned.rows.len(), 50);
    tab_to(&app, KIBBLE)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("PageBanned"), 0);
    app.scroll_over(&until_button(&app, &unban("Victor"))?, 0.0, -4000.0)?;
    outsiders_where(&app, "the next page", |outsiders| {
        outsiders.banned.rows.len() == 100
    })?;
    app.key(END)?;
    outsiders_where(&app, "everyone listed", |outsiders| {
        !outsiders.banned.has_more
    })?;
    app.key(END)?;
    ringed(&app, &person("Visitor 120", "@visitor-120:demo.local"))
}

#[test]
fn banned_people_are_listed_with_who_banned_them_and_why() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_banned(&app, CATS)?;
    banned_row_reads(&app, "Banned people: 3")?;
    app.key(ENTER)?;
    until_page(&app, BANNED)?;
    ringed(&app, BACK)?;
    let listed = until_banned(&app, &[KIBBLE, "Victor", "Rolf"])?;
    let kibble = row(&listed.banned, KIBBLE)?;
    assert_eq!(plain(&kibble.by), "Kai");
    assert_eq!(kibble.offers, ["unban"]);
    assert!(row(&listed.banned, VICTOR)?.by_you);
    app.golden_of("banned", CARD)?;

    decide(&app, &unban("Victor"))?;
    until_banned(&app, &[KIBBLE, "Rolf"])?;
    assert_eq!(app.logged_times(DECIDED), 1);
    banned_row_reads(&app, "Banned people: 2")
}

#[test]
fn a_room_without_bans_says_so() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_banned(&app, MUSIC)?;
    app.until_labelled(NOBODY_BANNED)?;
    assert!(app.labelled(UNBANNING_IS_NOT_YOURS)?.is_empty());
    banned_row_reads(&app, "Banned people: None")
}

#[test]
fn a_search_finds_banned_people_and_is_forgotten_with_the_page() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_banned(&app, CATS)?;
    app.set_text(SEARCH_BANNED, "rol")?;
    until_banned(&app, &["Rolf"])?;
    app.set_text(SEARCH_BANNED, "spam.example")?;
    let found = until_banned(&app, &[KIBBLE])?;
    assert_eq!(found.banned.total, 3);
    app.set_text(SEARCH_BANNED, "nobody at all")?;
    app.until_labelled(NO_MATCH)?;
    banned_row_reads(&app, "Banned people: 3")?;
    app.key(ENTER)?;
    until_banned(&app, &[KIBBLE, "Victor", "Rolf"]).map(drop)
}

#[test]
fn a_search_is_kept_while_another_room_is_open() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    show_page(&app, BANNED)?;
    app.set_text(SEARCH_BANNED, "rol")?;
    until_banned(&app, &["Rolf"])?;
    app.select_room(RUST)?;
    app.until_inspected("no banned people on screen", |app| {
        Ok(app.labelled(SEARCH_BANNED)?.is_empty().then_some(()))
    })?;
    app.select_room(CATS)?;
    until_banned(&app, &["Rolf"])?;
    app.golden_of("pane-banned", PANE)
}

#[test]
fn a_list_of_bans_that_failed_to_load_is_asked_for_again() -> Outcome {
    let app = launch(SHEET_WINDOW, "list-fails")?;
    open_form(&app, CATS)?;
    show_page(&app, BANNED)?;
    app.until_labelled("Could not load the banned people.")?;
    banned_row_reads(&app, "Banned people")?;
    app.key(ENTER)?;
    until_page(&app, BANNED)?;
    for key in [TAB, TAB] {
        app.key(key)?;
    }
    ringed(&app, "Retry")?;
    app.key(ENTER)?;
    until_banned(&app, &[KIBBLE, "Victor", "Rolf"])?;
    ringed(&app, BACK)
}

#[test]
fn a_refused_unban_is_told_on_the_page_or_in_a_toast() -> Outcome {
    let app = App::launch(demo(SHEET_WINDOW, "slow,unban-fails").pace(1.0))?;
    open_banned(&app, CATS)?;
    decide(&app, &unban("Rolf"))?;
    let told = refused(&app, "unban-failed")?;
    assert_eq!(plain(&told.page_error.detail), "Rolf");
    assert_eq!(row(&app.view()?.outsiders.banned, ROLF)?.pending, "none");
    take_the_pointer_away(&app)?;
    app.golden_of("unban-refused", CARD)?;
    decide(&app, &unban("Victor"))?;
    outsiders_where(&app, "the answer on its way", |outsiders| {
        row(&outsiders.banned, VICTOR).is_ok_and(|row| row.pending == "unban")
    })?;
    back(&app)?;
    let toasted = until_toast(&app, "unban-failed")?;
    assert_eq!(
        toasted.toast.detail.as_deref().map(plain).as_deref(),
        Some("Victor")
    );
    Ok(())
}

#[test]
fn without_permission_the_bans_are_listed_and_stay() -> Outcome {
    let app = launch_ranking(
        CATS,
        &json!({ KAI: "admin", ALEX: "moderator" }),
        &json!({ "remove": 50, "ban": 100 }),
    )?;
    let listed = open_banned(&app, CATS)?;
    assert!(!listed.banned.may_decide);
    assert!(listed.banned.rows.iter().all(|row| row.offers.is_empty()));
    app.until_labelled(UNBANNING_IS_NOT_YOURS)?;
    assert!(shown_buttons(&app, &unban("Victor"))?.is_empty());
    app.golden_of("not-yours", CARD)?;
    app.op(Op::UnbanPerson {
        room_id: None,
        user_id: VICTOR.to_owned(),
    })?;
    past_a_harmless_command(&app)?;
    assert!(!app.logged(DECIDED));
    Ok(())
}

#[test]
fn a_profile_opened_from_the_bans_unbans_and_a_ban_adds_to_them() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_banned(&app, CATS)?;
    app.click(&person("Rolf", ROLF))?;
    let sheet = until_sheet(&app, ROLF)?;
    assert_eq!(sheet.membership.as_deref(), Some("banned"));
    press(&app, "Unban")?;
    until_banned(&app, &[KIBBLE, "Victor"])?;
    close_sheet(&app)?;

    app.op(Op::OpenMemberInfo {
        room_id: Some(CATS.to_owned()),
        user_id: KAI.to_owned(),
    })?;
    until_sheet(&app, KAI)?;
    app.op(Op::BanUser {
        user_id: KAI.to_owned(),
        reason: "Posted dogs".to_owned(),
    })?;
    let listed = until_banned(&app, &["Kai", KIBBLE, "Victor"])?;
    let kai = row(&listed.banned, KAI)?;
    assert!(kai.by_you);
    assert_eq!(kai.reason.as_deref(), Some("Posted dogs"));
    Ok(())
}

#[test]
fn a_space_lists_its_own_bans() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_space_form(&app, SPACE_SOCIAL)?;
    show_page(&app, BANNED)?;
    let listed = until_banned(&app, &["Victor"])?;
    assert_eq!(plain(&row(&listed.banned, VICTOR)?.by), "Sarah Chen");
    decide(&app, &unban("Victor"))?;
    until_banned(&app, &[])?;
    app.until_labelled(NOBODY_BANNED)?;
    banned_row_reads(&app, "Banned people: None")?;
    assert_eq!(
        form_where(&app, "the space", |form| form.is_space)?.room_id,
        SPACE_SOCIAL
    );
    Ok(())
}

#[test]
fn by_keyboard_people_are_unbanned_one_after_the_other() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_banned(&app, CATS)?;
    for key in [TAB, TAB] {
        app.key(key)?;
    }
    ringed(&app, KIBBLE)?;
    app.key(DOWN)?;
    app.key(RIGHT)?;
    ringed(&app, &unban("Victor"))?;
    app.key(RIGHT)?;
    ringed(&app, &unban("Victor"))?;
    app.key(ENTER)?;
    until_banned(&app, &[KIBBLE, "Rolf"])?;
    ringed(&app, &person("Rolf", ROLF))?;
    announced(&app, "Unbanned Victor")?;
    app.key(RIGHT)?;
    app.key(ENTER)?;
    until_banned(&app, &[KIBBLE])?;
    ringed(&app, KIBBLE)?;
    app.key(RIGHT)?;
    app.key(ENTER)?;
    until_banned(&app, &[])?;
    ringed(&app, BACK)
}

#[test]
fn in_the_pane_the_keyboard_walks_the_requests_too() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, MUSIC)?;
    until_button(&app, &accept("Mika"))?;
    app.focus_composer()?;
    app.key(F6)?;
    tab_to(&app, &person("Mika", MIKA))?;
    app.key(RIGHT)?;
    ringed(&app, &accept("Mika"))?;
    app.key(ENTER)?;
    until_asking(&app, &["Tove"])?;
    ringed(&app, &person("Tove", TOVE))?;
    withdraws(&app, MUSIC, TOVE)?;
    until_asking(&app, &[])?;
    app.until_labelled(SEARCH_MEMBERS).map(drop)
}
