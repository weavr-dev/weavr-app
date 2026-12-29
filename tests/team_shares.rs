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

/// A terminal that elif shares live, and with it what else is allowed there.
fn live(grant: &str, more: &[&str]) -> Value {
    let mut one = share("ses_live", "orders");
    let end = weavr_types::iso8601_utc(weavr_app::ui::shell::now_ms() + 600_000);
    one["capabilities"] = json!([&["discover", "status", "view"], more].concat());
    one["live"] = json!({"grant_id": grant, "owner_account_id": "acc_elif", "device_id": "dev_1", "types": false,
        "expires_at": end, "available": true});
    one
}

const OPENS: &str =
    "@elif/orders opens in your browser. Log in there as @can if it asks, and type the code that @elif tells you.";

/// `remote-2`: who is let watch learns of it, and one click opens the page for it.
#[gpui::test]
fn what_is_shared_live_is_told_and_opens_in_the_browser(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx, json!([share("ses_live", "orders")]));
    // The terminal was known already, to be asked.
    fake.shared = json!([live("grt_1", &["ask"])]);
    later(&mut fake, cx, SHARES_EVERY);
    let words = "@elif shares orders with you live. Click to watch it in your browser. @elif tells you the code for it.";
    assert_eq!(told(&shell, cx), [words]);
    // Whatever is open stays: nothing is opened here.
    shell.update_in(cx, |s, window, cx| s.open_settings(window, cx));
    cx.run_until_parked();
    let place = cx.debug_bounds(format!("words {words}").leak()).unwrap();
    cx.simulate_click(place.center(), Modifiers::default());
    assert_eq!(cx.opened_url().as_deref(), Some("https://weavr.example/shared/grt_1"));
    assert_eq!((told(&shell, cx), asks_about(&shell, cx)), (vec![OPENS.to_owned()], None));
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(_)))));
    // Shared once more it is another page.
    fake.shared = json!([live("grt_2", &["ask"])]);
    later(&mut fake, cx, SHARES_EVERY);
    assert_eq!(told(&shell, cx).first().map(String::as_str), Some(words));
}

/// The row opens what can be done there. Where both are shared it asks, and its sign watches.
#[gpui::test]
fn a_row_that_is_shared_live_opens_it(cx: &mut TestAppContext) {
    for (grant, more, asks) in [("grt_1", &["ask"][..], true), ("grt_2", &[][..], false)] {
        let page = format!("https://weavr.example/shared/{grant}");
        let (_, shell, cx) = shared(cx, json!([live(grant, more)]));
        cx.run_until_parked();
        assert!(cx.debug_bounds("cut live · free · laptop").is_some());
        click_words(cx, "@elif/orders");
        assert_eq!((asks_about(&shell, cx).is_some(), cx.opened_url().as_ref() == Some(&page)), (asks, !asks));
        press(cx, "escape");
        cx.run_until_parked();
        let sign = cx.debug_bounds("watch ses_live").expect("no sign").center();
        cx.simulate_click(sign, Modifiers::default());
        assert_eq!((cx.opened_url(), asks_about(&shell, cx)), (Some(page), None));
    }
}

#[gpui::test]
fn the_command_list_has_both_ways(cx: &mut TestAppContext) {
    let (_, shell, cx) = shared(cx, json!([live("grt_1", &["ask"])]));
    let act = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        let all = shell.read_with(cx, |s, cx| s.palette_items("orders", cx));
        all.iter().map(|item| item.detail.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(act(&shell, cx), ["Watch in the browser · free · laptop", "free · laptop"]);
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("orders");
    press(cx, "enter");
    assert_eq!(cx.opened_url().as_deref(), Some("https://weavr.example/shared/grt_1"));
}

/// The Weavr there is too old, or the server's address is none that is opened from here.
#[gpui::test]
fn what_cannot_be_watched_opens_nothing_and_says_why(cx: &mut TestAppContext) {
    let mut old = live("grt_1", &[]);
    old["live"]["available"] = json!(false);
    let (mut fake, shell, cx) = shared(cx, json!([old]));
    click_words(cx, "@elif/orders");
    assert_eq!(told(&shell, cx), ["@elif/orders cannot be watched: Weavr is too old on that computer. @elif has to update it."]);
    fake.shared = json!([live("grt_1", &[])]);
    fake.look.account.as_mut().unwrap().server = "http://weavr.example".into();
    fake.show(cx);
    later(&mut fake, cx, SHARES_EVERY);
    click_words(cx, "@elif/orders");
    assert_eq!(told(&shell, cx)[0], "The server gave an address that is not opened from here.");
    assert_eq!(cx.opened_url(), None);
}

/// The page of the team says what this person may do, in the words of the one who shares.
#[gpui::test]
fn the_team_page_says_what_one_may_do_with_each(cx: &mut TestAppContext) {
    let mut seen = share("ses_seen", "docs");
    seen["capabilities"] = json!(["discover", "status"]);
    let (mut fake, shell, cx) = shared(cx, json!([live("grt_1", &[]), share("ses_far", "payments"), seen]));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(weavr_app::ui::overlay::Page::Team, window, cx));
    fake.run(cx);
    cx.run_until_parked();
    let there = |words: &str, cx: &mut VisualTestContext| cx.debug_bounds(format!("words {words}").leak()).is_some();
    let ends = ["9", "10"].map(|n| format!("you may watch live, without typing · ends in {n} min"));
    assert!(ends.iter().any(|words| there(words, cx)));
    assert!(there("you may see it and ask its agent", cx) && there("you may only see it and its state", cx));
    assert!(click_seen(cx, "Watch in the browser"));
    assert_eq!(cx.opened_url().as_deref(), Some("https://weavr.example/shared/grt_1"));
    // The end is that of the live sharing alone.
    fake.shared = json!([live("grt_1", &["ask"])]);
    later(&mut fake, cx, SHARES_EVERY);
    let both = ends.map(|words| format!("{words} · you may see it and ask its agent"));
    assert!(both.iter().any(|words| there(words, cx)));
}
