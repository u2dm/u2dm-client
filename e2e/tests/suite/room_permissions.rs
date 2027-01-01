use serde_json::json;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{Demo, ROOM_EDIT};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::{BOOK, CATS, MUSIC, RUST, SPACE_SOCIAL};
use u2dm_e2e::key::{DOWN, END, ENTER, ESCAPE, F6, HOME, SPACE, TAB, UP};
use u2dm_e2e::room_form::{
    AT_ONCE_REFUSED, BACK, CARD, FORM, PANE, PERMISSION_CHANGED, ROLE_CHANGED, SHEET_WINDOW,
    WIDE_ENOUGH_FOR_THE_PANE, back, changes_sent, edit, form_where, launch, launch_ranking,
    menu_row, open_form, open_space_form, past_a_harmless_command, refused, show_page, show_pane,
    tab_to, until_button, until_menu_gone, until_page,
};
use u2dm_e2e::viewer::{announced, ringed};
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::rooms::sheets::{PermissionRowDto, RoomEditDto};

const PERMISSIONS: &str = "permissions";
const MENU_CARD: &str = "PermissionMenuCard";
const PERMISSION_ROW: &str = "PermissionRow";
const CLICK_AREA: &str = "ClickArea";
const HEADING: &str = "SectionLabel";
const CATS_NAME: &str = "cat tax 🐈";
const GUEST: &str = "@guest-1:demo.local";

const EVERYONE: &str = "Everyone";
const MODERATORS: &str = "Moderators";
const ADMINS: &str = "Admins";
const OWNERS: &str = "Owners";

const SENDING: &str = "Send messages: Everyone";
const SENDING_FOR_MODERATORS: &str = "Send messages: Moderators";
const PINNING: &str = "Pin messages: Moderators";
const INVITING: &str = "Invite people: Everyone";
const DETAILS: &str = "Change name, topic, avatar and banner: Mixed";
const UPGRADING: &str = "Upgrade the room: Admins";

const THEY_ARE_NOT_YOURS: &str = "You do not have permission to change what each role can do";
const PERMISSION_REFUSED: &str = "failed to change the permission";
const NOT_OFFERED: &str = "ignoring a permission that is not offered";

fn open_permissions(app: &App, room_id: &str) -> Result<RoomEditDto, Failure> {
    open_form(app, room_id)?;
    show_page(app, PERMISSIONS)
}

fn row<'a>(form: &'a RoomEditDto, permission: &str) -> Result<&'a PermissionRowDto, Failure> {
    form.permissions
        .rows
        .iter()
        .find(|row| row.permission == permission)
        .ok_or_else(|| Failure::new(format!("{permission} is not listed")))
}

fn holders(form: &RoomEditDto) -> Vec<(&str, &str)> {
    form.permissions
        .rows
        .iter()
        .map(|row| {
            (
                row.permission.as_str(),
                row.role.as_deref().unwrap_or("mixed"),
            )
        })
        .collect()
}

fn standing_as<'a>(form: &'a RoomEditDto, standing: &str) -> Vec<&'a str> {
    form.permissions
        .rows
        .iter()
        .filter(|row| row.standing == standing)
        .map(|row| row.permission.as_str())
        .collect()
}

fn until_required(
    app: &App,
    permission: &str,
    role: &str,
    standing: &str,
) -> Result<RoomEditDto, Failure> {
    form_where(
        app,
        &format!("{permission} for {role}, {standing}"),
        |form| {
            row(form, permission)
                .is_ok_and(|row| row.role.as_deref() == Some(role) && row.standing == standing)
        },
    )
}

fn listed(app: &App, label: &str) -> Result<Element, Failure> {
    app.until_inspected(&format!("the row {label:?}"), |app| {
        Ok(app
            .elements(PERMISSION_ROW)?
            .into_iter()
            .find(|row| row.shown() && row.label.as_deref() == Some(label)))
    })
}

fn open_menu(app: &App, label: &str) -> Outcome {
    app.click_element(&listed(app, label)?)?;
    app.until_shown(MENU_CARD).map(drop)
}

fn menu_rows(app: &App) -> Result<Vec<Element>, Failure> {
    let card = app.element(MENU_CARD)?;
    let mut rows = app.descendants(&card, CLICK_AREA)?;
    rows.retain(Element::shown);
    Ok(rows)
}

fn offered(app: &App) -> Result<Vec<String>, Failure> {
    let rows = menu_rows(app)?.into_iter();
    Ok(rows.filter_map(|row| row.label).collect())
}

fn checked(app: &App) -> Result<Vec<String>, Failure> {
    let rows = menu_rows(app)?.into_iter();
    Ok(rows
        .filter(|row| row.checked)
        .filter_map(|row| row.label)
        .collect())
}

fn pick(app: &App, label: &str) -> Outcome {
    app.click_element(&menu_row(app, MENU_CARD, label)?)
}

fn require(app: &App, room_id: &str, permission: &str, role: &str) -> Outcome {
    app.op(Op::RequireRole {
        room_id: Some(room_id.to_owned()),
        permission: permission.to_owned(),
        role: role.to_owned(),
    })
    .map(drop)
}

fn nothing_opens(app: &App, label: &str) -> Outcome {
    app.click_element(&listed(app, label)?)?;
    past_a_harmless_command(app)?;
    until_menu_gone(app, MENU_CARD)
}

#[test]
fn each_permission_names_the_lowest_role_that_has_it() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_form(&app, CATS)?;
    tab_to(&app, "Permissions")?;
    app.key(ENTER)?;
    let page = until_page(&app, PERMISSIONS)?;
    assert_eq!(page.permissions.offers, ["member", "moderator", "admin"]);
    assert_eq!(
        holders(&page),
        [
            ("send-messages", "member"),
            ("react", "member"),
            ("notify-everyone", "moderator"),
            ("delete-messages", "moderator"),
            ("pin-messages", "moderator"),
            ("join-calls", "member"),
            ("invite", "member"),
            ("remove", "moderator"),
            ("ban", "moderator"),
            ("change-details", "mixed"),
            ("change-addresses", "moderator"),
            ("change-access", "moderator"),
            ("change-history", "admin"),
            ("turn-on-encryption", "admin"),
            ("change-roles", "admin"),
            ("upgrade", "admin"),
        ]
    );
    assert_eq!(standing_as(&page, "changeable").len(), 16);
    ringed(&app, BACK)?;
    app.golden_of("page", CARD)?;
    app.key(TAB)?;
    app.key(END)?;
    ringed(&app, UPGRADING)?;
    app.golden_of("end", CARD)
}

#[test]
fn a_permission_is_changed_at_once_and_nothing_else_with_it() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    let before = open_permissions(&app, CATS)?;
    open_menu(&app, SENDING)?;
    assert_eq!(offered(&app)?, [EVERYONE, MODERATORS, ADMINS]);
    assert_eq!(checked(&app)?, [EVERYONE]);
    app.golden_of("menu", CARD)?;
    pick(&app, MODERATORS)?;
    until_menu_gone(&app, MENU_CARD)?;
    until_required(&app, "send-messages", "moderator", "changing")?;
    let after = until_required(&app, "send-messages", "moderator", "changeable")?;
    let untouched = |form: &RoomEditDto| {
        let rows = form.permissions.rows.iter();
        rows.filter(|row| row.permission != "send-messages")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(untouched(&after), untouched(&before));
    assert_eq!(app.logged_times(PERMISSION_CHANGED), 1);
    assert_eq!(changes_sent(&app), [PERMISSION_CHANGED]);

    open_menu(&app, SENDING_FOR_MODERATORS)?;
    assert_eq!(checked(&app)?, [MODERATORS]);
    pick(&app, EVERYONE)?;
    until_required(&app, "send-messages", "member", "changeable").map(drop)
}

#[test]
fn the_role_a_permission_already_takes_changes_nothing_and_mixed_has_none() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_permissions(&app, CATS)?;
    open_menu(&app, PINNING)?;
    assert_eq!(checked(&app)?, [MODERATORS]);
    pick(&app, MODERATORS)?;
    until_menu_gone(&app, MENU_CARD)?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.handled_times("RequireRole"), 0);

    open_menu(&app, DETAILS)?;
    assert!(checked(&app)?.is_empty());
    pick(&app, MODERATORS)?;
    until_required(&app, "change-details", "moderator", "changeable")?;
    listed(&app, "Change name, topic, avatar and banner: Moderators").map(drop)
}

#[test]
fn a_version_12_room_can_leave_a_permission_to_its_owners() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_permissions(&app, BOOK)?;
    assert_eq!(
        page.permissions.offers,
        ["member", "moderator", "admin", "owner"]
    );
    assert_eq!(row(&page, "upgrade")?.role.as_deref(), Some("owner"));
    app.key(TAB)?;
    app.key(END)?;
    ringed(&app, "Upgrade the room: Owners")?;
    open_menu(&app, "Turn on encryption: Admins")?;
    assert_eq!(offered(&app)?, [EVERYONE, MODERATORS, ADMINS, OWNERS]);
    pick(&app, OWNERS)?;
    until_required(&app, "turn-on-encryption", "owner", "changeable")?;
    open_menu(&app, "Turn on encryption: Owners")?;
    assert_eq!(checked(&app)?, [OWNERS]);
    app.golden_of("owners", CARD)
}

#[test]
fn a_moderator_changes_only_what_moderators_reach() -> Outcome {
    let app = launch_ranking(
        CATS,
        &json!({ "@alex:matrix.org": "moderator", "@kai:matrix.org": "admin" }),
        &json!({ "change-roles": 50, "ban": 100 }),
    )?;
    let page = open_permissions(&app, CATS)?;
    assert_eq!(page.permissions.offers, ["member", "moderator"]);
    assert_eq!(
        standing_as(&page, "fixed"),
        ["ban", "change-history", "turn-on-encryption", "upgrade"]
    );
    app.golden_of("as-moderator", CARD)?;
    assert!(!listed(&app, "Ban people: Admins")?.enabled);
    nothing_opens(&app, "Ban people: Admins")?;
    for (permission, role) in [("ban", "moderator"), ("pin-messages", "admin")] {
        let before = app.logged_times(NOT_OFFERED);
        require(&app, CATS, permission, role)?;
        app.until_logged_times("the permission refused", NOT_OFFERED, before + 1)?;
    }
    assert!(changes_sent(&app).is_empty());

    open_menu(&app, PINNING)?;
    assert_eq!(offered(&app)?, [EVERYONE, MODERATORS]);
    pick(&app, EVERYONE)?;
    until_required(&app, "pin-messages", "member", "changeable").map(drop)
}

#[test]
fn a_level_above_the_admins_is_named_until_a_role_is_picked() -> Outcome {
    let app = launch_ranking(
        CATS,
        &json!({ "@alex:matrix.org": 200 }),
        &json!({ "upgrade": 150 }),
    )?;
    let page = open_permissions(&app, CATS)?;
    let upgrade = row(&page, "upgrade")?;
    assert_eq!((upgrade.role.as_deref(), upgrade.custom), (None, Some(150)));
    assert_eq!(upgrade.standing, "changeable");
    app.key(TAB)?;
    app.key(END)?;
    ringed(&app, "Upgrade the room: Custom (150)")?;
    open_menu(&app, "Upgrade the room: Custom (150)")?;
    assert_eq!(offered(&app)?, [EVERYONE, MODERATORS, ADMINS]);
    assert!(checked(&app)?.is_empty());
    pick(&app, ADMINS)?;
    until_required(&app, "upgrade", "admin", "changeable").map(drop)
}

#[test]
fn without_permission_the_page_only_tells_who_may_do_what() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    let page = open_permissions(&app, MUSIC)?;
    assert_eq!(standing_as(&page, "fixed").len(), 16);
    app.until_labelled(THEY_ARE_NOT_YOURS)?;
    app.golden_of("not-yours", CARD)?;
    assert!(!listed(&app, SENDING)?.enabled);
    nothing_opens(&app, SENDING)?;
    app.key(TAB)?;
    ringed(&app, SENDING)?;
    app.key(ENTER)?;
    past_a_harmless_command(&app)?;
    until_menu_gone(&app, MENU_CARD)?;
    app.key(END)?;
    ringed(&app, UPGRADING)?;
    require(&app, MUSIC, "send-messages", "moderator")?;
    app.until_logged("the permission refused", NOT_OFFERED)?;
    assert!(changes_sent(&app).is_empty());
    Ok(())
}

#[test]
fn a_refused_permission_goes_back_and_the_page_names_the_room() -> Outcome {
    let app = launch(SHEET_WINDOW, "permission-fails")?;
    open_permissions(&app, CATS)?;
    open_menu(&app, PINNING)?;
    pick(&app, EVERYONE)?;
    let after = refused(&app, "permission-change-failed")?;
    assert_eq!(after.page_error.detail, CATS_NAME);
    until_required(&app, "pin-messages", "moderator", "changeable")?;
    app.until_labelled("Could not change the permissions of cat tax 🐈")?;
    app.golden_of("refused", CARD)?;
    assert!(changes_sent(&app).is_empty());
    assert_eq!(app.view()?.toast.kind, "none");
    back(&app)?;
    assert_eq!(until_page(&app, FORM)?.page_error.kind, "none");
    Ok(())
}

#[test]
fn a_permission_refused_once_its_page_is_closed_says_so_in_a_toast() -> Outcome {
    let (width, height) = SHEET_WINDOW;
    let app = App::launch(
        Demo::new()
            .with(ROOM_EDIT, "slow,permission-fails")
            .pace(1.0)
            .window(width, height),
    )?;
    open_permissions(&app, CATS)?;
    open_menu(&app, PINNING)?;
    pick(&app, EVERYONE)?;
    until_required(&app, "pin-messages", "member", "changing")?;
    back(&app)?;
    app.until_logged("the refusal", PERMISSION_REFUSED)?;
    let toasted = app.until("the refusal in a toast", |view| {
        (view.toast.kind == "permission-change-failed").then(|| view.clone())
    })?;
    assert_eq!(toasted.toast.detail.as_deref(), Some(CATS_NAME));
    assert!(!app.logged(AT_ONCE_REFUSED));
    Ok(())
}

#[test]
fn the_permissions_and_roles_of_a_room_are_written_one_at_a_time() -> Outcome {
    let app = launch(SHEET_WINDOW, "no-echo")?;
    open_permissions(&app, CATS)?;
    require(&app, CATS, "send-messages", "moderator")?;
    app.op(Op::GiveRole {
        room_id: None,
        user_id: GUEST.to_owned(),
        role: "moderator".to_owned(),
    })?;
    require(&app, CATS, "pin-messages", "member")?;
    until_required(&app, "send-messages", "moderator", "changing")?;
    until_required(&app, "pin-messages", "member", "changing")?;
    app.until_logged("the first change accepted", PERMISSION_CHANGED)?;
    assert_eq!(
        listed(&app, SENDING_FOR_MODERATORS)?.description.as_deref(),
        Some("Changing...")
    );
    nothing_opens(&app, SENDING_FOR_MODERATORS)?;
    assert_eq!(app.logged_times(PERMISSION_CHANGED), 1);
    assert!(!app.logged(ROLE_CHANGED));
    app.golden_of("changing", CARD)
}

#[test]
fn a_space_lists_what_it_has() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_space_form(&app, SPACE_SOCIAL)?;
    let page = show_page(&app, PERMISSIONS)?;
    assert_eq!(
        holders(&page),
        [
            ("invite", "member"),
            ("remove", "moderator"),
            ("ban", "moderator"),
            ("add-rooms", "moderator"),
            ("change-details", "moderator"),
            ("change-addresses", "moderator"),
            ("change-access", "moderator"),
            ("change-roles", "admin"),
        ]
    );
    app.golden_of("space", CARD)?;
    open_menu(&app, "Add and remove rooms: Moderators")?;
    pick(&app, ADMINS)?;
    until_required(&app, "add-rooms", "admin", "changeable")?;
    require(&app, SPACE_SOCIAL, "send-messages", "moderator")?;
    past_a_harmless_command(&app)?;
    assert_eq!(app.logged_times(PERMISSION_CHANGED), 1);
    Ok(())
}

#[test]
fn the_menu_goes_with_its_page_and_when_its_permission_changes() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_permissions(&app, CATS)?;
    open_menu(&app, PINNING)?;
    require(&app, CATS, "pin-messages", "member")?;
    until_menu_gone(&app, MENU_CARD)?;
    until_required(&app, "pin-messages", "member", "changeable")?;
    until_menu_gone(&app, MENU_CARD)?;

    open_menu(&app, SENDING)?;
    show_page(&app, FORM)?;
    until_menu_gone(&app, MENU_CARD)?;
    show_page(&app, PERMISSIONS)?;
    listed(&app, SENDING)?;
    until_menu_gone(&app, MENU_CARD)
}

#[test]
fn the_menu_goes_when_another_room_opens_behind_it() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    show_page(&app, PERMISSIONS)?;
    open_menu(&app, SENDING)?;
    app.select_room(RUST)?;
    until_menu_gone(&app, MENU_CARD)?;
    app.select_room(CATS)?;
    listed(&app, SENDING)?;
    until_menu_gone(&app, MENU_CARD)
}

#[test]
fn by_keyboard_the_groups_are_one_list_and_its_ends_are_shown_whole() -> Outcome {
    let app = launch(SHEET_WINDOW, "")?;
    open_permissions(&app, CATS)?;
    let back_button = until_button(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, SENDING)?;
    for _ in 0..6 {
        app.key(DOWN)?;
    }
    ringed(&app, INVITING)?;
    app.key(TAB)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, INVITING)?;
    app.key(END)?;
    ringed(&app, UPGRADING)?;
    app.key(UP)?;
    ringed(&app, "Change roles and permissions: Admins")?;
    app.key(HOME)?;
    ringed(&app, SENDING)?;
    let below_the_title = back_button.y + back_button.height;
    app.until_inspected("the heading of the first group in view again", |app| {
        let headings = app.elements(HEADING)?;
        let first = headings
            .iter()
            .find(|heading| heading.label.as_deref() == Some("Messages"));
        Ok(first
            .is_some_and(|heading| heading.y >= below_the_title)
            .then_some(()))
    })
}

#[test]
fn by_keyboard_a_role_is_picked_and_its_row_keeps_the_focus() -> Outcome {
    let app = launch(SHEET_WINDOW, "slow")?;
    open_permissions(&app, CATS)?;
    app.key(TAB)?;
    ringed(&app, SENDING)?;
    app.key(ENTER)?;
    app.until_shown(MENU_CARD)?;
    ringed(&app, EVERYONE)?;
    app.key(DOWN)?;
    ringed(&app, MODERATORS)?;
    app.key(TAB)?;
    ringed(&app, MODERATORS)?;
    app.key(SPACE)?;
    until_menu_gone(&app, MENU_CARD)?;
    ringed(&app, SENDING_FOR_MODERATORS)?;
    until_required(&app, "send-messages", "moderator", "changeable")?;
    announced(&app, SENDING_FOR_MODERATORS)?;
    ringed(&app, SENDING_FOR_MODERATORS)?;
    app.key(ENTER)?;
    app.until_shown(MENU_CARD)?;
    ringed(&app, MODERATORS)?;
    app.key(ESCAPE)?;
    until_menu_gone(&app, MENU_CARD)?;
    ringed(&app, SENDING_FOR_MODERATORS)?;
    assert_eq!(app.handled_times("RequireRole"), 1);
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, "Permissions")
}

#[test]
fn in_the_pane_the_menu_stays_in_the_window_and_the_composer_keeps_its_keyboard() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    show_page(&app, PERMISSIONS)?;
    app.golden_of("pane", PANE)?;
    app.focus_composer()?;
    open_menu(&app, INVITING)?;
    app.golden("pane-menu")?;
    pick(&app, ADMINS)?;
    until_required(&app, "invite", "admin", "changeable")?;
    assert!(app.composer_focused()?);
    Ok(())
}

#[test]
fn in_the_pane_a_row_gets_the_keyboard_back_from_the_menu() -> Outcome {
    let app = launch(WIDE_ENOUGH_FOR_THE_PANE, "")?;
    show_pane(&app, CATS)?;
    edit(&app, CATS)?;
    app.focus_composer()?;
    app.key(F6)?;
    tab_to(&app, "Permissions")?;
    app.key(ENTER)?;
    until_page(&app, PERMISSIONS)?;
    ringed(&app, BACK)?;
    app.key(TAB)?;
    ringed(&app, SENDING)?;
    app.key(ENTER)?;
    app.until_shown(MENU_CARD)?;
    app.key(ESCAPE)?;
    until_menu_gone(&app, MENU_CARD)?;
    ringed(&app, SENDING)?;
    app.key(ENTER)?;
    app.until_shown(MENU_CARD)?;
    app.key(DOWN)?;
    app.key(ENTER)?;
    until_required(&app, "send-messages", "moderator", "changeable")?;
    ringed(&app, SENDING_FOR_MODERATORS)?;
    app.key(ESCAPE)?;
    until_page(&app, FORM)?;
    ringed(&app, "Permissions")
}
