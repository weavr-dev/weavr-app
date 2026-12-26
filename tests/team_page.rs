//! The Team page: its buttons say what they do, and it shows who is in the team now.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::team_shares::SHARES_EVERY;
use weavr_client::{RelayError, Request};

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

/// Elif, on the page of the team.
fn elif_at_the_page(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.log_in_as("elif", "acc_elif"));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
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
