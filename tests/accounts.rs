//! The accounts of this computer on the Team page: `identity-3` AC-16 and what its section 5 says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_client::{RelayError, RemoteConnected, RemoteStatus, Request, Response};

const AS_ELIF: &str = "words Logged in as elif. This computer is called desk.";
const AS_DENIZ: &str = "words Logged in as deniz. This computer is called desk.";

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn open_page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
}

/// Elif is active and Deniz is kept; the page of the team is open.
fn two_accounts(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in_as("elif", "acc_elif");
        fake.kept = Some(vec![kept("deniz")]);
        // Nobody of the same name in the team.
        fake.members.clear();
    });
    open_page(&mut fake, &shell, cx);
    (fake, shell, cx)
}

fn is_live(fake: &mut Fake, cx: &mut VisualTestContext) {
    let browser = RemoteConnected { browser_id: "b1".into(), label: "Firefox".into(), since_ms: 1, near: false };
    fake.look.remote = Some(RemoteStatus { on: true, connected: vec![browser], ..RemoteStatus::default() });
    fake.show(cx);
}

fn presses(fake: &mut Fake, label: &str, cx: &mut VisualTestContext) {
    assert!(click_seen(cx, label), "{label}");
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

fn uses(fake: &Fake) -> Vec<bool> {
    let of = |r: &Request| if let Request::AccountUse { end_live, .. } = r { Some(*end_live) } else { None };
    fake.asked.iter().filter_map(of).collect()
}

fn logins(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::AccountAdd { .. } | Request::LoginStart { .. }))
}

/// There and back, each with one press: no code, no window, and it says who one is.
#[gpui::test]
fn ac_16_one_press_switches_and_one_more_goes_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    assert!(there(cx, AS_ELIF) && there(cx, "cut @deniz") && there(cx, "words active"));
    assert!(there(
        cx,
        "words Switching pauses what you share here until you are back, and turns remote access off. Your terminals go on."
    ));
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, AS_DENIZ) && there(cx, "cut @elif"));
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Team))), "no window"));
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, AS_ELIF));
    let told = told(&shell, cx);
    assert_eq!(told, ["You are @elif now.", "You are @deniz now."], "the newest first");
    assert_eq!((uses(&fake), logins(&fake)), (vec![false, false], 0));
}

/// While the relay is asked the row says so, and a second press does nothing.
#[gpui::test]
fn ac_16_a_switch_is_asked_for_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    fake.kept.as_mut().unwrap().push(kept("can"));
    open_page(&mut fake, &shell, cx);
    assert!(click_seen(cx, "Switch"));
    let held = fake.hold(|r| matches!(r, Request::AccountUse { .. }), cx);
    assert_eq!(held.len(), 1);
    assert!(there(cx, "words Switching…"));
    for other in ["Switch", "Remove @deniz from this computer…", "Add another account…"] {
        click_seen(cx, other);
        fake.run(cx);
    }
    assert_eq!((uses(&fake).len(), logins(&fake)), (1, 0));
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
    held.into_iter().for_each(|held| held.go_on(&mut fake, cx));
    assert!(!there(cx, "words Switching…") && !there(cx, AS_ELIF));
}

/// AC-5: a question comes only where something live would end, and it begins with leaving it.
#[gpui::test]
fn ac_5_something_live_is_asked_about_first(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = two_accounts(cx);
    is_live(&mut fake, cx);
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, "words Switch to @deniz?") && there(cx, "words Firefox is connected to this computer"));
    press(cx, "enter");
    fake.run(cx);
    assert!(there(cx, AS_ELIF), "the keyboard is on Cancel");
    presses(&mut fake, "Switch", cx);
    presses(&mut fake, "End it and switch", cx);
    assert!(there(cx, AS_DENIZ));
    assert_eq!(uses(&fake), [false, false, true]);
}

/// No window opens over what somebody does by now.
#[gpui::test]
fn a_closed_page_opens_nothing_by_itself(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    is_live(&mut fake, cx);
    for login_needed in [false, true] {
        open_page(&mut fake, &shell, cx);
        assert!(click_seen(cx, "Switch"));
        let held = fake.hold(|r| matches!(r, Request::AccountUse { .. }), cx);
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
        fake.kept.as_mut().unwrap()[0].login_needed = login_needed;
        held.into_iter().for_each(|held| held.go_on(&mut fake, cx));
        shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    }
    let told = told(&shell, cx);
    assert!(told[1].starts_with("Not changed to @deniz yet") && told[0].contains("needs a login"), "{told:?}");
    assert_eq!((logins(&fake), cx.opened_url()), (0, None));
}

/// AC-4: refused by the relay, or known to be: the login by code, and Elif stays active meanwhile.
#[gpui::test]
fn ac_4_an_account_that_needs_a_login_gets_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    fake.kept.as_mut().unwrap()[0].login_needed = true;
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, "words The server no longer accepts this computer for @deniz, so this account needs a login."));
    assert!(there(cx, "words Waiting for you to confirm. @elif stays active until then, and stays on this computer afterwards."));
    assert_eq!(cx.opened_url().as_deref(), Some("https://github.com/login/device"));
    assert!(click(cx, "Stop waiting"));
    open_page(&mut fake, &shell, cx);
    assert!(there(cx, "words needs a login"));
    presses(&mut fake, "Log in", cx);
    let at = |r: &Request| matches!(r, Request::AccountAdd { server, .. } if server == "https://weavr.example");
    assert_eq!((fake.count(at), uses(&fake).len()), (2, 1));
}

/// AC-8: the new account is active, the one before stays, and nothing of it is shown.
#[gpui::test]
fn ac_8_another_account_is_added_and_the_earlier_one_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    presses(&mut fake, "Add another account…", cx);
    assert!(there(cx, "words Waiting for you to confirm. @elif stays active until then, and stays on this computer afterwards."));
    // Asked as Elif, and answered when Can is here.
    shell.clone().update_in(cx, |s, window, cx| s.load_team(window, cx));
    let late = fake.hold(|r| matches!(r, Request::Teams), cx);
    assert_eq!(late.len(), 1);
    fake.kept.as_mut().unwrap().push(kept("elif"));
    fake.log_in_as("can", "acc_can");
    fake.logins.push(logged_in("can", false, None));
    fake.relay = Some(RelayError::Unreachable("no route".into()));
    a_moment_later(&mut fake, cx);
    let teams =
        Response::Teams { teams: vec![serde_json::json!({"id": "team_e", "name": "Of Elif", "role": "owner"})], active: None };
    late.into_iter().for_each(|held| held.answer(teams.clone(), cx));
    fake.run(cx);
    assert!(there(cx, "words Logged in as can. This computer is called desk."));
    assert!(there(cx, "cut @elif") && there(cx, "cut @deniz"));
    shell.read_with(cx, |s, _| assert!(s.desk.teams().is_empty(), "the teams of Elif"));
    assert!(told(&shell, cx).contains(&"You are @can now.".to_owned()));
}

#[gpui::test]
fn who_stops_waiting_stays_who_they_are(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = two_accounts(cx);
    presses(&mut fake, "Add another account…", cx);
    assert!(click(cx, "Stop waiting"));
    fake.logins.push(logged_in("can", false, None));
    a_moment_later(&mut fake, cx);
    assert!(there(cx, AS_ELIF));
    assert_eq!(fake.count(|r| matches!(r, Request::LoginWait { .. } | Request::Logout)), 0);
}

#[gpui::test]
fn a_login_the_server_still_lists_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    presses(&mut fake, "Add another account…", cx);
    fake.logins.push(logged_in("deniz", false, Some(RelayError::Unreachable("no route".into()))));
    a_moment_later(&mut fake, cx);
    let told = told(&shell, cx);
    assert!(told.iter().any(|t| t.starts_with("You are @deniz now. But the server")), "{told:?}");
}

/// The login brought Can in while something is live: that one is asked about, and nobody else.
#[gpui::test]
fn an_account_that_came_while_something_is_live_is_asked_about(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = two_accounts(cx);
    is_live(&mut fake, cx);
    presses(&mut fake, "Add another account…", cx);
    fake.kept.as_mut().unwrap().push(kept("can"));
    fake.logins.push(Response::Error { code: "live_now".into() });
    a_moment_later(&mut fake, cx);
    assert!(there(cx, "words Switch to @can?"));
    presses(&mut fake, "End it and switch", cx);
    assert!(there(cx, "words Logged in as can. This computer is called desk."));
}

/// The browser was logged in at GitHub with the account that is active.
#[gpui::test]
fn the_same_account_again_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    presses(&mut fake, "Add another account…", cx);
    fake.logins.push(logged_in("elif", true, None));
    a_moment_later(&mut fake, cx);
    let same = "GitHub confirmed @elif again, so nothing changed. Choose the other account there, or add it there first.";
    assert!(there(cx, &format!("words {same}")) && there(cx, AS_ELIF));
    assert_eq!(told(&shell, cx), Vec::<String>::new(), "the page says it");
    presses(&mut fake, "Try again", cx);
    assert_eq!(logins(&fake), 2);
    // The page may be closed while the browser is in front.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.logins.push(logged_in("elif", true, None));
    a_moment_later(&mut fake, cx);
    assert_eq!(told(&shell, cx), [same]);
}

/// AC-10: asked about first; the active account is not touched by it.
#[gpui::test]
fn ac_10_a_kept_account_is_removed_after_a_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    presses(&mut fake, "Remove @deniz from this computer…", cx);
    assert!(there(cx, "words Remove @deniz from this computer?"));
    assert_eq!(fake.count(|r| matches!(r, Request::AccountRemove { .. })), 0);
    fake.relay = Some(RelayError::Unreachable("no route".into()));
    presses(&mut fake, "Remove", cx);
    assert!(there(cx, AS_ELIF) && !there(cx, "cut @deniz"));
    let told = told(&shell, cx);
    assert!(told.iter().any(|t| t.contains("https://weavr.example could not be told")), "{told:?}");
}

/// AC-9: in local use the kept accounts are offered, and one press leads back to one.
#[gpui::test]
fn ac_9_after_a_logout_the_kept_accounts_are_offered(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = two_accounts(cx);
    presses(&mut fake, "Log out", cx);
    assert!(there(
        cx,
        "words This computer leaves the account and its shares end. Your terminals and local work stay as they are. The other accounts stay on this computer."
    ));
    presses(&mut fake, "Log out", cx);
    assert!(there(cx, "button Log in with GitHub") && there(cx, "words Also on this computer:"));
    assert!(there(cx, "cut @deniz") && !there(cx, "cut @elif"));
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, AS_DENIZ));
}

/// What the service refuses is said in words, and the list is as before.
#[gpui::test]
fn a_refusal_changes_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    for (code, says) in [
        ("credential_unreadable", "cannot be read from the system's store"),
        ("keyring_locked", "in the keyring of this desktop"),
        ("switch_failed: disk full", "could not be written"),
        ("no_answer", ""),
    ] {
        fake.refuse = Some(code);
        presses(&mut fake, "Switch", cx);
        shell.read_with(cx, |s, _| assert!(s.desk.trouble.as_ref().is_some_and(|t| t.contains(says)), "{code}"));
        assert!(there(cx, AS_ELIF) && there(cx, "cut @deniz"));
    }
    fake.refuse = Some("too_many_accounts");
    presses(&mut fake, "Add another account…", cx);
    shell.read_with(cx, |s, _| assert!(s.desk.trouble.as_ref().unwrap().contains("Five accounts")));
}

/// A service from before has no list and does nothing; it is named as the reason.
#[gpui::test]
fn an_older_service_is_named_as_the_reason(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_accounts(cx);
    fake.kept = None;
    open_page(&mut fake, &shell, cx);
    assert!(there(cx, AS_ELIF) && !there(cx, "cut @deniz"));
    shell.read_with(cx, |s, _| assert!(s.desk.trouble.is_none(), "nobody asked for anything"));
    presses(&mut fake, "Add another account…", cx);
    shell.read_with(cx, |s, _| assert!(s.desk.trouble.as_ref().unwrap().contains("older than this app")));
}

/// Added and switched in a terminal while the page is open: the list is asked for again.
#[gpui::test]
fn a_switch_made_elsewhere_is_shown(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = two_accounts(cx);
    fake.kept = Some(vec![kept("elif")]);
    fake.log_in_as("zeynep", "acc_zeynep");
    fake.show(cx);
    fake.run(cx);
    assert!(there(cx, "words Logged in as zeynep. This computer is called desk."));
    assert!(there(cx, "cut @zeynep") && there(cx, "cut @elif") && !there(cx, "cut @deniz"));
    presses(&mut fake, "Switch", cx);
    assert!(there(cx, AS_ELIF));
}
