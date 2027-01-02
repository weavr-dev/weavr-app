//! Questions of teammates and to them: told apart in the list, and in the words that the
//! terminal interface uses.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_client::Request;

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

#[gpui::test]
fn the_card_asks_and_its_yes_is_the_last_button(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.question(|q| q["expires_ms"] = json!(now_ms() + 23 * 3_600_000 + 60_000));
    });
    assert!(there(cx, "cut Question from @elif"));
    let ask =
        "words May your agent in api answer? It has the permissions you gave it there, and its answer goes to @elif by itself.";
    assert!(there(cx, ask));
    assert!(there(cx, "cut 23 h left to answer"), "not read as the end of the share");
    let places = ["Later", "No", "Write the answer", "Yes"].map(|name| cx.debug_bounds(format!("button {name}").leak()).unwrap());
    assert!(places.windows(2).all(|two| two[0].right() < two[1].left()), "{places:?}");
    assert!(places.iter().all(|place| place.top() == places[0].top()));
    read_it(cx);
    assert!(click(cx, "Yes"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 1);
}

#[gpui::test]
fn the_card_says_when_its_owner_reads_the_answer_first(cx: &mut TestAppContext) {
    let (_, _, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.question(|q| q["approve_answer"] = json!(true));
    });
    let ask = weavr_app_model::text::Texts::new(weavr_app_model::text::Lang::En)
        .with("questions.way_read", &[("terminal", "api"), ("who", "elif")]);
    assert!(there(cx, &format!("words {ask}")));
}

/// The question ends with the share it came by.
#[gpui::test]
fn the_time_is_that_of_the_share_if_that_ends_first(cx: &mut TestAppContext) {
    let (_, _, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.question(|q| q["expires_ms"] = json!(now_ms() + 23 * 3_600_000));
        let ends = weavr_types::iso8601_utc(now_ms() + 58 * 60_000 + 30_000);
        let held = json!({"id": "grt_1", "session_id": id(1), "session_alias": "api", "grantee": "elif", "team": "Shop",
            "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
        fake.look.shares = vec![serde_json::from_value(held).unwrap()];
    });
    assert!(there(cx, "cut 58 min left to answer"));
}

#[gpui::test]
fn it_is_said_that_the_agent_answers_and_that_the_answer_went(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.question(|_| {});
    });
    // It waits until the agent is free.
    fake.question(|q| (q["status"], q["updated_ms"], q["queued"]) = (json!("running"), json!(2), json!(true)));
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["Waits for your agent: @elif."]);
    fake.question(|q| (q["status"], q["updated_ms"]) = (json!("running"), json!(2)));
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["Your agent is answering @elif."]);
    fake.question(|q| (q["status"], q["updated_ms"], q["draft"]) = (json!("answered"), json!(3), json!("In refunds.")));
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["The answer went to @elif. Click to read."]);
    let place = cx.debug_bounds("words The answer went to @elif. Click to read.").unwrap();
    cx.simulate_click(place.center(), Modifiers::default());
    assert!(there(cx, "words In refunds."));
}

fn waiting(fake: &mut Fake, what: serde_json::Value) {
    fake.question(|q| {
        let since = json!(now_ms() - 5 * 60_000 - 1000);
        (q["status"], q["updated_ms"], q["queued"], q["waits_for"]) = (json!("running"), since, json!(true), what);
    });
}

/// It is said what the agent is waited for, and nobody has to wait for it.
#[gpui::test]
fn a_question_that_waits_can_be_answered_or_refused(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        waiting(fake, json!("needs_owner"));
    });
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    assert!(there(cx, "words Your agent has a question for you on its screen. Answer that first; then it gets this one."));
    assert!(there(cx, "words waits for your agent · 5 min"), "not that it is being answered");
    assert!(there(cx, "button Close") && !there(cx, "button Yes"));
    assert!(click(cx, "Write the answer"));
    cx.simulate_input("In refunds.");
    // What it waits for changes, and what is written stays.
    waiting(&mut fake, json!("typing"));
    fake.show(cx);
    assert!(there(cx, "words In refunds."));
    assert!(click_seen(cx, "Send the answer"));
    fake.run(cx);
    let released = |r: &Request| matches!(r, Request::InboxRelease { text: Some(text), .. } if text == "In refunds.");
    assert_eq!(fake.count(released), 1);

    waiting(&mut fake, json!("busy"));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    assert!(click_seen(cx, "No"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxDecline { .. })), 1);
}

#[gpui::test]
fn an_older_service_does_not_say_what_a_question_waits_for(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        waiting(fake, json!(null));
    });
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    assert!(there(cx, "words Waiting for your agent to be free and its input row to be empty…"));
    assert!(there(cx, "button Close") && !there(cx, "button Write the answer") && !there(cx, "button No"));
}

fn sent(n: u8, question: &str, status: &str, minutes: i64) -> serde_json::Value {
    json!({"request_id": format!("req_{n}"), "owner": "elif", "alias": "orders", "question": question,
        "status": status, "answer": "In refunds.", "unread": false, "updated_ms": now_ms() - minutes * 60_000 - 1000})
}

#[gpui::test]
fn questions_are_told_apart_in_the_list(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.sent = vec![
            sent(7, "Which table\nholds refunds?", "answered", 5),
            sent(8, "May I rename the column?", "declined", 120),
            sent(9, "Who owns it?", "answered", 3 * 1440),
        ];
    });
    shell.update_in(cx, |s, window, cx| s.open_questions(None, window, cx));
    for words in ["cut Which table holds refunds?", "cut May I rename the column?", "cut @elif · orders"] {
        assert!(there(cx, words), "{words}");
    }
    for words in ["words answered · 5 min", "words said no · 2 h", "words answered · 3 d"] {
        assert!(there(cx, words), "{words}");
    }
}

/// What a no is, it is not an answer to read.
#[gpui::test]
fn a_no_is_said_as_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.sent = vec![sent(7, "Which table?", "sending", 0), sent(8, "Who owns it?", "sending", 0)];
    });
    fake.sent[0]["status"] = json!("declined");
    fake.sent[0]["unread"] = json!(true);
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["@elif said no. Click to see."]);
    // It is no answer to read, so nothing is counted.
    assert!(there(cx, "foot questions") && !there(cx, "foot count questions"));
    fake.sent[1]["status"] = json!("answered");
    fake.sent[1]["unread"] = json!(true);
    fake.show(cx);
    assert_eq!(told(&shell, cx)[0], "@elif/orders answered. Click to read.");
    assert!(there(cx, "foot count questions"));
}

/// `1 waiting for you` looks like a button, and is one.
#[gpui::test]
fn the_counts_go_to_what_they_count(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(2, "working"), (3, "waiting")]);
    fake.show(cx);
    let go = |fake: &mut Fake, cx: &mut VisualTestContext, words: &str| {
        cx.run_until_parked();
        let place = cx.debug_bounds(format!("words {words}").leak()).unwrap();
        cx.simulate_click(place.center(), Modifiers::default());
        fake.run(cx);
        shell.read_with(cx, |s, _| s.current())
    };
    assert_eq!(go(&mut fake, cx, "1 waiting for you"), Some(id(3)));
    assert_eq!(go(&mut fake, cx, "1 working"), Some(id(2)));
    shell.read_with(cx, |s, _| assert!(!matches!(s.overlay, Some(Overlay::Menu { .. }))));
}
