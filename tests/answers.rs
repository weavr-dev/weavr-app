//! What a person asked and how it ended: new until some surface has shown it. And who answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_client::Request;

/// One question to Elif, as a service lists it that keeps what is unread.
fn asked(fake: &mut Fake, status: &str, unread: bool) {
    fake.sent = vec![json!({"request_id": "req_1", "owner": "elif", "alias": "payments", "question": "Which table?",
        "status": status, "answer": "In refunds.", "unread": unread, "tell": true})];
}

fn unread(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |s, _| s.unread.len())
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |s, _| s.messages.len())
}

fn reads(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::Conversation { request_id } if request_id == "req_1"))
}

#[gpui::test]
fn an_answer_that_came_while_the_app_was_closed_is_new_until_it_is_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        asked(fake, "answered", true);
    });
    assert_eq!((unread(&shell, cx), told(&shell, cx), reads(&fake)), (1, 0, 0));
    assert!(cx.debug_bounds("cut Answers for you: 1").is_some());
    // Beside a question that waits it is said too, and in the list not by a colour alone.
    fake.question(|q| q["request_id"] = json!("req_2"));
    fake.show(cx);
    assert!(cx.debug_bounds("cut Questions: 1 · answers: 1").is_some());
    shell.update_in(cx, |s, window, cx| s.open_questions(None, window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut new answer").is_some());
    fake.look.questions = Some(Vec::new());
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    shell.update_in(cx, |s, window, cx| s.open_questions(None, window, cx));
    assert_eq!(unread(&shell, cx), 0);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(None, window, cx));
    // A look that was on its way before the service heard of it.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.sent[0]["unread"] = json!(true);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), reads(&fake)), (0, 1), "the service is told once");
}

#[gpui::test]
fn an_answer_stays_new_when_the_service_does_not_hear_that_it_was_read(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        asked(fake, "answered", true);
        fake.refuse = Some("internal");
    });
    shell.update_in(cx, |s, window, cx| s.open_questions(None, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.sent[0]["updated_ms"] = json!(9);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), told(&shell, cx)), (1, 0));
}

/// The service calls it unread a moment after it came: one message, not two.
#[gpui::test]
fn an_answer_is_told_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    for (status, unread) in [("sending", false), ("answered", false), ("answered", true)] {
        asked(&mut fake, status, unread);
        fake.show(cx);
    }
    assert_eq!((unread(&shell, cx), told(&shell, cx)), (1, 1));
    shell.update(cx, |s, _| s.messages.clear());
    fake.sent[0]["updated_ms"] = json!(9);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), told(&shell, cx)), (1, 0));
}

#[gpui::test]
fn an_answer_that_was_read_elsewhere_is_not_new_here(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    asked(&mut fake, "answered", true);
    fake.show(cx);
    asked(&mut fake, "answered", false);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), reads(&fake)), (0, 0));
}

#[gpui::test]
fn only_a_window_in_front_reads_an_answer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    asked(&mut fake, "sending", false);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    cx.deactivate_window();
    asked(&mut fake, "answered", true);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), reads(&fake)), (1, 0), "the panel is open, but nobody looks");
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    assert_eq!((unread(&shell, cx), reads(&fake)), (0, 1));
}

#[gpui::test]
fn an_answer_that_comes_into_the_open_panel_is_read_at_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    asked(&mut fake, "sending", false);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    asked(&mut fake, "answered", true);
    fake.show(cx);
    assert_eq!((unread(&shell, cx), told(&shell, cx), reads(&fake)), (0, 0, 1));
}

#[gpui::test]
fn the_owner_can_answer_also_where_an_agent_could(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.question(|_| {});
    fake.show(cx);
    assert!(cx.debug_bounds("button Accept").is_some());
    assert!(click(cx, "Write the answer"));
    fake.run(cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("button Send the answer").is_some());
    // Opened and left empty: nothing was decided.
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.open_questions(Some("req_1".into()), window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("button Send the answer").is_none());
    read_it();
    assert!(click(cx, "Accept"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 1);
}

#[gpui::test]
fn where_no_agent_is_open_the_owner_can_only_write(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    fake.question(|q| q["way"] = json!("none"));
    fake.show(cx);
    assert!(cx.debug_bounds("button Accept").is_none());
    assert!(cx.debug_bounds("button Write the answer").is_some());
}

const WARNING: &str = "words No agent is open in api now. Until you open one there, you answer the questions yourself.";

#[gpui::test]
fn who_shares_a_plain_shell_for_questions_is_warned(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    for (stages, warned) in [(&[(2, "idle")][..], true), (&[(1, "idle")], false)] {
        fake.stage(stages);
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
        fake.run(cx);
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds(WARNING).is_some(), warned);
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    }
}

#[gpui::test]
fn a_teammates_plain_shell_can_be_asked_and_it_is_said_who_answers(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.shared = json!([{"session_id": "ses_b", "owner": "elif", "alias": "b", "device": "laptop", "provider": null,
        "state": "unknown", "capabilities": ["ask"]}]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(click(cx, "Ask its owner"));
    cx.run_until_parked();
    assert!(cx.debug_bounds("words Ask elif about b").is_some());
    let note = "words No agent is open there now. elif sees your question and can answer it, or open an agent.";
    assert!(cx.debug_bounds(note).is_some());
}
