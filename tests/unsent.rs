//! What was written and not sent: it outlives the window, and goes once it was sent or cleared.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app::ui::unsent::PAUSE;
use weavr_app_model::team::{Theirs, theirs};
use weavr_client::Request;

fn payments() -> serde_json::Value {
    json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}])
}

fn share() -> Theirs {
    theirs(&payments()).remove(0)
}

fn asked_yourself(fake: &mut Fake, cx: &mut VisualTestContext) {
    fake.log_in();
    fake.question(|q| q["way"] = json!("yourself"));
    fake.show(cx);
}

/// What the file holds, or nothing when there is none.
fn kept(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    cx.executor().advance_clock(PAUSE);
    cx.run_until_parked();
    let file = shell.read_with(cx, |s, _| s.unsent_file.clone());
    std::fs::read_to_string(file).unwrap_or_default()
}

fn dialog_text(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| match &s.overlay {
        Some(Overlay::Dialog(dialog)) => dialog.field.read(cx).text().to_owned(),
        _ => panic!("no dialog"),
    })
}

#[gpui::test]
fn an_answer_and_a_question_are_there_in_the_next_window(cx: &mut TestAppContext) {
    let (_first, _) = {
        let (mut fake, shell, cx) = at_work(cx);
        asked_yourself(&mut fake, cx);
        shell.update_in(cx, |s, window, cx| s.write_answer("req_1", window, cx));
        cx.simulate_input("In refunds");
        shell.update_in(cx, |s, window, cx| s.open_ask(share(), window, cx));
        cx.simulate_input("Which port");
        assert!(kept(&shell, cx).contains("In refunds"));
        // Closed in the middle of a word: that is kept, too.
        cx.simulate_input("?");
        cx.update(|window, cx| {
            shell.update(cx, |s, cx| {
                s.start_again = Some(std::rc::Rc::new(|| true));
                s.reopen(window, cx);
            })
        });
        (fake, shell)
    };

    let (mut fake, shell, cx) = at_work(cx);
    fake.shared = payments();
    // Before the service says which questions wait, nothing is forgotten.
    fake.show(cx);
    assert!(kept(&shell, cx).contains("In refunds"));
    asked_yourself(&mut fake, cx);
    shell.read_with(cx, |s, cx| assert_eq!(s.written["req_1"].read(cx).text(), "In refunds"));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(click(cx, "Finish your question"), "the list says that something was begun");
    cx.run_until_parked();
    assert_eq!(dialog_text(&shell, cx), "Which port?");
    // Esc is no decision about the text.
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.open_ask(share(), window, cx));
    assert_eq!(dialog_text(&shell, cx), "Which port?");
}

#[gpui::test]
fn what_was_sent_or_cleared_is_kept_no_longer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    asked_yourself(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.write_answer("req_1", window, cx));
    cx.simulate_input("In refunds");
    assert!(kept(&shell, cx).contains("In refunds"));
    read_it(cx);
    assert!(click(cx, "Send the answer"));
    fake.run(cx);
    fake.question(|q| (q["way"], q["status"]) = (json!("yourself"), json!("answered")));
    fake.show(cx);
    assert_eq!(kept(&shell, cx), "", "answered");

    shell.update_in(cx, |s, window, cx| s.open_ask(share(), window, cx));
    cx.simulate_input("Which port?");
    assert!(kept(&shell, cx).contains("Which port?"));
    cx.simulate_keystrokes("ctrl-a backspace");
    assert_eq!(kept(&shell, cx), "", "cleared: no file stays");
    cx.simulate_input("Which port?");
    fake.refuse_ask = true;
    press(cx, "enter");
    fake.run(cx);
    assert!(kept(&shell, cx).contains("Which port?"), "refused");
    fake.refuse_ask = false;
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(kept(&shell, cx), "", "sent");
}

/// It may have arrived: it is neither sent again by itself nor does the window wait for ever.
#[gpui::test]
fn a_reply_that_cannot_be_read_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    for unreadable in [json!({"what": "is this"}), json!(null)] {
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| s.open_ask(share(), window, cx));
        cx.simulate_input("Which port?");
        press(cx, "enter");
        fake.unreadable = Some(unreadable);
        fake.run(cx);
        shell.read_with(cx, |s, _| {
            let Some(Overlay::Dialog(dialog)) = &s.overlay else { panic!("it is still open") };
            assert!(!dialog.sent);
            assert!(dialog.wrong.as_ref().unwrap().contains("Look before you do it again"), "{:?}", dialog.wrong);
        });
        cx.simulate_keystrokes("ctrl-a backspace");
    }
    assert_eq!(fake.count(|r| matches!(r, Request::AskRemote { .. })), 2);
    // Closed before the reply came: it is said all the same.
    cx.simulate_input("Which port?");
    press(cx, "enter");
    press(cx, "escape");
    fake.unreadable = Some(json!(null));
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(s.messages[0].text.contains("Look before you do it again")));
}
