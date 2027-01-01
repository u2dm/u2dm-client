use u2dm_e2e::app::App;
use u2dm_e2e::calls::call_where;
use u2dm_e2e::demo::{CALLS, Demo, IDENTITY, ROOM_EDIT};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{DESIGN, FRONTEND, JORDAN, RUST, SPACE_RUST, SQUARE};
use u2dm_e2e::key::{DOWN, ENTER, ESCAPE, SHIFT, SPACE, TAB, UP};
use u2dm_e2e::lookup::room;
use u2dm_e2e::room_form::{
    AT_ONCE_REFUSED, BACK, CANCEL, CARD, ENCRYPTION_TURNED_ON, EVERYTHING_OF_A_SPACE, FORM,
    HISTORY_CHANGED, NAME, PANE, RADIO_BUTTON, SHEET_WINDOW, WIDE_ENOUGH_FOR_THE_PANE, back,
    changes_sent, choose, control, controls, edit, form_where, launch, open_form,
    past_a_harmless_command, press, refused, show_pane, shown_buttons, until_button, until_checked,
    until_closed, until_page,
};
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::{ProbeCommand as Op, StartCall};
use u2dm_probe::view::rooms::sheets::RoomEditDto;

const HISTORY: &str = "history";
const ENCRYPTION: &str = "encryption";
const RUST_NAME: &str = "Rust Programming";

const FOR_ANYONE: &str = "Message history: Anyone";
const FOR_MEMBERS: &str = "Message history: Members";
const SINCE_INVITED: &str = "Message history: Since invited";
const SINCE_JOINED: &str = "Message history: Since joined";
const ANYONE: &str = "Anyone, even without joining";
const MEMBERS: &str = "Members, all messages";
const MEMBERS_SINCE_INVITED: &str = "Members, since they were invited";
const MEMBERS_SINCE_JOINED: &str = "Members, since they joined";
const FROM_THEN_ON: &str = "Changes apply only to messages sent from then on";
const HISTORY_IS_NOT_YOURS: &str = "You do not have permission to change who can read the history";

const OFF: &str = "Encryption: Off";
const ON: &str = "Encryption: On";
const TURN_ON: &str = "Turn on encryption...";
const TURNING_ON: &str = "Turning on encryption...";
const QUESTION: &str = "Turn on encryption?";
const CONFIRM: &str = "Turn on encryption";
const IS_ON: &str = "Encryption is on";
const PUBLIC_ROOM: &str = "Anyone can join this room and read new messages, even encrypted ones.";
const NOT_DURING_A_CALL: &str = "Encryption cannot be turned on during a call";
const ENCRYPTION_IS_NOT_YOURS: &str = "You do not have permission to turn on encryption";
const NEVER_OFF_AGAIN: &str = "Encryption cannot be turned off";

const OPEN_TO_ANYONE: &str = "Who can join: Anyone";

fn open_history(app: &App, room_id: &str, row: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    press(app, row)?;
    until_page(app, HISTORY)
}

fn until_read_by(app: &App, readers: &str) -> Outcome {
    form_where(app, &format!("the history for {readers}"), |form| {
        !form.history.busy && form.history.readers == readers
    })
    .map(drop)
}

fn until_readable_by_anyone(app: &App, readable: bool) -> Outcome {
    app.until("the room info saying who can read", |view| {
        (view.room_info.readable_by_anyone == readable).then_some(())
    })?;
    app.until_timeline("the header saying who can read", |timeline| {
        (timeline.selected_room_readable_by_anyone == readable).then_some(())
    })
}

fn open_encryption(app: &App, room_id: &str, row: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    press(app, row)?;
    until_page(app, ENCRYPTION)
}

fn until_encryption(app: &App, state: &str) -> Outcome {
    form_where(app, &format!("the encryption {state}"), |form| {
        form.encryption == state
    })
    .map(drop)
}

fn asked(app: &App) -> Result<bool, Failure> {
    Ok(app.labelled(QUESTION)?.iter().any(Element::shown))
}

fn ask(app: &App) -> Outcome {
    press(app, TURN_ON)?;
    app.until_labelled(QUESTION).map(drop)
}

fn until_not_asked(app: &App) -> Outcome {
    app.until_inspected("the question taken back", |app| {
        Ok((!asked(app)?).then_some(()))
    })
}

fn turn_on(app: &App) -> Outcome {
    ask(app)?;
    press(app, CONFIRM)
}

#[test]
fn who_can_read_messages_changes_at_once_and_applies_from_then_on() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    let page = open_history(&app, RUST, FOR_MEMBERS)?;
    assert_eq!(page.history.readers, "members");
    app.until_labelled(FROM_THEN_ON)?;
    ringed(&app, BACK)?;
    app.golden_of("history", CARD)?;

    choose(&app, MEMBERS_SINCE_JOINED)?;
    let changing = form_where(&app, "the change on its way", |form| form.history.busy)?;
    assert_eq!(changing.history.readers, "since-joined");
    until_checked(&app, MEMBERS_SINCE_JOINED)?;
    until_read_by(&app, "since-joined")?;
    assert_eq!(changes_sent(&app), [HISTORY_CHANGED]);
    let view = app.view()?;
    let rust = room(&view, RUST).ok_or_else(|| Failure::new("Rust is not listed"))?;
    assert_eq!(rust.history_visibility, "joined");

    back(&app)?;
    until_button(&app, SINCE_JOINED)?;
    press(&app, CANCEL)?;
    assert_eq!(until_closed(&app)?.toast.kind, "none");
    assert_eq!(edit(&app, RUST)?.history.readers, "since-joined");
    assert_eq!(app.logged_times(HISTORY_CHANGED), 1);
    Ok(())
}

#[test]
fn a_room_opened_to_anyone_says_so_in_its_header_and_info_until_members_have_it_again() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_history(&app, RUST, FOR_MEMBERS)?;
    choose(&app, ANYONE)?;
    until_read_by(&app, "anyone")?;
    until_checked(&app, ANYONE)?;
    until_readable_by_anyone(&app, true)?;
    choose(&app, MEMBERS_SINCE_INVITED)?;
    until_read_by(&app, "since-invited")?;
    until_checked(&app, MEMBERS_SINCE_INVITED)?;
    until_readable_by_anyone(&app, false)
}

#[test]
fn an_encrypted_room_cannot_be_opened_to_anyone_and_warns_about_older_messages() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_history(&app, DESIGN, FOR_MEMBERS)?;
    assert_eq!(page.encryption, "on");
    let members = control(&app, RADIO_BUTTON, MEMBERS)?;
    assert_eq!(
        members.description.as_deref(),
        Some("New members may not be able to decrypt messages from before they were invited")
    );
    assert_eq!(controls(&app, RADIO_BUTTON, &[ANYONE])?, 0);
    app.golden_of("encrypted", CARD)?;

    app.op(Op::ShareRoomHistory {
        room_id: None,
        readers: "anyone".to_owned(),
    })?;
    app.until_handled("the choice refused", "ShareRoomHistory")?;
    let unchanged = until_page(&app, HISTORY)?;
    assert_eq!(unchanged.history.readers, "members");
    assert!(!unchanged.history.busy && changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn a_room_anyone_could_read_says_who_can_decrypt_it_once_encrypted() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_encryption(&app, SQUARE, OFF)?;
    turn_on(&app)?;
    until_encryption(&app, "on")?;
    back(&app)?;
    press(&app, FOR_ANYONE)?;
    until_page(&app, HISTORY)?;
    let anyone = control(&app, RADIO_BUTTON, ANYONE)?;
    assert_eq!(
        anyone.description.as_deref(),
        Some("Only members can decrypt the messages")
    );
    app.golden_of("anyone", CARD)?;
    choose(&app, MEMBERS)?;
    until_read_by(&app, "members")?;
    until_checked(&app, MEMBERS)?;
    assert_eq!(controls(&app, RADIO_BUTTON, &[ANYONE])?, 0);
    until_readable_by_anyone(&app, false)?;
    for (option, readers) in [
        (MEMBERS_SINCE_JOINED, "since-joined"),
        (MEMBERS_SINCE_INVITED, "since-invited"),
    ] {
        choose(&app, option)?;
        until_read_by(&app, readers)?;
        until_checked(&app, option)?;
    }
    Ok(())
}

#[test]
fn a_refused_change_goes_back_and_its_page_says_so() -> Outcome {
    let app = launch(SHEET_WINDOW, "history-fails,encryption-fails")?;
    open_history(&app, RUST, FOR_MEMBERS)?;
    choose(&app, MEMBERS_SINCE_JOINED)?;
    let after = refused(&app, "room-history-change-failed")?;
    assert_eq!(after.page_error.detail, RUST_NAME);
    assert_eq!(after.history.readers, "members");
    app.until_labelled("Could not change who can read the history of Rust Programming")?;
    back(&app)?;

    press(&app, OFF)?;
    let page = until_page(&app, ENCRYPTION)?;
    assert_eq!(page.page_error.kind, "none");
    turn_on(&app)?;
    let after = refused(&app, "room-encryption-failed")?;
    assert_eq!(after.page_error.detail, RUST_NAME);
    assert_eq!(after.encryption, "off");
    app.until_labelled("Could not turn on encryption in Rust Programming")?;
    until_not_asked(&app)?;
    app.golden_of("refused", CARD)?;
    ask(&app)?;
    assert!(changes_sent(&app).is_empty());
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn encryption_refused_once_its_page_is_closed_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,encryption-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    open_encryption(&app, RUST, OFF)?;
    turn_on(&app)?;
    until_encryption(&app, "turning-on")?;
    back(&app)?;
    until_button(&app, OFF)?;
    app.until_logged("the refusal", AT_ONCE_REFUSED)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "room-encryption-failed").then(|| view.clone())
    })?;
    assert_eq!(toasted.toast.detail.as_deref(), Some(RUST_NAME));
    until_button(&app, OFF).map(drop)
}

#[test]
fn without_permission_both_pages_show_their_values_and_change_nothing() -> Outcome {
    let app = launch(SHEET_WINDOW, "only-topic")?;
    open_history(&app, RUST, FOR_MEMBERS)?;
    app.until_labelled(HISTORY_IS_NOT_YOURS)?;
    choose(&app, MEMBERS_SINCE_JOINED)?;
    app.op(Op::ShareRoomHistory {
        room_id: None,
        readers: "since-joined".to_owned(),
    })?;
    app.until_handled("the choice refused", "ShareRoomHistory")?;
    assert_eq!(app.handled_times("ShareRoomHistory"), 1);
    back(&app)?;

    press(&app, OFF)?;
    until_page(&app, ENCRYPTION)?;
    app.until_labelled(ENCRYPTION_IS_NOT_YOURS)?;
    assert!(!until_button(&app, TURN_ON)?.enabled);
    press(&app, TURN_ON)?;
    app.op(Op::TurnOnRoomEncryption { room_id: None })?;
    app.until_handled("encryption refused", "TurnOnRoomEncryption")?;
    assert!(!asked(&app)?);
    let unchanged = until_page(&app, ENCRYPTION)?;
    assert_eq!(unchanged.encryption, "off");
    assert_eq!(unchanged.history.readers, "members");
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn turning_on_encryption_asks_first_and_the_question_can_be_taken_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_encryption(&app, RUST, OFF)?;
    assert_eq!(page.encryption, "off");
    ringed(&app, BACK)?;
    app.golden_of("off", CARD)?;
    ask(&app)?;
    app.until_labelled(PUBLIC_ROOM)?;
    app.golden_of("question", CARD)?;
    press(&app, CANCEL)?;
    until_not_asked(&app)?;

    ask(&app)?;
    app.key(ESCAPE)?;
    until_not_asked(&app)?;
    until_page(&app, ENCRYPTION)?;

    ask(&app)?;
    back(&app)?;
    press(&app, OFF)?;
    until_page(&app, ENCRYPTION)?;
    let button = until_button(&app, TURN_ON)?;
    assert!(!asked(&app)?);

    app.double_click(&button)?;
    until_button(&app, TURN_ON)?;
    until_not_asked(&app)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn only_a_room_anyone_can_join_warns_that_newcomers_can_read() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_encryption(&app, FRONTEND, OFF)?;
    ask(&app)?;
    assert!(app.labelled(PUBLIC_ROOM)?.is_empty());
    Ok(())
}

#[test]
fn once_on_encryption_shows_wherever_the_room_does_and_stays_on() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_encryption(&app, RUST, OFF)?;
    turn_on(&app)?;
    until_encryption(&app, "turning-on")?;
    until_encryption(&app, "on")?;
    app.until_labelled(NEVER_OFF_AGAIN)?;
    assert!(shown_buttons(&app, TURN_ON)?.is_empty());
    app.golden_of("on", CARD)?;
    assert_eq!(changes_sent(&app), [ENCRYPTION_TURNED_ON]);

    let view = app.view()?;
    let rust = room(&view, RUST).ok_or_else(|| Failure::new("Rust is not listed"))?;
    assert!(rust.is_encrypted);
    app.until_timeline("the lock in the header", |timeline| {
        timeline.selected_room_encrypted.then_some(())
    })?;

    back(&app)?;
    until_button(&app, ON)?;
    press(&app, OPEN_TO_ANYONE)?;
    let anyone = control(&app, RADIO_BUTTON, "Anyone")?;
    assert_eq!(
        anyone.description.as_deref(),
        Some(
            "Anyone with the address or a link can join and read new messages, even encrypted ones"
        )
    );
    Ok(())
}

#[test]
fn encryption_turned_on_in_the_open_room_raises_its_alerts_and_the_packs_notice() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(IDENTITY, "reset").window(width, height))?;
    open_encryption(&app, FRONTEND, OFF)?;
    let before = app.view()?;
    assert_eq!(before.identity_alert.kind, "none");
    assert!(!before.image_packs.room_encrypted);
    turn_on(&app)?;
    until_encryption(&app, "on")?;
    app.until("Jordan's reset", |view| {
        (view.identity_alert.user_id.as_deref() == Some(JORDAN)).then_some(())
    })?;
    app.until("the notice about pack images", |view| {
        view.image_packs.room_encrypted.then_some(())
    })
}

#[test]
fn encryption_the_room_never_shows_stays_on_its_way_and_is_not_sent_twice() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_encryption(&app, RUST, OFF)?;
    turn_on(&app)?;
    app.until_logged("encryption accepted", ENCRYPTION_TURNED_ON)?;
    press(&app, TURNING_ON)?;
    app.op(Op::TurnOnRoomEncryption { room_id: None })?;
    past_a_harmless_command(&app)?;
    until_encryption(&app, "turning-on")?;
    assert!(!asked(&app)?);
    assert_eq!(app.logged_times(ENCRYPTION_TURNED_ON), 1);
    app.golden_of("turning-on", CARD)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    until_button(&app, OFF).map(drop)
}

#[test]
fn encryption_waits_for_the_call_in_the_room_to_end() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(Demo::new().with(CALLS, "active").window(width, height))?;
    open_encryption(&app, RUST, OFF)?;
    until_encryption(&app, "off-during-call")?;
    app.until_labelled(NOT_DURING_A_CALL)?;
    assert!(!until_button(&app, TURN_ON)?.enabled);
    press(&app, TURN_ON)?;
    app.op(Op::TurnOnRoomEncryption { room_id: None })?;
    app.until_handled("encryption refused", "TurnOnRoomEncryption")?;
    until_encryption(&app, "off-during-call")?;
    assert!(!asked(&app)?);
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn a_call_that_starts_takes_the_question_back_until_it_ends() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_encryption(&app, RUST, OFF)?;
    ask(&app)?;
    app.op(Op::StartCall(StartCall::default()))?;
    call_where(&app, "your call", |call| call.room_id == RUST)?;
    until_encryption(&app, "off-during-call")?;
    until_not_asked(&app)?;
    app.op(Op::LeaveCall)?;
    until_encryption(&app, "off")?;
    app.until_inspected("the button offered again", |app| {
        Ok(until_button(app, TURN_ON)?.enabled.then_some(()))
    })?;
    assert!(!asked(&app)?);
    Ok(())
}

#[test]
fn a_space_has_no_history_or_encryption_to_change() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    app.until("the spaces", |view| {
        let mut spaces = view.directory.spaces.iter();
        spaces.any(|space| space.id == SPACE_RUST).then_some(())
    })?;
    let space = Some(SPACE_RUST.to_owned());
    app.op(Op::EditRoom {
        room_id: space.clone(),
    })?;
    let form = form_where(&app, "the form of the space", |form| form.is_space)?;
    assert_eq!(form.may_change, EVERYTHING_OF_A_SPACE);
    until_button(&app, OPEN_TO_ANYONE)?;
    assert!(shown_buttons(&app, FOR_MEMBERS)?.is_empty());
    assert!(shown_buttons(&app, OFF)?.is_empty());
    app.op(Op::ShareRoomHistory {
        room_id: space.clone(),
        readers: "since-joined".to_owned(),
    })?;
    app.op(Op::TurnOnRoomEncryption { room_id: space })?;
    app.until_handled("both refused", "TurnOnRoomEncryption")?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn by_keyboard_the_readers_are_walked_before_one_is_chosen() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_form(&app, RUST)?;
    ringed(&app, NAME)?;
    for stop in ["Topic", OPEN_TO_ANYONE, "Addresses: 3", FOR_MEMBERS] {
        app.key(TAB)?;
        if stop != "Topic" {
            ringed(&app, stop)?;
        }
    }
    app.key(ENTER)?;
    until_page(&app, HISTORY)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, MEMBERS)?;
    app.key(DOWN)?;
    ringed(&app, MEMBERS_SINCE_INVITED)?;
    app.key(UP)?;
    app.key(UP)?;
    ringed(&app, ANYONE)?;
    app.key(DOWN)?;
    app.key(DOWN)?;
    ringed(&app, MEMBERS_SINCE_INVITED)?;
    assert_eq!(until_page(&app, HISTORY)?.history.readers, "members");
    app.key(SPACE)?;
    until_read_by(&app, "since-invited")?;
    ringed(&app, MEMBERS_SINCE_INVITED)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, SINCE_INVITED)?;
    assert_eq!(app.logged_times(HISTORY_CHANGED), 1);
    Ok(())
}

#[test]
fn by_keyboard_the_question_leaves_the_focus_where_it_was_asked() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_encryption(&app, RUST, OFF)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, TURN_ON)?;
    app.key(ENTER)?;
    app.until_labelled(QUESTION)?;
    ringed(&app, CANCEL)?;
    app.key(TAB)?;
    ringed(&app, CONFIRM)?;
    app.key(ESCAPE)?;
    until_not_asked(&app)?;
    ringed(&app, TURN_ON)?;

    app.key(ENTER)?;
    app.until_labelled(QUESTION)?;
    app.key(TAB)?;
    ringed(&app, CONFIRM)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, CANCEL)?;
    app.key(TAB)?;
    app.key(ENTER)?;
    until_encryption(&app, "turning-on")?;
    ringed(&app, TURNING_ON)?;
    until_encryption(&app, "on")?;
    announced(&app, IS_ON)?;
    ringed(&app, BACK)?;
    app.key(ENTER)?;
    until_page(&app, FORM)?;
    ringed(&app, ON)
}

#[test]
fn in_the_pane_a_click_turns_it_on_and_leaves_the_composer_its_keyboard() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, RUST)?;
    edit(&app, RUST)?;
    press(&app, OFF)?;
    until_page(&app, ENCRYPTION)?;
    app.focus_composer()?;
    ask(&app)?;
    app.golden_of("pane", PANE)?;
    press(&app, CONFIRM)?;
    until_encryption(&app, "on")?;
    app.until_labelled(NEVER_OFF_AGAIN)?;
    assert!(app.composer_focused()?);
    Ok(())
}
