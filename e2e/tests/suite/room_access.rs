use serde_json::json;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_EDIT};
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    CATS, DESIGN, DEVOPS, FRONTEND, LINUX, MATRIX_HQ, MUSIC, RUST, SPACE_MATRIX, SPACE_RUST,
    SPACE_RUST_WEB, SPACE_RUST_WEB_A11Y, SPACE_SOCIAL, SQUARE, demo_data_admitting,
    word_longer_than_a_line,
};
use u2dm_e2e::key::{DOWN, ENTER, ESCAPE, SHIFT, SPACE, TAB, UP};
use u2dm_e2e::room_form::{
    ACCESS_CHANGED, ADDRESS_CREATED, ADDRESS_DELETED, AT_ONCE_REFUSED, BACK, CANCEL, CARD,
    EDIT_ROOM, FORM, LISTING_CHANGED, NAME, NAME_CHANGED, PANE, PUBLISHED_CHANGED, RADIO_BUTTON,
    SAVE, SHEET_WINDOW, SWITCH, WIDE_ENOUGH_FOR_THE_PANE, back, changes_sent, choose, control,
    controls, edit, field, fill, form_where, launch, open_form, open_space_form,
    past_a_harmless_command, press, refused, show_pane, shown_buttons, take_the_pointer_away,
    typed, until_button, until_checked, until_closed, until_page, until_typed,
};
use u2dm_e2e::viewer::ringed;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::ViewDto;
use u2dm_probe::view::rooms::sheets::RoomEditDto;

const ACCESS: &str = "access";
const ADDRESSES: &str = "addresses";
const RUST_NAME: &str = "Rust Programming";
const NEW_NAME: &str = "Rust & friends";

const OPEN_TO_ANYONE: &str = "Who can join: Anyone";
const OPEN_TO_THE_INVITED: &str = "Who can join: Invited people";
const OPEN_TO_RUST: &str = "Who can join: Members of Rust";
const OPEN_TO_REQUESTS: &str = "Who can join: Ask to join";
const INVITED: &str = "Only people you invite";
const ASK_TO_JOIN: &str = "Ask to join";
const OTHERS_CAN_ASK: &str = "Others can ask to join";
const MEMBERS_OF_SOCIAL: &str = "Members of Social";
const ANYONE: &str = "Anyone";
const MEMBERS_OF_RUST: &str = "Members of Rust";
const MEMBERS_OF_MATRIX: &str = "Members of Matrix";
const MEMBERS_OF_A_SPACE: &str = "Members of a space";
const WEB: &str = "Web";
const WEB_ACCESSIBILITY: &str = "Web Accessibility";
const MATRIX: &str = "Matrix";
const SPACE_YOU_ARE_NOT_IN: &str = "!space-ops:example.org";
const ONE_SPACE_NEEDED: &str = "At least one space is required";
const WHO_CAN_JOIN_IS_NOT_YOURS: &str = "You do not have permission to change who can join";
const ADDRESSES_ARE_NOT_YOURS: &str = "You do not have permission to change the addresses";

const THREE_ADDRESSES: &str = "Addresses: 3";
const TWO_ADDRESSES: &str = "Addresses: 2";
const NO_ADDRESSES: &str = "Addresses: None";
const NEW_ADDRESS: &str = "New address on matrix.org";
const ADD: &str = "Add";
const RETRY: &str = "Retry";
const LISTED: &str = "List in the matrix.org directory";
const MAIN: &str = "#rust:demo.local";
const OWN: &str = "#rustlang:matrix.org";
const FOREIGN: &str = "#rust-lang:example.org";
const UNPUBLISHED: &str = "#rust-old:matrix.org";
const ADDRESSES_LOADED: &str = "the homeserver's addresses of the room";
const NEW: &str = "#rustaceans:matrix.org";

fn open_access(app: &App, room_id: &str, row: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    press(app, row)?;
    until_page(app, ACCESS)
}

fn until_addresses(app: &App) -> Result<RoomEditDto, Failure> {
    form_where(app, "the addresses", |form| {
        form.page == ADDRESSES && form.addresses.status == "ready"
    })
}

fn open_addresses(app: &App, room_id: &str, row: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    press(app, row)?;
    until_addresses(app)
}

fn flip(app: &App, switch: &str) -> Outcome {
    app.click_element(&control(app, SWITCH, switch)?)
}

fn admitted(form: &RoomEditDto) -> Vec<&str> {
    form.access
        .spaces
        .iter()
        .filter(|space| space.admitted)
        .map(|space| space.id.as_str())
        .collect()
}

fn space_names(form: &RoomEditDto) -> Vec<Option<&str>> {
    form.access
        .spaces
        .iter()
        .map(|space| space.name.as_deref())
        .collect()
}

fn admits(app: &App, spaces: &[&str]) -> Result<RoomEditDto, Failure> {
    form_where(
        app,
        &format!("the members of {spaces:?} admitted"),
        |form| !form.access.busy && form.access.policy == "spaces" && admitted(form) == spaces,
    )
}

fn standings(form: &RoomEditDto) -> Vec<(&str, &str)> {
    form.addresses
        .rows
        .iter()
        .map(|row| (row.alias.as_str(), row.standing.as_str()))
        .collect()
}

fn settled(app: &App, what: &str, rows: &[(&str, &str)]) -> Result<RoomEditDto, Failure> {
    form_where(app, what, |form| {
        !form.addresses.busy && standings(form) == rows
    })
}

fn type_address(app: &App, typed: &str) -> Outcome {
    fill(app, NEW_ADDRESS, typed)
}

fn info_alias(view: &ViewDto) -> Option<&str> {
    view.room_info.alias.as_deref()
}

#[test]
fn who_can_join_changes_at_once_and_an_unsaved_name_waits_behind_the_page() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    let form = open_form(&app, RUST)?;
    assert_eq!(form.access.policy, "anyone");
    fill(&app, NAME, NEW_NAME)?;
    press(&app, OPEN_TO_ANYONE)?;
    until_page(&app, ACCESS)?;
    assert!(shown_buttons(&app, SAVE)?.is_empty());
    assert!(shown_buttons(&app, CANCEL)?.is_empty());
    ringed(&app, BACK)?;
    app.golden_of("access", CARD)?;

    choose(&app, MEMBERS_OF_RUST)?;
    let changing = form_where(&app, "the change on its way", |form| form.access.busy)?;
    assert_eq!(changing.access.policy, "spaces");
    assert_eq!(admitted(&changing), [SPACE_RUST]);
    admits(&app, &[SPACE_RUST])?;
    assert_eq!(changes_sent(&app), [ACCESS_CHANGED]);
    assert_eq!(app.logged_times(ACCESS_CHANGED), 1);

    back(&app)?;
    until_button(&app, OPEN_TO_RUST)?;
    until_typed(&app, NAME, NEW_NAME)?;
    press(&app, CANCEL)?;
    let closed = until_closed(&app)?;
    assert_eq!(closed.room_info.name.as_deref(), Some(RUST_NAME));
    assert_eq!(closed.toast.kind, "none");
    assert_eq!(edit(&app, RUST)?.access.policy, "spaces");
    Ok(())
}

#[test]
fn a_room_in_two_spaces_asks_which_ones_and_keeps_at_least_one() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_access(&app, FRONTEND, OPEN_TO_THE_INVITED)?;
    assert_eq!(controls(&app, SWITCH, &[WEB, WEB_ACCESSIBILITY])?, 0);
    choose(&app, MEMBERS_OF_A_SPACE)?;
    let choosing = form_where(&app, "a choice of spaces", |form| {
        form.access.policy == "spaces"
    })?;
    assert!(!choosing.access.busy && admitted(&choosing).is_empty());
    app.until_labelled(ONE_SPACE_NEEDED)?;
    assert_eq!(controls(&app, SWITCH, &[WEB, WEB_ACCESSIBILITY])?, 2);
    assert!(changes_sent(&app).is_empty());

    flip(&app, WEB)?;
    admits(&app, &[SPACE_RUST_WEB])?;
    app.golden_of("spaces", CARD)?;
    flip(&app, WEB)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("AdmitSpace"), 1);

    flip(&app, WEB_ACCESSIBILITY)?;
    admits(&app, &[SPACE_RUST_WEB, SPACE_RUST_WEB_A11Y])?;
    flip(&app, WEB)?;
    admits(&app, &[SPACE_RUST_WEB_A11Y])?;
    back(&app)?;
    until_button(&app, "Who can join: Members of Web Accessibility")?;
    assert_eq!(app.logged_times(ACCESS_CHANGED), 3);
    Ok(())
}

#[test]
fn leaving_the_page_before_choosing_a_space_changes_nothing() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_access(&app, FRONTEND, OPEN_TO_THE_INVITED)?;
    choose(&app, MEMBERS_OF_A_SPACE)?;
    app.until_labelled(ONE_SPACE_NEEDED)?;
    choose(&app, INVITED)?;
    form_where(&app, "the choice taken back", |form| {
        form.access.policy == "invited"
    })?;
    choose(&app, MEMBERS_OF_A_SPACE)?;
    app.until_labelled(ONE_SPACE_NEEDED)?;
    back(&app)?;
    until_button(&app, OPEN_TO_THE_INVITED)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn an_old_room_version_says_why_it_cannot_admit_the_members_of_a_space() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_access(&app, MATRIX_HQ, OPEN_TO_ANYONE)?;
    assert!(!page.access.admits_spaces);
    assert!(!page.access.admits_requests);
    for refused in [ASK_TO_JOIN, MEMBERS_OF_MATRIX] {
        assert_eq!(
            control(&app, RADIO_BUTTON, refused)?.description.as_deref(),
            Some("Room version 6 does not support this")
        );
    }
    let option = control(&app, RADIO_BUTTON, MEMBERS_OF_MATRIX)?;
    app.golden_of("version", CARD)?;
    app.click_element(&option)?;
    app.key(TAB)?;
    ringed(&app, ANYONE)?;
    app.key(UP)?;
    ringed(&app, MEMBERS_OF_MATRIX)?;
    app.key(ENTER)?;
    app.op(Op::ChooseRoomAccess {
        room_id: None,
        policy: "spaces".to_owned(),
    })?;
    app.until_handled("the choice refused", "ChooseRoomAccess")?;
    assert_eq!(app.handled_times("ChooseRoomAccess"), 1);
    assert_eq!(until_page(&app, ACCESS)?.access.policy, "anyone");
    choose(&app, INVITED)?;
    form_where(&app, "an invite needed", |form| {
        form.access.policy == "invited" && !form.access.busy
    })?;
    assert_eq!(app.logged_times(ACCESS_CHANGED), 1);
    Ok(())
}

#[test]
fn a_rule_not_offered_is_named_until_you_choose_another() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_access(&app, LINUX, "Who can join: Custom")?;
    assert_eq!(page.access.policy, "other");
    control(&app, RADIO_BUTTON, "Custom")?;
    choose(&app, ANYONE)?;
    form_where(&app, "the room open to anyone", |form| {
        form.access.policy == "anyone" && !form.access.busy
    })?;
    assert_eq!(controls(&app, RADIO_BUTTON, &["Custom"])?, 0);
    Ok(())
}

#[test]
fn people_can_be_let_ask_to_join() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_access(&app, MUSIC, OPEN_TO_REQUESTS)?;
    assert_eq!(page.access.policy, "asking");
    assert_eq!(page.access.others_ask, None);
    until_checked(&app, ASK_TO_JOIN)?;
    choose(&app, INVITED)?;
    form_where(&app, "an invite needed", |form| {
        form.access.policy == "invited" && !form.access.busy
    })?;
    choose(&app, ASK_TO_JOIN)?;
    form_where(&app, "people let ask again", |form| {
        form.access.policy == "asking" && !form.access.busy
    })?;
    back(&app)?;
    until_button(&app, OPEN_TO_REQUESTS)?;
    assert_eq!(app.logged_times(ACCESS_CHANGED), 2);
    Ok(())
}

#[test]
fn others_can_ask_where_the_members_of_a_space_just_join() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_access(&app, CATS, OPEN_TO_THE_INVITED)?;
    assert_eq!(controls(&app, SWITCH, &[OTHERS_CAN_ASK])?, 0);
    choose(&app, MEMBERS_OF_SOCIAL)?;
    let members = admits(&app, &[SPACE_SOCIAL])?;
    assert_eq!(members.access.others_ask, Some(false));
    flip(&app, OTHERS_CAN_ASK)?;
    let wider = form_where(&app, "others let ask", |form| {
        form.access.others_ask == Some(true) && !form.access.busy
    })?;
    assert_eq!(wider.access.policy, "spaces");
    assert_eq!(admitted(&wider), [SPACE_SOCIAL]);
    app.golden_of("others", CARD)?;
    back(&app)?;
    until_button(&app, "Who can join: Members of Social")?;
    press(&app, "Who can join: Members of Social")?;
    flip(&app, OTHERS_CAN_ASK)?;
    form_where(&app, "only the members again", |form| {
        form.access.others_ask == Some(false) && !form.access.busy
    })?;
    assert_eq!(app.logged_times(ACCESS_CHANGED), 3);
    Ok(())
}

#[test]
fn a_version_that_knows_requests_but_not_beside_spaces_says_so() -> Outcome {
    let access = json!({
        "join_rule": "restricted",
        "allowed": [SPACE_SOCIAL],
        "version": "9",
    });
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .fixture(demo_data_admitting(CATS, &access)?)
            .window(width, height),
    )?;
    let page = open_access(&app, CATS, "Who can join: Members of Social")?;
    assert!(page.access.admits_requests && !page.access.admits_requests_beside_spaces);
    assert!(control(&app, RADIO_BUTTON, ASK_TO_JOIN)?.enabled);
    let others = control(&app, SWITCH, OTHERS_CAN_ASK)?;
    assert!(!others.enabled);
    app.click_element(&others)?;
    app.op(Op::LetOthersAsk {
        room_id: None,
        others_ask: true,
    })?;
    past_a_harmless_command(&app)?;
    assert!(changes_sent(&app).is_empty());
    app.golden_of("version-nine", CARD)
}

#[test]
fn letting_others_ask_that_is_refused_goes_back() -> Outcome {
    let access = json!({ "join_rule": "restricted", "allowed": [SPACE_SOCIAL] });
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "access-fails")
            .fixture(demo_data_admitting(CATS, &access)?)
            .window(width, height),
    )?;
    open_access(&app, CATS, "Who can join: Members of Social")?;
    flip(&app, OTHERS_CAN_ASK)?;
    let after = refused(&app, "room-access-change-failed")?;
    assert_eq!(after.access.others_ask, Some(false));
    Ok(())
}

#[test]
fn the_spaces_are_listed_by_name() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_access(&app, DESIGN, "Who can join: Members of Design")?;
    assert_eq!(space_names(&page), [Some("Design"), Some(WEB)]);
    Ok(())
}

#[test]
fn a_space_you_are_not_in_is_listed_by_its_id_and_kept() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_access(&app, DEVOPS, "Who can join: Members of 2 spaces")?;
    assert_eq!(space_names(&page), [Some("Infra"), Some(MATRIX), None]);
    control(&app, SWITCH, SPACE_YOU_ARE_NOT_IN)?;
    flip(&app, MATRIX)?;
    let wider = form_where(&app, "a third space", |form| {
        !form.access.busy && admitted(form).len() == 3
    })?;
    assert!(admitted(&wider).contains(&SPACE_MATRIX));
    flip(&app, SPACE_YOU_ARE_NOT_IN)?;
    let narrower = form_where(&app, "two spaces again", |form| {
        !form.access.busy && admitted(form).len() == 2
    })?;
    assert!(!admitted(&narrower).contains(&SPACE_YOU_ARE_NOT_IN));
    control(&app, SWITCH, SPACE_YOU_ARE_NOT_IN).map(drop)
}

#[test]
fn a_room_for_one_space_you_are_not_in_says_which_space_it_is() -> Outcome {
    let access = json!({ "join_rule": "restricted", "allowed": [SPACE_YOU_ARE_NOT_IN] });
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .fixture(demo_data_admitting(SQUARE, &access)?)
            .window(width, height),
    )?;
    open_access(&app, SQUARE, "Who can join: Members of a space")?;
    let only = control(&app, SWITCH, SPACE_YOU_ARE_NOT_IN)?;
    assert_eq!(only.description.as_deref(), Some(ONE_SPACE_NEEDED));
    flip(&app, SPACE_YOU_ARE_NOT_IN)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("AdmitSpace"), 0);
    Ok(())
}

#[test]
fn a_refused_change_goes_back_and_the_page_says_so() -> Outcome {
    let app = launch(SHEET_WINDOW, "access-fails")?;
    open_access(&app, RUST, OPEN_TO_ANYONE)?;
    choose(&app, INVITED)?;
    let after = refused(&app, "room-access-change-failed")?;
    assert_eq!(after.page_error.detail, RUST_NAME);
    assert_eq!(after.access.policy, "anyone");
    app.until_labelled("Could not change who can join Rust Programming")?;
    take_the_pointer_away(&app)?;
    app.golden_of("refused", CARD)?;

    back(&app)?;
    press(&app, OPEN_TO_ANYONE)?;
    let again = until_page(&app, ACCESS)?;
    assert_eq!(again.page_error.kind, "none");
    assert_eq!(app.view()?.toast.kind, "none");
    Ok(())
}

#[test]
fn a_change_refused_once_its_page_is_closed_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,access-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    open_access(&app, RUST, OPEN_TO_ANYONE)?;
    choose(&app, INVITED)?;
    form_where(&app, "the change on its way", |form| form.access.busy)?;
    back(&app)?;
    until_button(&app, OPEN_TO_THE_INVITED)?;
    app.until_logged("the refusal", AT_ONCE_REFUSED)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "room-access-change-failed").then(|| view.clone())
    })?;
    assert_eq!(toasted.toast.detail.as_deref(), Some(RUST_NAME));
    until_button(&app, OPEN_TO_ANYONE).map(drop)
}

#[test]
fn a_change_the_room_never_shows_stays_on_its_way_and_the_form_still_closes() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_access(&app, RUST, OPEN_TO_ANYONE)?;
    choose(&app, INVITED)?;
    app.until_logged("the change accepted", ACCESS_CHANGED)?;
    choose(&app, MEMBERS_OF_RUST)?;
    past_a_harmless_command(&app)?;
    let waiting = until_page(&app, ACCESS)?;
    assert!(waiting.access.busy);
    assert_eq!(waiting.access.policy, "invited");
    assert_eq!(app.handled_times("ChooseRoomAccess"), 1);
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    app.key(ESCAPE)?;
    let closed = until_closed(&app)?;
    assert!(closed.room_info.open);
    assert_eq!(edit(&app, RUST)?.access.policy, "anyone");
    Ok(())
}

#[test]
fn without_permission_both_pages_show_their_values_and_change_nothing() -> Outcome {
    let app = launch(SHEET_WINDOW, "only-topic")?;
    open_access(&app, RUST, OPEN_TO_ANYONE)?;
    app.until_labelled(WHO_CAN_JOIN_IS_NOT_YOURS)?;
    choose(&app, INVITED)?;
    app.key(TAB)?;
    ringed(&app, BACK)?;
    back(&app)?;

    press(&app, THREE_ADDRESSES)?;
    until_addresses(&app)?;
    app.until_labelled(ADDRESSES_ARE_NOT_YOURS)?;
    app.golden_of("addresses", CARD)?;
    flip(&app, LISTED)?;
    assert!(shown_buttons(&app, &format!("Remove {MAIN}"))?.is_empty());
    assert!(shown_buttons(&app, &format!("Make {OWN} the main address"))?.is_empty());
    app.op(Op::ChooseRoomAccess {
        room_id: None,
        policy: "invited".to_owned(),
    })?;
    app.op(Op::RemoveRoomAddress {
        room_id: None,
        address: OWN.to_owned(),
    })?;
    app.op(Op::ListRoomInDirectory {
        room_id: None,
        listed: false,
    })?;
    app.until_handled("all three refused", "ListRoomInDirectory")?;
    let unchanged = until_addresses(&app)?;
    assert!(!unchanged.access.busy && !unchanged.addresses.busy);
    assert!(unchanged.addresses.listing.listed && !unchanged.addresses.listing.busy);
    assert_eq!(app.handled_times("ChooseRoomAccess"), 1);
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn an_added_address_is_created_then_published_and_the_field_is_ready_for_the_next() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_form(&app, RUST)?;
    press(&app, THREE_ADDRESSES)?;
    let loading = until_page(&app, ADDRESSES)?;
    assert_eq!(loading.addresses.status, "loading");
    assert_eq!(
        standings(&loading),
        [(MAIN, "main"), (OWN, "published"), (FOREIGN, "published")]
    );
    let page = until_addresses(&app)?;
    assert_eq!(
        standings(&page),
        [
            (MAIN, "main"),
            (OWN, "published"),
            (FOREIGN, "published"),
            (UNPUBLISHED, "unpublished"),
        ]
    );
    assert!(page.addresses.listing.listed);
    ringed(&app, BACK)?;
    app.golden_of("addresses", CARD)?;

    type_address(&app, "rustaceans")?;
    press(&app, ADD)?;
    let adding = form_where(&app, "the address on its way", |form| form.addresses.adding)?;
    assert_eq!(standings(&adding).len(), 4);
    assert!(field(&app, NEW_ADDRESS)?.read_only);
    settled(
        &app,
        "the new address",
        &[
            (MAIN, "main"),
            (OWN, "published"),
            (FOREIGN, "published"),
            (UNPUBLISHED, "unpublished"),
            (NEW, "published"),
        ],
    )?;
    until_typed(&app, NEW_ADDRESS, "")?;
    ringed(&app, NEW_ADDRESS)?;
    assert_eq!(changes_sent(&app), [ADDRESS_CREATED, PUBLISHED_CHANGED]);
    back(&app)?;
    until_button(&app, "Addresses: 4").map(drop)
}

#[test]
fn the_first_address_of_a_room_becomes_its_main_one() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_addresses(&app, MUSIC, NO_ADDRESSES)?;
    app.until_labelled("No addresses")?;
    type_address(&app, "music")?;
    app.key(TAB)?;
    press(&app, ADD)?;
    settled(&app, "its first address", &[("#music:matrix.org", "main")])?;
    back(&app)?;
    press(&app, CANCEL)?;
    let closed = until_closed(&app)?;
    assert_eq!(info_alias(&closed), Some("#music:matrix.org"));
    Ok(())
}

#[test]
fn a_taken_or_unusable_address_is_refused_and_stays_in_the_field() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    type_address(&app, "not an address")?;
    press(&app, ADD)?;
    refused(&app, "room-address-unusable")?;
    app.until_labelled("An address can only use letters, digits and . _ = - +")?;
    assert_eq!(typed(&app, NEW_ADDRESS)?, "not an address");
    ringed(&app, NEW_ADDRESS)?;

    type_address(&app, "matrix")?;
    app.key(ENTER)?;
    let taken = refused(&app, "room-address-taken")?;
    assert_eq!(taken.page_error.detail, "#matrix:matrix.org");
    assert_eq!(typed(&app, NEW_ADDRESS)?, "matrix");
    assert!(changes_sent(&app).is_empty());

    type_address(&app, "rustaceans")?;
    app.key(ENTER)?;
    let added = form_where(&app, "the new address", |form| {
        form.addresses.added == 1 && !form.addresses.busy
    })?;
    assert_eq!(added.page_error.kind, "none");
    Ok(())
}

#[test]
fn an_address_the_homeserver_refuses_or_the_room_does_not_publish_says_which_it_is() -> Outcome {
    let app = launch(SHEET_WINDOW, "address-refused")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    type_address(&app, "rustaceans")?;
    press(&app, ADD)?;
    let after = refused(&app, "room-address-refused")?;
    assert_eq!(after.page_error.detail, NEW);
    assert_eq!(standings(&after).len(), 4);
    assert_eq!(typed(&app, NEW_ADDRESS)?, "rustaceans");
    drop(app);

    let app = launch(SHEET_WINDOW, "publish-fails")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    type_address(&app, "rustaceans")?;
    press(&app, ADD)?;
    let after = refused(&app, "room-address-publish-failed")?;
    assert_eq!(after.page_error.detail, NEW);
    assert_eq!(standings(&after).last(), Some(&(NEW, "unpublished")));
    until_typed(&app, NEW_ADDRESS, "")?;
    press(&app, &format!("Make {OWN} the main address"))?;
    let after = refused(&app, "main-address-change-failed")?;
    assert_eq!(standings(&after).first(), Some(&(MAIN, "main")));
    press(&app, &format!("Remove {OWN}"))?;
    refused(&app, "room-address-remove-failed")?;
    assert_eq!(changes_sent(&app), [ADDRESS_CREATED]);
    Ok(())
}

#[test]
fn an_unpublished_address_is_published_beside_the_main_one() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    type_address(&app, "half typed")?;
    press(&app, &format!("Publish {UNPUBLISHED}"))?;
    settled(
        &app,
        "the old address published",
        &[
            (MAIN, "main"),
            (OWN, "published"),
            (FOREIGN, "published"),
            (UNPUBLISHED, "published"),
        ],
    )?;
    assert_eq!(typed(&app, NEW_ADDRESS)?, "half typed");
    assert_eq!(changes_sent(&app), [PUBLISHED_CHANGED]);
    Ok(())
}

#[test]
fn another_main_address_is_the_one_the_room_info_shows_and_links_to() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    press(&app, &format!("Make {OWN} the main address"))?;
    let changing = form_where(&app, "the change on its way", |form| form.addresses.busy)?;
    let expected = [
        (MAIN, "published"),
        (OWN, "main"),
        (FOREIGN, "published"),
        (UNPUBLISHED, "unpublished"),
    ];
    assert_eq!(standings(&changing), expected);
    settled(&app, "another main address", &expected)?;
    back(&app)?;
    press(&app, CANCEL)?;
    let closed = until_closed(&app)?;
    assert_eq!(info_alias(&closed), Some(OWN));
    app.until("a link to the new main address", |view| {
        view.room_info
            .link
            .as_deref()
            .is_some_and(|link| link.contains("rustlang"))
            .then_some(())
    })
}

#[test]
fn removing_unpublishes_and_deletes_only_what_your_homeserver_has() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    press(&app, &format!("Remove {UNPUBLISHED}"))?;
    let rest = [(MAIN, "main"), (OWN, "published"), (FOREIGN, "published")];
    settled(&app, "the unpublished one gone", &rest)?;
    assert_eq!(changes_sent(&app), [ADDRESS_DELETED]);

    press(&app, &format!("Remove {FOREIGN}"))?;
    settled(&app, "the foreign one gone", &rest[..2])?;
    assert_eq!(app.logged_times(PUBLISHED_CHANGED), 1);
    assert_eq!(app.logged_times(ADDRESS_DELETED), 1);

    press(&app, &format!("Remove {OWN}"))?;
    settled(&app, "your own one gone", &rest[..1])?;
    assert_eq!(app.logged_times(PUBLISHED_CHANGED), 2);
    assert_eq!(app.logged_times(ADDRESS_DELETED), 2);

    press(&app, &format!("Remove {MAIN}"))?;
    settled(&app, "no address left", &[])?;
    app.until_labelled("No addresses")?;
    back(&app)?;
    until_button(&app, NO_ADDRESSES)?;
    press(&app, CANCEL)?;
    assert_eq!(info_alias(&until_closed(&app)?), None);
    Ok(())
}

#[test]
fn an_address_that_could_not_be_deleted_stays_unpublished() -> Outcome {
    let app = launch(SHEET_WINDOW, "removal-fails")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    press(&app, &format!("Remove {OWN}"))?;
    let after = refused(&app, "room-address-remove-failed")?;
    assert_eq!(after.page_error.detail, OWN);
    settled(
        &app,
        "the address kept, no longer published",
        &[
            (MAIN, "main"),
            (OWN, "unpublished"),
            (FOREIGN, "published"),
            (UNPUBLISHED, "unpublished"),
        ],
    )
    .map(drop)
}

#[test]
fn the_directory_lists_the_room_or_says_that_it_does_not_allow_it() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    flip(&app, LISTED)?;
    let changing = form_where(&app, "the listing on its way", |form| {
        form.addresses.listing.busy
    })?;
    assert!(!changing.addresses.listing.listed);
    flip(&app, LISTED)?;
    form_where(&app, "the room no longer listed", |form| {
        !form.addresses.listing.busy && !form.addresses.listing.listed
    })?;
    assert_eq!(app.handled_times("ListRoomInDirectory"), 1);
    assert_eq!(changes_sent(&app), [LISTING_CHANGED]);
    drop(app);

    let app = launch(SHEET_WINDOW, "listing-refused")?;
    open_addresses(&app, MUSIC, NO_ADDRESSES)?;
    flip(&app, LISTED)?;
    let after = refused(&app, "directory-listing-refused")?;
    assert!(!after.addresses.listing.listed && !after.addresses.listing.busy);
    app.until_labelled("Your homeserver does not allow listing music 🎵 in its directory")
        .map(drop)
}

#[test]
fn addresses_that_did_not_load_are_asked_for_again() -> Outcome {
    let app = launch(SHEET_WINDOW, "addresses-fail")?;
    open_form(&app, RUST)?;
    press(&app, THREE_ADDRESSES)?;
    let failed = form_where(&app, "the addresses not loaded", |form| {
        form.addresses.status == "failed"
    })?;
    assert_eq!(standings(&failed).len(), 3);
    app.until_labelled("Could not load the addresses on matrix.org")?;
    assert_eq!(controls(&app, SWITCH, &[LISTED])?, 0);
    app.golden_of("failed", CARD)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, NEW_ADDRESS)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, RETRY)?;
    app.key(ENTER)?;
    let page = until_addresses(&app)?;
    assert_eq!(standings(&page).len(), 4);
    ringed(&app, NEW_ADDRESS)?;
    control(&app, SWITCH, LISTED).map(drop)
}

#[test]
fn addresses_read_before_a_change_do_not_take_it_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "addresses-late")?;
    open_form(&app, RUST)?;
    press(&app, THREE_ADDRESSES)?;
    until_page(&app, ADDRESSES)?;
    press(&app, &format!("Remove {OWN}"))?;
    until_addresses(&app)?;
    settled(
        &app,
        "the removed address gone",
        &[
            (MAIN, "main"),
            (FOREIGN, "published"),
            (UNPUBLISHED, "unpublished"),
        ],
    )?;
    app.until_logged_times("the addresses loaded once", ADDRESSES_LOADED, 1)?;

    back(&app)?;
    press(&app, TWO_ADDRESSES)?;
    until_page(&app, ADDRESSES)?;
    flip(&app, LISTED)?;
    app.until_logged_times("the addresses loaded again", ADDRESSES_LOADED, 2)?;
    past_a_harmless_command(&app)?;
    let page = form_where(&app, "the listing settled", |form| {
        !form.addresses.listing.busy
    })?;
    assert!(!page.addresses.listing.listed);
    Ok(())
}

#[test]
fn by_keyboard_a_page_opens_on_the_way_back_and_closes_on_its_row() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_form(&app, RUST)?;
    ringed(&app, NAME)?;
    app.key(TAB)?;
    app.key(TAB)?;
    ringed(&app, OPEN_TO_ANYONE)?;
    app.key(ENTER)?;
    until_page(&app, ACCESS)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, ANYONE)?;
    app.key(UP)?;
    ringed(&app, MEMBERS_OF_RUST)?;
    assert_eq!(until_page(&app, ACCESS)?.access.policy, "anyone");
    app.key(ENTER)?;
    admits(&app, &[SPACE_RUST])?;
    ringed(&app, MEMBERS_OF_RUST)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, OPEN_TO_RUST)?;
    app.key(TAB)?;
    ringed(&app, THREE_ADDRESSES)?;
    app.key(SPACE)?;
    until_addresses(&app)?;
    ringed(&app, BACK)?;
    app.key(ENTER)?;
    until_page(&app, FORM)?;
    ringed(&app, THREE_ADDRESSES)
}

#[test]
fn by_keyboard_a_space_keeps_the_focus_as_it_becomes_the_only_one() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_access(&app, FRONTEND, OPEN_TO_THE_INVITED)?;
    app.key(TAB)?;
    ringed(&app, INVITED)?;
    app.key(DOWN)?;
    ringed(&app, ASK_TO_JOIN)?;
    app.key(DOWN)?;
    ringed(&app, MEMBERS_OF_A_SPACE)?;
    app.key(ENTER)?;
    app.until_labelled(ONE_SPACE_NEEDED)?;
    app.key(TAB)?;
    ringed(&app, WEB)?;
    app.key(SPACE)?;
    admits(&app, &[SPACE_RUST_WEB])?;
    ringed(&app, WEB)?;
    app.key(TAB)?;
    ringed(&app, WEB_ACCESSIBILITY)
}

#[test]
fn by_keyboard_the_focus_survives_every_address_that_changes_or_goes() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_addresses(&app, RUST, THREE_ADDRESSES)?;
    ringed(&app, BACK)?;
    for stop in [
        format!("Remove {MAIN}"),
        format!("Make {OWN} the main address"),
    ] {
        app.key(TAB)?;
        ringed(&app, &stop)?;
    }
    app.key(ENTER)?;
    ringed(&app, &format!("Remove {OWN}"))?;
    form_where(&app, "another main address", |form| {
        !form.addresses.busy && standings(form).contains(&(OWN, "main"))
    })?;
    ringed(&app, &format!("Remove {OWN}"))?;
    app.key(ENTER)?;
    ringed(&app, NEW_ADDRESS)?;
    form_where(&app, "one address fewer", |form| {
        !form.addresses.busy && standings(form).len() == 3
    })?;
    app.type_text("rustaceans")?;
    app.key(TAB)?;
    ringed(&app, ADD)?;
    app.key(SPACE)?;
    ringed(&app, NEW_ADDRESS)?;
    form_where(&app, "the new address", |form| {
        !form.addresses.busy && standings(form).len() == 4
    })?;
    until_typed(&app, NEW_ADDRESS, "")?;
    app.key(TAB)?;
    ringed(&app, LISTED)?;
    app.key(SPACE)?;
    form_where(&app, "the room no longer listed", |form| {
        !form.addresses.listing.listed && !form.addresses.listing.busy
    })?;
    ringed(&app, LISTED)
}

#[test]
fn in_the_pane_a_page_waits_for_its_room_and_leaves_the_composer_its_keyboard() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, RUST)?;
    edit(&app, RUST)?;
    app.focus_composer()?;
    press(&app, THREE_ADDRESSES)?;
    until_addresses(&app)?;
    app.focus_composer()?;
    type_address(&app, "half typed")?;

    app.select_room(MATRIX_HQ)?;
    until_button(&app, EDIT_ROOM)?;
    assert!(shown_buttons(&app, BACK)?.is_empty());
    app.select_room(RUST)?;
    until_button(&app, BACK)?;
    until_typed(&app, NEW_ADDRESS, "half typed")?;
    app.golden_of("pane", PANE)?;

    control(&app, SWITCH, LISTED)?;
    app.click_element(&field(&app, NEW_ADDRESS)?)?;
    ringed(&app, NEW_ADDRESS)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, THREE_ADDRESSES)?;
    app.key(ESCAPE)?;
    until_closed(&app)?;
    ringed(&app, EDIT_ROOM)
}

#[test]
fn a_space_id_and_an_address_longer_than_their_rows_break_inside_them() -> Outcome {
    let word = word_longer_than_a_line();
    let access = json!({
        "join_rule": "restricted",
        "allowed": [SPACE_RUST, format!("!{word}")],
        "other_aliases": [format!("#{word}:example.org")],
    });
    let (width, height) = WIDE_ENOUGH_FOR_THE_PANE;
    let app = App::launch(
        Demo::new()
            .fixture(demo_data_admitting(RUST, &access)?)
            .window(width, height),
    )?;
    show_pane(&app, RUST)?;
    edit(&app, RUST)?;
    press(&app, "Who can join: Members of 2 spaces")?;
    until_page(&app, ACCESS)?;
    control(&app, SWITCH, &format!("!{word}"))?;
    app.holding_inside("AccessPage", &["Text", "SwitchRow"])?;
    back(&app)?;
    press(&app, TWO_ADDRESSES)?;
    until_addresses(&app)?;
    app.holding_inside("AddressesPage", &["Text", "IconButton"])
        .map(drop)
}

#[test]
fn while_the_form_is_saving_its_pages_stay_closed() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_form(&app, RUST)?;
    fill(&app, NAME, NEW_NAME)?;
    press(&app, SAVE)?;
    app.until_logged("the name accepted", NAME_CHANGED)?;
    press(&app, OPEN_TO_ANYONE)?;
    app.op(Op::ShowRoomEditPage {
        page: ADDRESSES.to_owned(),
    })?;
    app.until_handled("the page refused", "ShowRoomEditPage")?;
    let saving = until_page(&app, FORM)?;
    assert!(saving.saving);
    assert_eq!(app.handled_times("ShowRoomEditPage"), 1);
    Ok(())
}

#[test]
fn a_space_has_the_same_pages_and_escape_steps_back_before_it_cancels() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_space_form(&app, SPACE_RUST)?;
    ringed(&app, NAME)?;
    press(&app, "Addresses: 1")?;
    until_addresses(&app)?;
    ringed(&app, BACK)?;
    let listed = control(&app, SWITCH, LISTED)?;
    assert_eq!(
        listed.description.as_deref(),
        Some("Anyone can find the space by searching there")
    );
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, "Addresses: 1")?;

    press(&app, OPEN_TO_ANYONE)?;
    until_page(&app, ACCESS)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, ANYONE)?;
    app.key(DOWN)?;
    ringed(&app, INVITED)?;
    app.key(ENTER)?;
    form_where(&app, "the space closed", |form| {
        form.access.policy == "invited" && !form.access.busy
    })?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, OPEN_TO_THE_INVITED)?;
    app.key(ESCAPE)?;
    until_closed(&app).map(drop)
}
