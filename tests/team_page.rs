//! The Team page: its buttons say what they do, and it shows who is in the team now.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app::ui::team_shares::SHARES_EVERY;
use weavr_client::{RelayError, Request, Response};

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn team_page(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(SHARES_EVERY);
    fake.run(cx);
    cx.run_until_parked();
}

#[gpui::test]
fn its_buttons_say_what_they_make(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = team_page(cx);
    for (opens, label, makes) in [
        ("Create a team…", "words Name of the team", "Create team"),
        ("Join with an invite…", "words Invite code or link", "Join"),
        ("Invite a teammate…", "words Their GitHub name; empty: whoever has the link first", "Create invite"),
    ] {
        assert!(click(cx, opens), "{opens}");
        assert!(there(cx, label), "{label}");
        assert!(!there(cx, "button Save"));
        cx.simulate_input("deniz");
        assert!(click_seen(cx, makes), "{makes}");
        fake.run(cx);
    }
    assert_eq!(fake.count(|r| matches!(r, Request::TeamCreate { name } if name == "deniz")), 1);
    assert_eq!(fake.count(|r| matches!(r, Request::TeamInvite { login: Some(login), .. } if login == "deniz")), 1);
}

#[gpui::test]
fn who_joins_is_shown_and_the_used_link_goes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = team_page(cx);
    assert!(click(cx, "Invite a teammate…"));
    cx.simulate_input("@mert");
    assert!(click_seen(cx, "Create invite"));
    fake.run(cx);
    assert!(there(cx, "words Send this link to @mert. It works once."));
    later(&mut fake, cx);
    assert!(there(cx, "button Copy the link"), "not used yet");
    // The page may be closed while the link is on its way.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.members.push("mert");
    later(&mut fake, cx);
    let told = shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect::<Vec<_>>());
    assert_eq!(told, ["@mert joined Shop."]);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(there(cx, "cut @mert"));
    assert!(!there(cx, "button Copy the link"));
}

/// Whoever has the link first: somebody new used it.
#[gpui::test]
fn a_link_for_anybody_goes_with_the_first(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = team_page(cx);
    assert!(click(cx, "Invite a teammate…"));
    assert!(click_seen(cx, "Create invite"));
    fake.run(cx);
    assert!(there(cx, "words Send this link. It works once."));
    fake.members.push("mert");
    later(&mut fake, cx);
    assert!(there(cx, "cut @mert"), "on the open page");
    assert!(!there(cx, "button Copy the link"));
}

/// Nobody looks at the members and nobody is awaited: the server is not asked for them.
#[gpui::test]
fn members_are_not_asked_for_without_a_reason(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = team_page(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    let asked = fake.count(|r| matches!(r, Request::TeamMembers { .. }));
    later(&mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::TeamMembers { .. })), asked);
}

const GO_ON: &str = "button Log in with another account";

/// Elif, on the page of the team.
fn elif_at_the_page(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.log_in_as("elif", "acc_elif"));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn starts_to_change(fake: &mut Fake, cx: &mut VisualTestContext) {
    assert!(click(cx, "Change user…"));
    assert!(click_seen(cx, "Log in with another account"));
    fake.run(cx);
}

/// The service is asked again whether somebody confirmed the code.
fn a_moment_later(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(std::time::Duration::from_secs(6));
    fake.run(cx);
    cx.run_until_parked();
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn logged_in(login: &str, same: bool, relay: Option<RelayError>) -> Response {
    Response::LoggedIn { account: Box::new(account(login, &format!("acc_{login}"))), same, relay }
}

/// `identity-2` AC-8: first what ends; one press leads to the login, and Elif stays meanwhile.
#[gpui::test]
fn who_changes_the_user_reads_first_what_ends(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    assert!(click(cx, "Change user…"));
    assert!(there(cx, GO_ON));
    press(cx, "enter");
    fake.run(cx);
    assert!(!there(cx, GO_ON), "the keyboard is on Cancel");
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
    assert_eq!(fake.count(|r| matches!(r, Request::LoginStart { .. })), 0);

    starts_to_change(&mut fake, cx);
    let asked = |r: &Request| matches!(r, Request::LoginStart { change: true, server, .. } if server == "https://weavr.example");
    assert_eq!(fake.count(asked), 1, "at the server of the account that is here");
    assert_eq!(cx.opened_url().as_deref(), Some("https://github.com/login/device"));
    assert!(there(cx, "words Waiting for you to confirm. @elif stays logged in until then."));
    assert!(click(cx, "Stop waiting"));
    fake.logins.push(logged_in("deniz", false, None));
    a_moment_later(&mut fake, cx);
    assert!(there(cx, "words Logged in as elif. This computer is called desk."));
    assert_eq!(fake.count(|r| matches!(r, Request::LoginWait { .. } | Request::Logout)), 0);
}

/// `identity-2` AC-8 and AC-6: the new account is named, and nothing of the one before is shown.
#[gpui::test]
fn the_other_account_takes_the_place_of_the_one_before(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    fake.members.push("mert");
    later(&mut fake, cx);
    assert!(there(cx, "cut @mert"));
    starts_to_change(&mut fake, cx);
    a_moment_later(&mut fake, cx);
    // Asked as Elif, and answered when Deniz is here.
    let asks = shell.clone();
    asks.update_in(cx, |s, window, cx| s.load_team(window, cx));
    let late = fake.hold(|r| matches!(r, Request::Teams), cx);
    assert_eq!(late.len(), 1);
    fake.logins.push(logged_in("deniz", false, None));
    fake.relay = Some(RelayError::Unreachable("no route".into()));
    a_moment_later(&mut fake, cx);
    let teams =
        Response::Teams { teams: vec![serde_json::json!({"id": "team_e", "name": "Of Elif", "role": "owner"})], active: None };
    late.into_iter().for_each(|held| held.answer(teams.clone(), cx));
    fake.run(cx);
    assert!(there(cx, "words Logged in as deniz. This computer is called desk."));
    assert!(!there(cx, "cut @mert"));
    shell.read_with(cx, |s, _| assert!(s.desk.teams().is_empty(), "the teams of Elif"));
    let told = told(&shell, cx);
    assert!(told.contains(&"You are logged in as @deniz now.".to_owned()), "{told:?}");
}

/// `identity-2` AC-3.
#[gpui::test]
fn an_account_that_still_lists_this_computer_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    starts_to_change(&mut fake, cx);
    fake.logins.push(logged_in("deniz", false, Some(RelayError::Unreachable("no route".into()))));
    a_moment_later(&mut fake, cx);
    let told = told(&shell, cx);
    assert!(told.iter().any(|t| t.contains("@deniz") && t.contains("Remove it there at app.weavr.dev")), "{told:?}");
}

/// `identity-2` AC-8: the browser was logged in at GitHub with the same account.
#[gpui::test]
fn the_same_account_again_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    starts_to_change(&mut fake, cx);
    fake.logins.push(logged_in("elif", true, None));
    a_moment_later(&mut fake, cx);
    let same = "GitHub confirmed @elif again, so nothing changed. Choose the other account there, or add it there first.";
    assert!(there(cx, &format!("words {same}")));
    assert!(there(cx, "words Logged in as elif. This computer is called desk."));
    assert_eq!(told(&shell, cx), Vec::<String>::new(), "the page says it");
    assert!(click_seen(cx, "Try again"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::LoginStart { change: true, .. })), 2);
    // The page may be closed while the browser is in front.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.logins.push(logged_in("elif", true, None));
    a_moment_later(&mut fake, cx);
    assert_eq!(told(&shell, cx), [same]);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(there(cx, "button Try again"), "it is still offered");
}

/// A service from before `identity-2` refuses it and has done nothing.
#[gpui::test]
fn an_older_service_is_named_as_the_reason(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    fake.refuse = Some("already_logged_in");
    starts_to_change(&mut fake, cx);
    shell.read_with(cx, |s, _| {
        let trouble = s.desk.trouble.as_ref().unwrap();
        assert!(trouble.contains("older than this app"), "{trouble}");
    });
    assert!(there(cx, "words Logged in as elif. This computer is called desk."));
}

/// Changed in a terminal, or by another window.
#[gpui::test]
fn an_account_that_changed_elsewhere_leaves_nothing_here(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = elif_at_the_page(cx);
    fake.wrote(&[("mert", true, "for elif")]);
    fake.show(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.talks.messages.len(), 1));
    fake.log_in_as("deniz", "acc_deniz");
    fake.wrote(&[("mert", true, "for deniz, long ago")]);
    let before = told(&shell, cx);
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[0].id = "msg_of_deniz".into();
    fake.relay = Some(RelayError::Unreachable("no route".into()));
    fake.show(cx);
    shell.read_with(cx, |s, _| assert!(s.desk.teams().is_empty(), "the teams of Elif"));
    assert_eq!(told(&shell, cx), before, "what came before is no news");
}
