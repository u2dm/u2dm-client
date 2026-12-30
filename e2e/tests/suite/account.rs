use std::net::Ipv6Addr;

use serde_json::Value;
use u2dm_e2e::app::App;
use u2dm_e2e::demo::{ACCOUNT, Demo, ENCRYPTION};
use u2dm_e2e::element::Element;
use u2dm_e2e::failure::{Failure, Outcome};
use u2dm_e2e::fixture::word_longer_than_a_line;
use u2dm_probe::command::ProbeCommand as Op;
use u2dm_probe::view::account::{AccountDto, LogoutDto};

const IPHONE: &str = "IPHONEXQZ";
const FIREFOX: &str = "WEBFIREFOX";
const TABLET: &str = "OLDTABLET";
const BOT: &str = "NIOBOT";
const PASSWORD_FIELD: &str = "Account password";
const PASSWORD: &str = "demo password";
const NOT_OPENING_A_BROWSER: &str = "demo mode: not opening a real browser";
const SIGN_OUT: &str = "Sign out";
const DIALOG: &str = "DialogCard";
const DIALOG_PARTS: [&str; 2] = ["Text", "AppButton"];
const COMPARE_THE_EMOJI: &str =
    "Check that the same emoji appear in the same order on both devices.";
const KEYS_AT_RISK: &str = "None of your other sessions is verified, and your message keys are not backed up. If you log out now, you will permanently lose access to your encrypted messages.";

type Session<'a> = (&'a str, Option<&'a str>, &'a str);

fn sessions(account: &AccountDto) -> Vec<Session<'_>> {
    account
        .sessions
        .iter()
        .flatten()
        .map(|session| {
            (
                session.device_id.as_str(),
                session.name.as_deref(),
                session.trust.as_str(),
            )
        })
        .collect()
}

fn opened(app: &App) -> Result<AccountDto, Failure> {
    app.until("the chat", |view| {
        (view.lifecycle.step == "logged-in").then_some(())
    })?;
    app.op(Op::OpenAccount)?;
    settled(app, "the account dialog with its sessions and facts")
}

fn settled(app: &App, what: &str) -> Result<AccountDto, Failure> {
    app.until(what, |view| {
        view.account.clone().filter(|account| {
            account.activity == "none"
                && account.sessions.is_some()
                && account.facts.is_some()
                && account.this_session.is_some()
        })
    })
}

fn at_step(app: &App, step: &str) -> Result<AccountDto, Failure> {
    app.until(&format!("the account dialog's {step} step"), |view| {
        view.account
            .clone()
            .filter(|account| account.step == step && account.activity == "none")
    })
}

fn noticed_without(app: &App, what: &str, gone: &[&str]) -> Result<AccountDto, Failure> {
    app.until(what, |view| {
        view.account.clone().filter(|account| {
            account.step == "overview"
                && account.activity == "none"
                && account.notice.kind != "none"
                && account.sessions.is_some()
                && sessions(account)
                    .iter()
                    .all(|(device_id, ..)| !gone.contains(device_id))
        })
    })
}

fn answer_password(app: &App, password: &str) -> Outcome {
    app.set_text(PASSWORD_FIELD, password)?;
    app.click("Continue")
}

fn password_refused(app: &App) -> Result<String, Failure> {
    app.until("the password refused", |view| {
        view.account
            .as_ref()
            .filter(|account| account.activity == "none")
            .and_then(|account| account.auth.as_ref())
            .filter(|auth| auth.error.kind != "none")
            .map(|auth| auth.error.kind.clone())
    })
}

fn browser_opened(app: &App, url: &str) -> Outcome {
    app.until_logged_where(&format!("{url} opened"), NOT_OPENING_A_BROWSER, |fields| {
        fields.get("url") == Some(&Value::from(url))
    })
    .map(drop)
}

fn press_in(app: &App, session: &str, button: &str) -> Outcome {
    let pressed = app.until_inspected(&format!("{button:?} in {session:?}"), |app| {
        let Some(row) = app
            .labelled(session)?
            .into_iter()
            .find(|element| element.is("OwnSessionRow") && element.shown())
        else {
            return Ok(None);
        };
        Ok(app
            .descendants(&row, "ClickArea")?
            .into_iter()
            .find(|area| area.shown() && area.label.as_deref() == Some(button)))
    })?;
    app.click_element(&pressed)
}

fn not_shown(app: &App, label: &str) -> Result<bool, Failure> {
    Ok(!app.labelled(label)?.iter().any(Element::shown))
}

fn warned(app: &App) -> Result<LogoutDto, Failure> {
    app.until("the logout warning", |view| view.logout.clone())
}

#[test]
fn the_old_tablet_is_renamed_then_signed_out_after_a_wrong_and_the_right_password() -> Outcome {
    let app = App::launch(Demo::new().with(ACCOUNT, "slow").window(900, 1100))?;
    let account = opened(&app)?;
    assert_eq!(
        sessions(&account),
        [
            (IPHONE, Some("Element X on iPhone"), "verified"),
            (FIREFOX, Some("Element on Firefox"), "verified"),
            (TABLET, Some("Old tablet"), "not-signed-by-owner"),
        ]
    );
    let this = account.this_session.as_ref();
    assert_eq!(
        this.map(|this| (this.device_id.as_str(), this.name.as_deref())),
        Some(("DEMODEVICE", Some("U2DM on this computer")))
    );
    app.until_labelled("Session ID: DEMODEVICE")?;
    app.until_labelled("Session Old tablet, OLDTABLET: Not verified")?;

    app.op(Op::RenameSession {
        device_id: TABLET.to_owned(),
        name: "Tablet in the drawer".to_owned(),
    })?;
    let renaming = app.until("the rename under way", |view| {
        view.account
            .clone()
            .filter(|account| account.activity == "renaming")
    })?;
    assert_eq!(renaming.busy_session.as_deref(), Some(TABLET));
    app.until("the rename landed", |view| {
        view.account
            .as_ref()
            .filter(|account| {
                account.activity == "none"
                    && sessions(account).contains(&(
                        TABLET,
                        Some("Tablet in the drawer"),
                        "not-signed-by-owner",
                    ))
            })
            .map(drop)
    })?;

    app.op(Op::SignOutSession {
        device_id: TABLET.to_owned(),
    })?;
    let asked = at_step(&app, "authenticating")?;
    assert_eq!(asked.auth_for.as_deref(), Some("signing-out"));
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("password".to_owned())
    );
    answer_password(&app, "not it")?;
    assert_eq!(password_refused(&app)?, "auth-password-wrong");
    app.until_labelled("Incorrect password.")?;
    answer_password(&app, PASSWORD)?;
    let signed_out = noticed_without(&app, "the tablet signed out", &[TABLET])?;
    assert_eq!(signed_out.notice.kind, "session-signed-out");
    assert_eq!(signed_out.notice.detail, "Tablet in the drawer");
    assert_eq!(
        sessions(&signed_out),
        [
            (IPHONE, Some("Element X on iPhone"), "verified"),
            (FIREFOX, Some("Element on Firefox"), "verified"),
        ]
    );
    app.until_labelled("Signed out of Tablet in the drawer.")?;
    Ok(())
}

#[test]
fn a_long_session_name_wraps_beside_the_buttons_that_sign_it_out() -> Outcome {
    let name = word_longer_than_a_line();
    let session = format!("Session {name}, {IPHONE}: Verified");
    let app = App::launch(Demo::new().window(900, 1100))?;
    opened(&app)?;
    app.op(Op::RenameSession {
        device_id: IPHONE.to_owned(),
        name: name.clone(),
    })?;
    app.until_labelled(&session)?;
    settled(&app, "the rename landed")?;

    press_in(&app, &session, SIGN_OUT)?;
    app.until_labelled(&format!(
        "Sign out of {name}? It stops receiving your messages."
    ))?;
    app.holding_inside(DIALOG, &DIALOG_PARTS)?;

    press_in(&app, &session, SIGN_OUT)?;
    at_step(&app, "authenticating")?;
    answer_password(&app, PASSWORD)?;
    noticed_without(&app, "the session signed out", &[IPHONE])?;
    app.until_labelled(&format!("Signed out of {name}."))?;
    app.holding_inside(DIALOG, &DIALOG_PARTS)?;
    Ok(())
}

#[test]
fn an_ipv6_address_wraps_beside_its_sessions_buttons_in_the_narrowest_window() -> Outcome {
    let app = App::launch(Demo::new().window(360, 1300))?;
    let account = opened(&app)?;
    let ipv6 = account
        .sessions
        .iter()
        .flatten()
        .filter_map(|session| session.last_seen_ip.as_deref())
        .any(|address| address.parse::<Ipv6Addr>().is_ok());
    assert!(ipv6, "{:#?}", account.sessions);
    app.holding_inside(DIALOG, &DIALOG_PARTS)?;
    Ok(())
}

#[test]
fn a_bot_session_without_keys_reads_does_not_use_encryption_and_log_out_still_warns() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ACCOUNT, "keyless-session,last-session")
            .with(ENCRYPTION, "no-recovery")
            .window(900, 1100),
    )?;
    let account = opened(&app)?;
    assert_eq!(sessions(&account), [(BOT, Some("Reminder bot"), "no-keys")]);
    app.until_labelled("Session Reminder bot, NIOBOT: Does not use encryption")?;
    assert!(not_shown(&app, "Verify")?);
    app.op(Op::Logout)?;
    let warning = warned(&app)?;
    assert!(warning.keys_at_risk);
    assert_eq!(warning.unsent, 0);
    app.until_labelled(KEYS_AT_RISK)?;
    assert_eq!(app.view()?.lifecycle.step, "logged-in");
    Ok(())
}

#[test]
fn verify_on_the_old_tablet_asks_it_and_they_match_verifies_it() -> Outcome {
    let app = App::launch(Demo::new().window(900, 1100))?;
    let account = opened(&app)?;
    assert!(sessions(&account).contains(&(TABLET, Some("Old tablet"), "not-signed-by-owner")));
    app.until_labelled(
        "1 of your other sessions is not verified, so other users will not trust it. Verify it, or sign it out if you do not recognize it.",
    )?;
    app.click("Verify")?;
    app.until_logged_where(
        "the request to the tablet",
        "demo: asked the session to be verified by this one",
        |fields| fields.get("device_id") == Some(&Value::from(TABLET)),
    )?;
    app.until_labelled(
        "Accept the request in Old tablet. Then compare the emoji it shows with the ones that appear here.",
    )?;
    app.until_labelled(COMPARE_THE_EMOJI)?;
    app.click("They match")?;
    app.until_labelled("Session verified")?;
    app.until_labelled(
        "Old tablet is now verified. Other users will trust it, and its messages are shown.",
    )?;
    app.click("Done")?;
    let verified = app.until("the tablet verified", |view| {
        view.account
            .clone()
            .filter(|account| sessions(account).contains(&(TABLET, Some("Old tablet"), "verified")))
    })?;
    assert!(
        sessions(&verified)
            .iter()
            .all(|(_, _, trust)| *trust == "verified")
    );
    Ok(())
}

#[test]
fn a_weak_password_is_refused_before_any_request_and_a_complex_one_goes_through_two_stages()
-> Outcome {
    let app = App::launch(Demo::new().with(ACCOUNT, "two-stages").window(900, 1100))?;
    opened(&app)?;
    app.click("Change password")?;
    at_step(&app, "changing-password")?;
    app.op(Op::ChangePassword {
        password: "short".to_owned(),
        sign_out_others: true,
    })?;
    let weak = app.until("the weak password refused", |view| {
        view.account
            .clone()
            .filter(|account| account.error.kind != "none")
    })?;
    assert_eq!(weak.error.kind, "new-password-too-weak");
    assert_eq!(weak.step, "changing-password");
    assert_eq!(weak.auth, None);
    app.until_labelled(
        "Use at least 8 characters, with a lower-case letter, an upper-case letter, a number and a symbol.",
    )?;

    app.op(Op::ChangePassword {
        password: "Longer and 2 better!".to_owned(),
        sign_out_others: true,
    })?;
    let asked = at_step(&app, "authenticating")?;
    assert_eq!(asked.auth_for.as_deref(), Some("changing-password"));
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("password".to_owned())
    );
    app.until_labelled(
        "Your homeserver requires authentication to change your password. Use your current password.",
    )?;
    answer_password(&app, PASSWORD)?;
    app.until("the browser stage", |view| {
        view.account
            .as_ref()
            .and_then(|account| account.auth.as_ref())
            .filter(|auth| auth.stage == "browser")
            .map(drop)
    })?;
    browser_opened(
        &app,
        "https://matrix.org/_matrix/client/v3/auth/m.login.email.identity/fallback/web?session=demo-uia-0",
    )?;
    app.until_labelled("Finish in your browser")?;
    app.click("Continue")?;
    let changed = noticed_without(
        &app,
        "the password changed and the others signed out",
        &[IPHONE, FIREFOX, TABLET],
    )?;
    assert_eq!(changed.notice.kind, "password-changed-others-signed-out");
    assert_eq!(sessions(&changed), []);
    app.until_labelled("Your password was changed, and your other sessions were signed out.")?;
    app.until_logged_where(
        "the password changed",
        "demo: changed the password",
        |fields| fields.get("sign_out_others") == Some(&Value::from(true)),
    )?;
    Ok(())
}

#[test]
fn single_sign_on_on_the_fallback_page_signs_out_on_the_second_continue() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ACCOUNT, "sso-unfinished")
            .window(900, 1100),
    )?;
    opened(&app)?;
    app.op(Op::SignOutSession {
        device_id: FIREFOX.to_owned(),
    })?;
    let asked = at_step(&app, "authenticating")?;
    assert_eq!(
        asked.auth.map(|auth| auth.stage),
        Some("browser".to_owned())
    );
    let page =
        "https://matrix.org/_matrix/client/v3/auth/m.login.sso/fallback/web?session=demo-uia-0";
    browser_opened(&app, page)?;
    app.click("Continue")?;
    assert_eq!(password_refused(&app)?, "auth-step-unfinished");
    app.until_labelled("That step is not finished. Finish it in your browser, then continue.")?;
    app.click("Open the page again")?;
    app.until_logged_times("the page opened again", NOT_OPENING_A_BROWSER, 2)?;
    app.click("Continue")?;
    let signed_out = noticed_without(&app, "Firefox signed out", &[FIREFOX])?;
    assert_eq!(signed_out.notice.kind, "session-signed-out");
    assert_eq!(signed_out.notice.detail, "Element on Firefox");
    Ok(())
}

#[test]
fn an_oauth_homeserver_signs_a_session_out_on_its_own_page_and_the_list_follows() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ACCOUNT, "oauth,forgets-rooms")
            .window(900, 1100),
    )?;
    let account = opened(&app)?;
    let facts = account.facts.as_ref();
    assert_eq!(
        facts.map(|facts| (
            facts.api.as_str(),
            facts.pages,
            facts.change_password,
            facts.forget_forced_upon_leave
        )),
        Some(("oauth", true, false, true))
    );
    app.until_labelled(
        "Leaving a room also forgets it and removes its history from your account.",
    )?;
    assert!(not_shown(&app, "Change password")?);
    assert!(not_shown(&app, "Rename")?);

    app.op(Op::SignOutSession {
        device_id: FIREFOX.to_owned(),
    })?;
    browser_opened(
        &app,
        "https://account.matrix.org/account/?action=org.matrix.device_delete&device_id=WEBFIREFOX",
    )?;
    let opened_page = app.until("the page's notice", |view| {
        view.account
            .clone()
            .filter(|account| account.notice.kind != "none")
    })?;
    assert_eq!(opened_page.notice.kind, "account-page-opened");
    app.until_labelled("Your homeserver's account page opened in your browser. Continue there.")?;
    let signed_out = app.until("the session gone from the list", |view| {
        view.account.clone().filter(|account| {
            sessions(account)
                .iter()
                .all(|(device_id, ..)| *device_id != FIREFOX)
        })
    })?;
    assert_eq!(
        sessions(&signed_out),
        [
            (IPHONE, Some("Element X on iPhone"), "verified"),
            (TABLET, Some("Old tablet"), "not-signed-by-owner"),
        ]
    );
    app.click("Manage your account in your browser")?;
    browser_opened(&app, "https://account.matrix.org/account/")?;
    Ok(())
}

#[test]
fn without_password_changes_or_profile_fields_the_dialog_says_so_and_an_unsupported_stage_is_refused()
-> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ACCOUNT, "no-password-change,profile-managed,unsupported")
            .window(900, 1100),
    )?;
    let account = opened(&app)?;
    let facts = account.facts.as_ref();
    assert_eq!(
        facts.map(|facts| (
            facts.change_password,
            facts.display_name_settable,
            facts.avatar_settable
        )),
        Some((false, false, false))
    );
    app.until_labelled("Your homeserver does not let you change your password here.")?;
    app.until_labelled("Your homeserver manages your name and avatar.")?;
    assert!(not_shown(&app, "Change password")?);

    app.op(Op::SignOutSession {
        device_id: FIREFOX.to_owned(),
    })?;
    let refused = app.until("the unsupported stage", |view| {
        view.account
            .clone()
            .filter(|account| account.error.kind != "none")
    })?;
    assert_eq!(refused.error.kind, "auth-unsupported");
    assert_eq!(refused.step, "overview");
    assert!(
        sessions(&refused)
            .iter()
            .any(|(device_id, ..)| *device_id == FIREFOX)
    );
    app.until_labelled(
        "Your homeserver requires an authentication method U2DM does not support. Use another Matrix client.",
    )?;
    Ok(())
}

#[test]
fn deactivating_with_a_silent_confirmation_ends_on_the_login_screen_saying_so() -> Outcome {
    let app = App::launch(Demo::new().with(ACCOUNT, "dummy").window(900, 1100))?;
    opened(&app)?;
    app.click("Deactivate account")?;
    at_step(&app, "confirming-deactivation")?;
    app.until_labelled("Deactivate your account?")?;
    app.click("Also erase my messages for people who join rooms later")?;
    app.click("Deactivate")?;
    let ended = app.until("the login screen with its notice", |view| {
        (view.lifecycle.step == "homeserver"
            && !view.lifecycle.messages.is_empty()
            && view.account.is_none())
        .then(|| view.clone())
    })?;
    let messages: Vec<&str> = ended
        .lifecycle
        .messages
        .iter()
        .map(|message| message.kind.as_str())
        .collect();
    assert_eq!(messages, ["account-deactivated"]);
    app.until_labelled("This account has been deactivated.")?;
    app.until_logged_where(
        "the deactivation with erase",
        "demo: deactivated the account",
        |fields| fields.get("erase") == Some(&Value::from(true)),
    )?;
    Ok(())
}

#[test]
fn logging_out_the_last_session_without_backup_and_with_unsent_messages_warns_first() -> Outcome {
    let app = App::launch(
        Demo::new()
            .with(ACCOUNT, "last-session,unsent")
            .with(ENCRYPTION, "no-recovery")
            .window(900, 760),
    )?;
    app.until("the chat", |view| {
        (view.lifecycle.step == "logged-in").then_some(())
    })?;
    app.op(Op::Logout)?;
    let warning = warned(&app)?;
    assert!(warning.keys_at_risk);
    assert_eq!(warning.unsent, 2);
    app.until_labelled("Log out?")?;
    app.until_labelled(KEYS_AT_RISK)?;
    app.until_labelled("2 messages have not been sent yet. Logging out discards them.")?;
    app.golden_of("logout-warning", "DialogCard")?;
    app.click("Cancel")?;
    let kept = app.until("the warning gone", |view| {
        view.logout.is_none().then(|| view.lifecycle.clone())
    })?;
    assert_eq!(kept.step, "logged-in");
    Ok(())
}
