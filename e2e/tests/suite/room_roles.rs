use serde_json::json;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{DEPARTURES, Demo, ROOM_EDIT, ROOM_INFO, USER_INFO};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{
    ALEX, BOOK, CATS, KAI, MARCUS, MUSIC, NINA, PRIYA, RUST, SARAH, SPACE_SOCIAL,
};
use u2dm_e2e::key::{DOWN, END, ENTER, ESCAPE, F6, LEFT, RIGHT, SHIFT, SPACE, TAB, UP};
use u2dm_e2e::lookup::plain;
use u2dm_e2e::room_form::{
    AT_ONCE_REFUSED, BACK, CANCEL, CARD, FORM, PANE, ROLE_CHANGED, SHEET_WINDOW,
    WIDE_ENOUGH_FOR_THE_PANE, back, edit, form_where, launch, launch_ranking, menu_row, open_form,
    open_info, open_space_form, past_a_harmless_command, press, refused, show_page, show_pane,
    shown_buttons, tab_to, until_button, until_closed, until_menu_gone, until_page,
};
use u2dm_e2e::sidebar::guards_presses;
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::people::UserInfoDto;
use u2dm_probe::view::rooms::sheets::{RoleMenuDto, RoleRowDto, RoomEditDto};

const ROLES: &str = "roles";
const SEARCH: &str = "Search members";
const MENU_CARD: &str = "RoleMenuCard";
const PROFILE: &str = "SheetCard";
const ROLE: &str = "Role";
const TREAT_BOT: &str = "@treat-bot:example.org";
const GUEST: &str = "@guest-1:demo.local";
const ANOTHER_GUEST: &str = "@guest-10:demo.local";

const ADMIN: &str = "Admin";
const MODERATOR: &str = "Moderator";
const MEMBER: &str = "Member";
const MAKE_ADMIN: &str = "Make admin";
const CHANGE_ROLE: &str = "Change role";
const ROLES_ARE_NOT_YOURS: &str = "You do not have permission to change roles";
const NOBODY_ELSE: &str =
    "You are the only admin. Once you change your role, nobody can manage this room.";
const NO_MATCH: &str = "No member matches your search.";
const ROLE_REFUSED: &str = "failed to change the role";

fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

fn role_of(name: &str, role: &str) -> String {
    format!("Role of {}: {role}", isolated(name))
}

fn show_roles(app: &App) -> Result<RoomEditDto, Failure> {
    show_page(app, ROLES)?;
    until_listed(app)
}

fn open_roles(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    show_roles(app)
}

fn open_roles_of_the_space(app: &App) -> Result<RoomEditDto, Failure> {
    open_space_form(app, SPACE_SOCIAL)?;
    show_roles(app)
}

fn until_listed(app: &App) -> Result<RoomEditDto, Failure> {
    form_where(app, "the members on the roles page", |form| {
        form.page == ROLES && form.roles.status == "ready"
    })
}

fn row<'a>(form: &'a RoomEditDto, user_id: &str) -> Result<&'a RoleRowDto, Failure> {
    form.roles
        .rows
        .iter()
        .find(|row| row.user_id.as_deref() == Some(user_id))
        .ok_or_else(|| Failure::new(format!("{user_id} is not listed")))
}

fn until_role(
    app: &App,
    user_id: &str,
    role: &str,
    standing: &str,
) -> Result<RoomEditDto, Failure> {
    form_where(app, &format!("{user_id} as {role}, {standing}"), |form| {
        row(form, user_id).is_ok_and(|row| {
            row.role.as_deref() == Some(role) && row.standing.as_deref() == Some(standing)
        })
    })
}

fn names(form: &RoomEditDto) -> Vec<String> {
    form.roles
        .rows
        .iter()
        .filter_map(|row| row.name.as_deref())
        .map(plain)
        .collect()
}

fn until_menu(app: &App, user_id: &str) -> Result<RoleMenuDto, Failure> {
    let menu = app.until(&format!("the roles of {user_id}"), |view| {
        view.role_menu
            .clone()
            .filter(|menu| menu.user_id == user_id && menu.only_admin != "checking")
    })?;
    app.until_shown(MENU_CARD)?;
    Ok(menu)
}

fn until_no_menu(app: &App) -> Outcome {
    app.until("the role menu closed", |view| {
        view.role_menu.is_none().then_some(())
    })
}

fn open_menu(app: &App, user_id: &str, button: &str) -> Result<RoleMenuDto, Failure> {
    press(app, button)?;
    until_menu(app, user_id)
}

fn in_menu(app: &App, label: &str) -> Result<Element, Failure> {
    menu_row(app, MENU_CARD, label)
}

fn pick(app: &App, label: &str) -> Outcome {
    app.click_element(&in_menu(app, label)?)
}

fn asked(app: &App, answer: &str) -> Result<String, Failure> {
    app.until_inspected("the question taking presses", |app| {
        Ok((!guards_presses(app)?).then_some(()))
    })?;
    in_menu(app, answer)?
        .description
        .map(|question| plain(&question))
        .ok_or_else(|| Failure::new("the question is not read out"))
}

fn confirm(app: &App, answer: &str) -> Outcome {
    asked(app, answer)?;
    pick(app, answer)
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

fn until_sheet_role(app: &App, role: &str, standing: &str) -> Result<UserInfoDto, Failure> {
    app.until(&format!("{role}, {standing}, in the profile"), |view| {
        let sheet = &view.user_info;
        (sheet.role.as_deref() == Some(role) && sheet.role_standing.as_deref() == Some(standing))
            .then(|| sheet.clone())
    })
}

fn give(app: &App, user_id: &str, role: &str) -> Outcome {
    app.op(Op::GiveRole {
        room_id: None,
        user_id: user_id.to_owned(),
        role: role.to_owned(),
    })
    .map(drop)
}

#[test]
fn an_owner_comes_first_with_a_role_nobody_can_change() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_roles(&app, BOOK)?;
    assert!(page.roles.may_change);
    assert_eq!(page.roles.holders, 3);
    assert_eq!(
        names(&page).get(..3),
        Some(&["Alex", "Nina", "Marcus"].map(str::to_owned)[..])
    );
    let owner = row(&page, ALEX)?;
    assert_eq!(owner.role.as_deref(), Some("owner"));
    assert_eq!(owner.standing.as_deref(), Some("fixed"));
    ringed(&app, BACK)?;
    app.golden_of("owner", CARD)?;

    let button = until_button(&app, &role_of("Alex", "Owner"))?;
    assert!(!button.enabled);
    app.click_element(&button)?;
    assert_eq!(until_sheet(&app, ALEX)?.role.as_deref(), Some("owner"));
    assert!(shown_buttons(&app, ROLE)?.is_empty());
    close_sheet(&app)?;
    app.op(Op::OpenRoleMenu {
        room_id: None,
        user_id: ALEX.to_owned(),
    })?;
    give(&app, ALEX, "member")?;
    app.until_handled("the owner left alone", "GiveRole")?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.view()?.role_menu, None);
    assert!(!app.logged(ROLE_CHANGED));

    assert_eq!(
        open_menu(&app, MARCUS, &role_of("Marcus", MODERATOR))?.offers,
        ["member", "admin"]
    );
    pick(&app, ADMIN)?;
    assert_eq!(asked(&app, MAKE_ADMIN)?, "Make Marcus an admin?");
    pick(&app, MAKE_ADMIN)?;
    until_role(&app, MARCUS, "admin", "changeable")?;
    open_menu(&app, NINA, &role_of("Nina", ADMIN))?;
    pick(&app, MEMBER)?;
    let after = until_role(&app, NINA, "member", "changeable")?;
    assert_eq!(after.roles.holders, 2);
    Ok(())
}

#[test]
fn a_role_is_given_at_once_and_shows_wherever_roles_do() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    let before = open_roles(&app, CATS)?;
    assert_eq!(before.roles.holders, 4);
    open_menu(&app, GUEST, &role_of("Guest 1", MEMBER))?;
    app.golden_of("menu", CARD)?;
    pick(&app, MODERATOR)?;
    until_no_menu(&app)?;
    until_role(&app, GUEST, "moderator", "changing")?;
    let given = until_role(&app, GUEST, "moderator", "changeable")?;
    assert_eq!(given.roles.holders, 5);
    assert_eq!(names(&given), names(&before));
    assert_eq!(app.logged_times(ROLE_CHANGED), 1);

    back(&app)?;
    press(&app, "Roles: 5")?;
    let reopened = until_listed(&app)?;
    assert_eq!(names(&reopened).get(2).map(String::as_str), Some("Kai"));
    assert_eq!(names(&reopened).get(1).map(String::as_str), Some("Guest 1"));
    back(&app)?;
    press(&app, CANCEL)?;
    until_closed(&app)?;
    app.until("the room info listing the moderator", |view| {
        let listed = view.room_info.rows.iter();
        listed
            .filter(|row| row.role.as_deref() == Some("moderator"))
            .any(|row| row.user_id.as_deref() == Some(GUEST))
            .then_some(())
    })
}

#[test]
fn making_an_admin_asks_first_and_says_it_cannot_be_taken_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles(&app, CATS)?;
    let button = role_of("Kai", MODERATOR);
    open_menu(&app, KAI, &button)?;
    pick(&app, ADMIN)?;
    assert_eq!(
        asked(&app, MAKE_ADMIN)?,
        "Make Kai an admin? They will have the same permissions as you, and you cannot take the role back."
    );
    app.golden_of("question", CARD)?;
    pick(&app, CANCEL)?;
    in_menu(&app, ADMIN)?;
    app.double_click(&in_menu(&app, ADMIN)?)?;
    asked(&app, MAKE_ADMIN)?;
    app.key(ESCAPE)?;
    in_menu(&app, ADMIN)?;
    app.key(ESCAPE)?;
    until_no_menu(&app)?;
    until_page(&app, ROLES)?;
    assert!(!app.logged(ROLE_CHANGED));

    open_menu(&app, KAI, &button)?;
    pick(&app, ADMIN)?;
    confirm(&app, MAKE_ADMIN)?;
    until_role(&app, KAI, "admin", "fixed")?;
    let button = until_button(&app, &role_of("Kai", ADMIN))?;
    assert!(!button.enabled);
    app.click_element(&button)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.view()?.role_menu, None);
    Ok(())
}

#[test]
fn lowering_your_own_role_warns_when_nobody_else_manages_the_room() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles(&app, CATS)?;
    let menu = open_menu(&app, ALEX, &role_of("Alex", ADMIN))?;
    assert_eq!(menu.offers, ["member", "moderator"]);
    assert_eq!(menu.only_admin, "yes");
    pick(&app, MEMBER)?;
    assert_eq!(
        asked(&app, CHANGE_ROLE)?,
        format!("Change your role to Member? You cannot change it back yourself. {NOBODY_ELSE}")
    );
    app.golden_of("only-admin", CARD)?;
    pick(&app, CHANGE_ROLE)?;
    let after = until_role(&app, ALEX, "member", "fixed")?;
    assert!(!after.roles.may_change);
    form_where(&app, "the roles no longer yours to change", |form| {
        !form.may_change.iter().any(|setting| setting == ROLES)
    })?;
    app.until_labelled(ROLES_ARE_NOT_YOURS)?;
    assert!(!until_button(&app, &role_of("Kai", MODERATOR))?.enabled);
    app.golden_of("given-away", CARD)
}

#[test]
fn a_role_that_still_manages_the_room_is_taken_without_a_warning() -> Outcome {
    let app = launch_ranking(
        CATS,
        &json!({ ALEX: "admin" }),
        &json!({ "change-roles": 50 }),
    )?;
    open_roles(&app, CATS)?;
    let menu = open_menu(&app, ALEX, &role_of("Alex", ADMIN))?;
    assert_eq!(menu.only_admin, "yes");
    pick(&app, MODERATOR)?;
    assert_eq!(
        asked(&app, CHANGE_ROLE)?,
        "Change your role to Moderator? You cannot change it back yourself."
    );
    pick(&app, CANCEL)?;
    pick(&app, MEMBER)?;
    assert_eq!(
        asked(&app, CHANGE_ROLE)?,
        format!("Change your role to Member? You cannot change it back yourself. {NOBODY_ELSE}")
    );
    Ok(())
}

#[test]
fn others_who_may_change_roles_manage_the_room_without_being_admins() -> Outcome {
    for (kai, required) in [(50, 50), (0, 0)] {
        let app = launch_ranking(
            CATS,
            &json!({ ALEX: "admin", KAI: kai }),
            &json!({ "change-roles": required }),
        )?;
        open_roles(&app, CATS)?;
        let menu = open_menu(&app, ALEX, &role_of("Alex", ADMIN))?;
        assert_eq!(menu.only_admin, "no", "with {required} to change roles");
    }
    Ok(())
}

#[test]
fn your_own_role_waits_until_the_other_admins_are_known() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(DEPARTURES, "slow")
            .pace(1.0)
            .window(width, height),
    )?;
    open_roles(&app, CATS)?;
    for key in [TAB, TAB, RIGHT] {
        app.key(key)?;
    }
    ringed(&app, &role_of("Alex", ADMIN))?;
    app.key(ENTER)?;
    app.until_shown(MENU_CARD)?;
    for key in [DOWN, DOWN, ENTER, UP, ENTER] {
        app.key(key)?;
    }
    assert!(!in_menu(&app, CHANGE_ROLE)?.enabled);
    app.until_inspected("the warning", |app| {
        Ok(asked(app, CHANGE_ROLE)?
            .ends_with(NOBODY_ELSE)
            .then_some(()))
    })?;
    assert!(in_menu(&app, CHANGE_ROLE)?.enabled);
    assert_eq!(app.handled_times("GiveRole"), 0);
    app.key(ENTER)?;
    until_role(&app, ALEX, "member", "fixed").map(drop)
}

#[test]
fn a_refused_role_goes_back_and_the_page_says_whose() -> Outcome {
    let app = launch(SHEET_WINDOW, "role-fails")?;
    open_roles(&app, CATS)?;
    open_menu(&app, KAI, &role_of("Kai", MODERATOR))?;
    pick(&app, MEMBER)?;
    let after = refused(&app, "role-change-failed")?;
    assert_eq!(plain(&after.page_error.detail), "Kai");
    until_role(&app, KAI, "moderator", "changeable")?;
    app.until_labelled("Could not change the role of \u{2068}Kai\u{2069}")?;
    app.golden_of("refused", CARD)?;

    open_menu(&app, ALEX, &role_of("Alex", ADMIN))?;
    pick(&app, MEMBER)?;
    confirm(&app, CHANGE_ROLE)?;
    refused(&app, "own-role-change-failed")?;
    app.until_labelled("Could not change your role")?;
    until_role(&app, ALEX, "admin", "changeable")?;
    assert!(!app.logged(ROLE_CHANGED));
    assert_eq!(app.view()?.toast.kind, "none");
    back(&app)?;
    assert_eq!(until_page(&app, FORM)?.page_error.kind, "none");
    Ok(())
}

#[test]
fn a_role_refused_once_its_page_is_closed_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,role-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    open_roles(&app, CATS)?;
    open_menu(&app, KAI, &role_of("Kai", MODERATOR))?;
    pick(&app, MEMBER)?;
    until_role(&app, KAI, "member", "changing")?;
    back(&app)?;
    app.until_logged("the refusal", ROLE_REFUSED)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "role-change-failed").then(|| view.clone())
    })?;
    assert_eq!(
        toasted.toast.detail.as_deref().map(plain).as_deref(),
        Some("Kai")
    );
    assert!(!app.logged(AT_ONCE_REFUSED));
    Ok(())
}

#[test]
fn a_rooms_roles_are_written_one_at_a_time() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_roles(&app, CATS)?;
    give(&app, GUEST, "moderator")?;
    give(&app, ANOTHER_GUEST, "moderator")?;
    give(&app, GUEST, "admin")?;
    until_role(&app, GUEST, "moderator", "changing")?;
    until_role(&app, ANOTHER_GUEST, "moderator", "changing")?;
    app.until_logged("the first role accepted", ROLE_CHANGED)?;
    app.click_element(&until_button(&app, &role_of("Guest 1", MODERATOR))?)?;
    past_a_harmless_command(&app)?;
    until_role(&app, ANOTHER_GUEST, "moderator", "changing")?;
    assert_eq!(app.view()?.role_menu, None);
    assert_eq!(app.logged_times(ROLE_CHANGED), 1);
    app.golden_of("changing", CARD)
}

#[test]
fn a_level_between_the_roles_is_named_and_kept_until_a_role_is_picked() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_roles(&app, CATS)?;
    assert_eq!(row(&page, PRIYA)?.custom_role, Some(75));
    open_menu(&app, PRIYA, &role_of("Priya", "Custom (75)"))?;
    for role in [ADMIN, MODERATOR, MEMBER] {
        assert!(!in_menu(&app, role)?.checked, "{role} is checked");
    }
    pick(&app, MODERATOR)?;
    let after = form_where(&app, "Priya as a moderator", |form| {
        row(form, PRIYA).is_ok_and(|row| {
            row.custom_role.is_none() && row.standing.as_deref() == Some("changeable")
        })
    })?;
    assert_eq!(row(&after, PRIYA)?.role.as_deref(), Some("moderator"));
    Ok(())
}

#[test]
fn someone_who_left_keeps_their_role_until_it_is_taken() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_roles(&app, CATS)?;
    assert_eq!(row(&page, TREAT_BOT)?.section, "absent");
    let left = app.until_labelled(&format!("{TREAT_BOT}, {MODERATOR}"))?;
    assert!(
        left.iter()
            .any(|row| row.description.as_deref() == Some("Not in this room"))
    );
    open_menu(
        &app,
        TREAT_BOT,
        &format!("Role of {TREAT_BOT}: {MODERATOR}"),
    )?;
    pick(&app, MEMBER)?;
    let taken = until_role(&app, TREAT_BOT, "member", "changeable")?;
    assert_eq!(taken.roles.holders, 3);
    back(&app)?;
    press(&app, "Roles: 3")?;
    assert!(row(&until_listed(&app)?, TREAT_BOT).is_err());
    Ok(())
}

#[test]
fn a_search_lists_only_who_matches_and_is_forgotten_with_the_page() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles(&app, CATS)?;
    app.set_text(SEARCH, "kai")?;
    let found = form_where(&app, "Kai alone", |form| names(form) == ["Kai"])?;
    assert!(!found.roles.has_more);
    app.set_text(SEARCH, "nobody at all")?;
    app.until_labelled(NO_MATCH)?;
    app.golden_of("no-match", CARD)?;
    back(&app)?;
    press(&app, "Roles: 4")?;
    let again = until_listed(&app)?;
    assert!(names(&again).len() > 1);
    let field = app.until_labelled(SEARCH)?;
    assert!(
        field
            .iter()
            .all(|field| field.value.as_deref().is_none_or(str::is_empty))
    );
    Ok(())
}

#[test]
fn the_rest_of_a_large_room_is_listed_as_the_end_comes_near() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let first = open_roles(&app, CATS)?;
    assert!(first.roles.has_more);
    let button = until_button(&app, &role_of("Kai", MODERATOR))?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("PageEditedMembers"), 0);
    app.scroll_over(&button, 0.0, -4000.0)?;
    let whole = form_where(&app, "everyone listed", |form| !form.roles.has_more)?;
    assert!(whole.roles.rows.len() > first.roles.rows.len());
    assert_eq!(whole.roles.pages_landed, first.roles.pages_landed + 1);
    Ok(())
}

#[test]
fn a_list_that_failed_to_load_is_asked_for_again() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_INFO, "roster-fails")
            .window(width, height),
    )?;
    open_space_form(&app, SPACE_SOCIAL)?;
    show_page(&app, ROLES)?;
    form_where(&app, "a list that failed to load", |form| {
        form.roles.status == "failed"
    })?;
    app.until_labelled("Could not load the members of this space.")?;
    for key in [TAB, TAB] {
        app.key(key)?;
    }
    ringed(&app, "Retry")?;
    app.key(ENTER)?;
    let page = until_listed(&app)?;
    assert_eq!(row(&page, KAI)?.role.as_deref(), Some("moderator"));
    ringed(&app, BACK)
}

#[test]
fn without_permission_the_roles_are_listed_and_fixed() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_roles(&app, MUSIC)?;
    assert!(!page.roles.may_change);
    assert!(
        page.roles
            .rows
            .iter()
            .all(|row| row.standing.as_deref() != Some("changeable"))
    );
    app.until_labelled(ROLES_ARE_NOT_YOURS)?;
    app.golden_of("not-yours", CARD)?;
    give(&app, KAI, "moderator")?;
    app.until_handled("the role refused", "GiveRole")?;
    past_a_harmless_command(&app)?;
    assert!(!app.logged(ROLE_CHANGED));
    Ok(())
}

#[test]
fn the_menu_goes_with_the_page_it_was_opened_from() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles(&app, CATS)?;
    open_menu(&app, KAI, &role_of("Kai", MODERATOR))?;
    app.op(Op::ShowRoomEditPage {
        page: FORM.to_owned(),
    })?;
    until_no_menu(&app)?;
    until_menu_gone(&app, MENU_CARD)
}

#[test]
fn the_menu_goes_when_another_room_opens_behind_it() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    show_roles(&app)?;
    open_menu(&app, KAI, &role_of("Kai", MODERATOR))?;
    app.select_room(RUST)?;
    until_no_menu(&app)?;
    until_menu_gone(&app, MENU_CARD)?;
    app.select_room(CATS)?;
    until_button(&app, &role_of("Kai", MODERATOR))?;
    until_menu_gone(&app, MENU_CARD)
}

#[test]
fn a_profile_offers_the_same_roles() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_info(&app, CATS)?;
    app.op(Op::OpenUserInfo {
        user_id: KAI.to_owned(),
    })?;
    let sheet = until_sheet(&app, KAI)?;
    assert_eq!(sheet.room_id.as_deref(), Some(CATS));
    assert_eq!(sheet.role_standing.as_deref(), Some("changeable"));
    let row = until_button(&app, ROLE)?;
    assert_eq!(row.description.as_deref(), Some(MODERATOR));
    press(&app, ROLE)?;
    until_menu(&app, KAI)?;
    app.golden("profile-menu")?;
    pick(&app, MEMBER)?;
    until_sheet_role(&app, "member", "changing")?;
    until_sheet_role(&app, "member", "changeable")?;
    assert_eq!(app.logged_times(ROLE_CHANGED), 1);
    press(&app, ROLE)?;
    until_menu(&app, KAI)?;
    pick(&app, ADMIN)?;
    confirm(&app, MAKE_ADMIN)?;
    let sheet = until_sheet_role(&app, "admin", "fixed")?;
    assert!(!sheet.may_kick && !sheet.may_ban);
    assert!(!until_button(&app, ROLE)?.enabled);
    Ok(())
}

#[test]
fn a_role_refused_while_the_profile_is_open_is_told_there() -> Outcome {
    let app = launch(SHEET_WINDOW, "role-fails")?;
    open_roles(&app, CATS)?;
    app.op(Op::OpenMemberInfo {
        room_id: Some(CATS.to_owned()),
        user_id: KAI.to_owned(),
    })?;
    until_sheet(&app, KAI)?;
    press(&app, ROLE)?;
    until_menu(&app, KAI)?;
    pick(&app, MEMBER)?;
    let told = app.until("the refusal on the profile", |view| {
        (view.user_info.error.kind == "role-change-failed").then(|| view.clone())
    })?;
    assert_eq!(
        told.room_edit.map(|form| form.page_error.kind),
        Some("none".to_owned())
    );
    until_sheet_role(&app, "moderator", "changeable").map(drop)
}

#[test]
fn your_own_profile_changes_your_role_too() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, CATS)?;
    app.op(Op::OpenUserInfo {
        user_id: ALEX.to_owned(),
    })?;
    assert!(until_sheet(&app, ALEX)?.is_self);
    press(&app, ROLE)?;
    until_menu(&app, ALEX)?;
    pick(&app, MODERATOR)?;
    confirm(&app, CHANGE_ROLE)?;
    until_sheet_role(&app, "moderator", "fixed").map(drop)
}

#[test]
fn a_profile_offers_no_role_where_you_cannot_change_any_or_they_are_not_there() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(USER_INFO, "departed")
            .window(width, height),
    )?;
    for (room_id, user_id) in [(MUSIC, KAI), (BOOK, NINA), (CATS, GUEST), (RUST, SARAH)] {
        app.select_room(room_id)?;
        app.op(Op::OpenUserInfo {
            user_id: user_id.to_owned(),
        })?;
        let sheet = until_sheet(&app, user_id)?;
        let shown = !shown_buttons(&app, ROLE)?.is_empty();
        let offered = sheet.role_standing.as_deref() == Some("changeable");
        assert_eq!(shown, offered, "{user_id} in {room_id}");
        assert_eq!(
            offered,
            (room_id, user_id) == (BOOK, NINA),
            "{user_id} in {room_id}"
        );
        close_sheet(&app)?;
    }
    Ok(())
}

#[test]
fn a_space_lists_its_own_roles_and_a_profile_opened_there_acts_on_it() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles_of_the_space(&app)?;
    let menu = open_menu(&app, ALEX, &role_of("Alex", ADMIN))?;
    assert!(menu.is_space);
    assert_eq!(menu.only_admin, "no");
    app.double_click(&in_menu(&app, MODERATOR)?)?;
    assert_eq!(
        asked(&app, CHANGE_ROLE)?,
        "Change your role to Moderator? You cannot change it back yourself."
    );
    assert_eq!(app.handled_times("GiveRole"), 0);
    app.key(ESCAPE)?;
    app.key(ESCAPE)?;
    until_no_menu(&app)?;

    app.click(&format!("{}, {KAI}, {MODERATOR}", isolated("Kai")))?;
    let sheet = until_sheet(&app, KAI)?;
    assert_eq!(sheet.room_id.as_deref(), Some(SPACE_SOCIAL));
    until_button(&app, "Remove from space")?;
    until_button(&app, "Ban from space")?;
    app.golden("space-profile")?;
    press(&app, ROLE)?;
    until_menu(&app, KAI)?;
    pick(&app, MEMBER)?;
    until_sheet_role(&app, "member", "changeable")?;
    press(&app, "Remove from space")?;
    app.until_labelled("Remove \u{2068}Kai\u{2069} from this space?")?;
    press(&app, CANCEL)?;
    close_sheet(&app)?;
    let page = until_page(&app, ROLES)?;
    assert_eq!(page.roles.holders, 2);
    assert_eq!(row(&page, KAI)?.role.as_deref(), Some("member"));
    Ok(())
}

#[test]
fn by_keyboard_a_member_of_a_space_opens_and_gets_the_focus_back() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles_of_the_space(&app)?;
    ringed(&app, BACK)?;
    let sarah = format!("{}, {SARAH}, {ADMIN}", isolated("Sarah Chen"));
    for key in [TAB, TAB, DOWN] {
        app.key(key)?;
    }
    ringed(&app, &sarah)?;
    app.key(ENTER)?;
    until_sheet(&app, SARAH)?;
    close_sheet(&app)?;
    ringed(&app, &sarah)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, "Roles: 3")
}

#[test]
fn by_keyboard_rows_and_their_roles_are_walked_apart() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_roles(&app, CATS)?;
    let alex = format!("{}, {ALEX}, {ADMIN}", isolated("Alex"));
    let kai = format!("{}, {KAI}, {MODERATOR}", isolated("Kai"));
    let (alex_role, kai_role) = (role_of("Alex", ADMIN), role_of("Kai", MODERATOR));
    ringed(&app, BACK)?;
    app.key(TAB)?;
    app.key(TAB)?;
    ringed(&app, &alex)?;
    app.key(DOWN)?;
    ringed(&app, &kai)?;
    app.key(RIGHT)?;
    ringed(&app, &kai_role)?;
    app.key(UP)?;
    ringed(&app, &alex_role)?;
    app.key(LEFT)?;
    ringed(&app, &alex)?;
    app.key(TAB)?;
    ringed(&app, &alex_role)?;
    app.key(DOWN)?;
    ringed(&app, &kai_role)?;
    app.chord(&[SHIFT], TAB)?;
    ringed(&app, &kai)?;

    app.key(ENTER)?;
    until_sheet(&app, KAI)?;
    close_sheet(&app)?;
    ringed(&app, &kai)?;
    app.key(END)?;
    form_where(&app, "everyone listed", |form| !form.roles.has_more)?;
    app.key(END)?;
    ringed(
        &app,
        &format!("{}, {SARAH}, {MEMBER}", isolated("Sarah Chen")),
    )
}

#[test]
fn by_keyboard_a_role_is_picked_and_its_button_keeps_the_focus() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_roles(&app, CATS)?;
    for key in [TAB, TAB, DOWN, RIGHT] {
        app.key(key)?;
    }
    ringed(&app, &role_of("Kai", MODERATOR))?;
    app.key(ENTER)?;
    until_menu(&app, KAI)?;
    ringed(&app, MODERATOR)?;
    app.key(DOWN)?;
    ringed(&app, MEMBER)?;
    app.key(UP)?;
    app.key(UP)?;
    ringed(&app, ADMIN)?;
    app.key(ENTER)?;
    ringed(&app, CANCEL)?;
    app.key(DOWN)?;
    ringed(&app, MAKE_ADMIN)?;
    app.key(UP)?;
    app.key(SPACE)?;
    ringed(&app, ADMIN)?;
    app.key(DOWN)?;
    app.key(DOWN)?;
    app.key(SPACE)?;
    until_no_menu(&app)?;
    until_role(&app, KAI, "member", "changing")?;
    ringed(&app, &role_of("Kai", MEMBER))?;
    until_role(&app, KAI, "member", "changeable")?;
    announced(&app, "Role of Kai: Member")?;
    ringed(&app, &role_of("Kai", MEMBER))?;
    app.key(ENTER)?;
    until_menu(&app, KAI)?;
    app.key(ESCAPE)?;
    until_no_menu(&app)?;
    ringed(&app, &role_of("Kai", MEMBER))?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, "Roles: 3")
}

#[test]
fn by_keyboard_a_profile_keeps_the_focus_on_its_role() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_info(&app, CATS)?;
    app.op(Op::OpenUserInfo {
        user_id: KAI.to_owned(),
    })?;
    until_sheet(&app, KAI)?;
    tab_to(&app, ROLE)?;
    app.key(ENTER)?;
    until_menu(&app, KAI)?;
    ringed(&app, MODERATOR)?;
    app.key(UP)?;
    app.key(ENTER)?;
    app.key(UP)?;
    ringed(&app, MAKE_ADMIN)?;
    app.key(ENTER)?;
    until_sheet_role(&app, "admin", "fixed")?;
    announced(&app, "Role of Kai: Admin")
}

#[test]
fn in_the_pane_the_menu_stays_in_the_window_and_the_composer_keeps_its_keyboard() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    press(&app, "Roles: 4")?;
    until_listed(&app)?;
    app.golden_of("pane", PANE)?;
    app.focus_composer()?;
    open_menu(&app, KAI, &role_of("Kai", MODERATOR))?;
    app.golden("pane-menu")?;
    pick(&app, MEMBER)?;
    until_role(&app, KAI, "member", "changeable")?;
    assert!(app.composer_focused()?);
    Ok(())
}

#[test]
fn in_the_pane_a_role_button_gets_the_keyboard_back_from_the_menu() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    app.focus_composer()?;
    app.key(F6)?;
    tab_to(&app, "Roles: 4")?;
    app.key(ENTER)?;
    until_listed(&app)?;
    ringed(&app, BACK)?;
    let button = role_of("Kai", MODERATOR);
    for key in [TAB, TAB, DOWN, RIGHT] {
        app.key(key)?;
    }
    ringed(&app, &button)?;
    app.key(ENTER)?;
    until_menu(&app, KAI)?;
    app.key(ESCAPE)?;
    until_no_menu(&app)?;
    ringed(&app, &button)?;
    app.key(ENTER)?;
    until_menu(&app, KAI)?;
    app.key(UP)?;
    app.key(ENTER)?;
    app.key(UP)?;
    ringed(&app, MAKE_ADMIN)?;
    app.key(ENTER)?;
    until_role(&app, KAI, "admin", "fixed")?;
    ringed(&app, &format!("{}, {KAI}, {ADMIN}", isolated("Kai")))?;
    app.key(DOWN)?;
    ringed(&app, &role_of("Priya", "Custom (75)"))
}
