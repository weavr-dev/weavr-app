//! What teammates share, in the column of the main window: seen, told of once, asked with a click.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::{About, Overlay};
use weavr_app::ui::shell::Shell;
use weavr_app::ui::team_shares::SHARES_EVERY;
use weavr_app_model::keymap::Command;
use weavr_client::Request;

fn share(id: &str, name: &str) -> Value {
    json!({"session_id": id, "owner": "elif", "alias": name, "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]})
}

fn shared(cx: &mut TestAppContext, list: Value) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        fake.log_in();
        fake.shared = list;
    })
}

fn later(fake: &mut Fake, cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    fake.run(cx);
    cx.run_until_parked();
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn click_words(cx: &mut VisualTestContext, words: &str) {
    cx.run_until_parked();
    let place = cx.debug_bounds(format!("cut {words}").leak()).unwrap_or_else(|| panic!("no {words}"));
    cx.simulate_click(place.center(), Modifiers::default());
}

fn asks_about(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Dialog(dialog)) => match &dialog.about {
            About::Ask(share) => Some(share.name.clone()),
            _ => None,
        },
        _ => None,
    })
}

#[gpui::test]
fn it_is_in_the_column_and_one_click_asks(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx, json!([share("ses_far", "payments")]));
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut Team shares").is_some());
    assert!(told(&shell, cx).is_empty(), "how things were at the start is no news");
    click_words(cx, "@elif/payments");
    assert_eq!(asks_about(&shell, cx).as_deref(), Some("payments"));
    // Back to where it was opened: the terminals, not the settings.
    press(cx, "escape");
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    click_words(cx, "@elif/payments");
    cx.simulate_input("Which table?");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AskRemote { session_id, .. } if session_id == "ses_far")), 1);
}

#[gpui::test]
fn what_is_new_is_told_once_and_opens_with_a_click(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx, json!([share("ses_far", "payments")]));
    fake.shared = json!([share("ses_far", "payments"), share("ses_new", "orders")]);
    later(&mut fake, cx, SHARES_EVERY);
    assert_eq!(told(&shell, cx), ["@elif shares orders with you. Click to ask."]);
    let place = cx.debug_bounds("words @elif shares orders with you. Click to ask.").unwrap();
    cx.simulate_click(place.center(), Modifiers::default());
    assert_eq!(asks_about(&shell, cx).as_deref(), Some("orders"));
    press(cx, "escape");
    later(&mut fake, cx, SHARES_EVERY);
    assert!(told(&shell, cx).is_empty());
    // Several at once are one line.
    fake.shared = json!([share("ses_a", "a"), share("ses_b", "b")]);
    later(&mut fake, cx, SHARES_EVERY);
    assert_eq!(told(&shell, cx), ["2 more terminals are shared with you. You find them under Team shares."]);
}

/// Nobody sees a line in a window that is behind: it waits until the person is back.
#[gpui::test]
fn it_is_told_when_the_window_is_in_front_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx, json!([]));
    cx.deactivate_window();
    fake.shared = json!([share("ses_new", "orders")]);
    later(&mut fake, cx, SHARES_EVERY);
    assert!(told(&shell, cx).is_empty());
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    assert_eq!(told(&shell, cx).len(), 1);
}

#[gpui::test]
fn what_cannot_be_asked_says_why(cx: &mut TestAppContext) {
    let mut seen = share("ses_a", "seen");
    seen["capabilities"] = json!(["status"]);
    let mut away = share("ses_b", "away");
    away["state"] = json!("offline");
    let (_, shell, cx) = shared(cx, json!([seen, away]));
    click_words(cx, "@elif/seen");
    click_words(cx, "@elif/away");
    let told = told(&shell, cx);
    assert_eq!(told[1], "@elif/seen is shared with you to see its state only, not to ask.");
    assert_eq!(told[0], "The computer of @elif/away is offline.");
    assert_eq!(asks_about(&shell, cx), None);
}

#[gpui::test]
fn keys_and_the_command_list_reach_it_too(cx: &mut TestAppContext) {
    let (_, shell, cx) = shared(cx, json!([share("ses_far", "payments")]));
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "end");
    press(cx, "enter");
    assert_eq!(asks_about(&shell, cx).as_deref(), Some("payments"));
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "end");
    press(cx, "left");
    press(cx, "left");
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut @elif/payments").is_none(), "folded");
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("paym");
    press(cx, "enter");
    assert_eq!(asks_about(&shell, cx).as_deref(), Some("payments"));
}

/// Local work asks no server for anything (WR-PRD-01).
#[gpui::test]
fn without_an_account_nothing_is_asked(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    later(&mut fake, cx, SHARES_EVERY * 10);
    assert_eq!(fake.count(|r| matches!(r, Request::TeamSessions | Request::Teams | Request::TeamMembers { .. })), 0);
}

/// Elif shares two terminals with one name, on two computers.
fn namesakes(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let on = |id: &str, device: &str| {
        let mut one = share(id, "payments");
        one["device"] = json!(device);
        one
    };
    shared(cx, json!([on("ses_a", "laptop"), on("ses_b", "desk"), share("ses_c", "docs")]))
}

/// The name alone would reach whichever comes first.
#[gpui::test]
fn of_two_with_one_name_the_chosen_one_is_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = namesakes(cx);
    for (id, device) in [("ses_b", "desk"), ("ses_a", "laptop")] {
        click_words(cx, &format!("{device} · free"));
        cx.run_until_parked();
        let title = format!("words Ask the agent in payments ({device}) of @elif");
        assert!(cx.debug_bounds(title.leak()).is_some(), "{device}");
        cx.simulate_input("Which table?");
        press(cx, "enter");
        fake.run(cx);
        let asked = |r: &Request| match r {
            Request::AskRemote { session_id, .. } => Some(session_id.clone()),
            _ => None,
        };
        assert_eq!(fake.asked.iter().filter_map(asked).collect::<Vec<_>>(), [id], "{device}");
        fake.asked.clear();
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    }
    // A name that is there once needs no more.
    click_words(cx, "@elif/docs");
    cx.run_until_parked();
    assert!(cx.debug_bounds("words Ask the agent in docs of @elif").is_some());
    // What was begun for one is not in the field of the other.
    press(cx, "escape");
    click_words(cx, "desk · free");
    cx.simulate_input("Only for the desk");
    press(cx, "escape");
    click_words(cx, "laptop · free");
    shell.read_with(cx, |s, cx| match &s.overlay {
        Some(Overlay::Dialog(dialog)) => assert_eq!(dialog.field.read(cx).text(), ""),
        _ => panic!("no question"),
    });
}

#[gpui::test]
fn an_answer_says_which_of_two_it_is_from(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = namesakes(cx);
    let sent = |status: &str, unread: bool| {
        vec![json!({"request_id": "req_1", "owner": "elif", "alias": "payments", "session_id": "ses_b",
            "question": "Which table?", "status": status, "answer": "In refunds.", "unread": unread, "tell": true})]
    };
    fake.sent = sent("sending", false);
    fake.show(cx);
    fake.sent = sent("answered", true);
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["@elif/payments (desk) answered. Click to read."]);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut @elif · payments (desk)").is_some());
    assert!(cx.debug_bounds("words You asked in payments (desk) of @elif").is_some());
}

#[gpui::test]
fn a_new_share_with_a_known_name_says_where_it_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx, json!([share("ses_a", "payments")]));
    let mut second = share("ses_b", "payments");
    second["device"] = json!("desk");
    fake.shared.as_array_mut().unwrap().push(second);
    later(&mut fake, cx, SHARES_EVERY);
    assert_eq!(told(&shell, cx), ["@elif shares payments (desk) with you. Click to ask."]);
}
