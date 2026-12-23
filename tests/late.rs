//! Replies that come late, or not as hoped: each belongs to the window and the project that asked.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::unsent::PAUSE;
use weavr_app_model::keymap::Command;
use weavr_app_model::team::{Theirs, theirs};
use weavr_client::{Request, Response};
use weavr_types::{Layout, SessionId};

type Later = Box<dyn FnOnce(Response)>;

/// Answers everything but this; those are answered when the test does it.
fn hold(fake: &mut Fake, what: fn(&Request) -> bool, cx: &mut VisualTestContext) -> Vec<Later> {
    let mut held: Vec<Later> = Vec::new();
    cx.run_until_parked();
    while let Ok((request, answer)) = fake.ends.asks.try_recv() {
        if what(&request) {
            held.push(Box::new(move |reply| drop(answer.send(Ok(reply)))));
        } else {
            let _ = answer.send(Ok(fake.reply(&request)));
        }
        fake.asked.push(request);
        cx.run_until_parked();
    }
    held
}

fn refused(code: &str) -> Response {
    Response::Error { code: code.into() }
}

fn is_question(r: &Request) -> bool {
    matches!(r, Request::AskRemote { .. })
}

fn is_grant(r: &Request) -> bool {
    matches!(r, Request::Grant { .. })
}

fn payments_of(owner: &str) -> Theirs {
    theirs(&json!([{"session_id": format!("ses_{owner}"), "owner": owner, "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}]))
    .remove(0)
}

/// Writes a question to one of them and sends it.
fn ask(owner: &str, text: &str, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Later {
    shell.update_in(cx, |s, window, cx| s.open_ask(payments_of(owner), window, cx));
    cx.run_until_parked();
    cx.simulate_input(text);
    press(cx, "enter");
    hold(fake, is_question, cx).pop().expect("a question")
}

fn answer(later: Later, reply: Response, cx: &mut VisualTestContext) {
    later(reply);
    cx.run_until_parked();
}

fn said(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect::<Vec<_>>().join("\n"))
}

/// What the open window with one field says is wrong, whether it waits, and what is in it.
fn dialog(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(bool, bool, String)> {
    shell.read_with(cx, |s, cx| match &s.overlay {
        Some(Overlay::Dialog(d)) => Some((d.wrong.is_some(), d.sent, d.field.read(cx).text().to_owned())),
        _ => None,
    })
}

#[gpui::test]
fn a_refused_question_does_not_send_another_one_twice(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = ask("elif", "Which port?", &mut fake, &shell, cx);
    press(cx, "escape");
    let _second = ask("deniz", "Which table?", &mut fake, &shell, cx);
    answer(first, refused("not_linked"), cx);
    assert_eq!(dialog(&shell, cx), Some((false, true, "Which table?".into())), "deniz's is still on its way");
    assert!(said(&shell, cx).contains("elif"), "{}", said(&shell, cx));
    press(cx, "enter");
    assert!(hold(&mut fake, is_question, cx).is_empty());
}

#[gpui::test]
fn a_question_that_arrived_leaves_another_window_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = ask("elif", "Which port?", &mut fake, &shell, cx);
    press(cx, "escape");
    let _second = ask("deniz", "Which table?", &mut fake, &shell, cx);
    let arrived =
        json!({"request_id": "req_9", "owner": "elif", "alias": "payments", "question": "Which port?", "status": "sending"});
    answer(first, Response::Json { value: arrived }, cx);
    assert_eq!(dialog(&shell, cx), Some((false, true, "Which table?".into())));
}

fn share(n: u8, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Later {
    shell.update_in(cx, |s, window, cx| s.run_for(Command::Share, &id(n), window, cx));
    fake.run(cx);
    assert!(click_seen(cx, "Share"));
    hold(fake, is_grant, cx).pop().expect("a grant")
}

#[gpui::test]
fn a_refused_share_does_not_give_another_one_twice(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = share(1, &mut fake, &shell, cx);
    press(cx, "escape");
    let _second = share(2, &mut fake, &shell, cx);
    answer(first, refused("server:forbidden"), cx);
    shell.read_with(cx, |s, _| assert!(matches!(&s.overlay, Some(Overlay::Share(form)) if form.busy)));
    let said = said(&shell, cx);
    assert!(said.contains("api") && said.contains("@elif"), "{said}");
    click_seen(cx, "Share");
    assert!(hold(&mut fake, is_grant, cx).is_empty());
}

#[gpui::test]
fn a_share_that_was_given_leaves_another_window_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = share(1, &mut fake, &shell, cx);
    press(cx, "escape");
    let _second = share(2, &mut fake, &shell, cx);
    answer(first, Response::Json { value: json!({}) }, cx);
    shell.read_with(cx, |s, _| assert!(matches!(&s.overlay, Some(Overlay::Share(form)) if form.busy)));
}

// ---- S7: a question on its way is not one that was begun ----

fn offered(shell: &Entity<Shell>, owner: &str, cx: &mut VisualTestContext) -> String {
    shell.update_in(cx, |s, window, cx| s.open_ask(payments_of(owner), window, cx));
    cx.run_until_parked();
    dialog(shell, cx).unwrap().2
}

fn kept(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    cx.executor().advance_clock(PAUSE);
    cx.run_until_parked();
    std::fs::read_to_string(shell.read_with(cx, |s, _| s.unsent_file.clone())).unwrap_or_default()
}

fn arrived(owner: &str) -> Response {
    let value =
        json!({"request_id": "req_9", "owner": owner, "alias": "payments", "question": "Which port?", "status": "sending"});
    Response::Json { value }
}

#[gpui::test]
fn a_question_on_its_way_is_not_offered_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = ask("elif", "Which port?", &mut fake, &shell, cx);
    press(cx, "escape");
    assert_eq!(offered(&shell, "elif", cx), "");
    cx.simulate_input("And which table?");
    answer(first, arrived("elif"), cx);
    let kept = kept(&shell, cx);
    assert!(kept.contains("And which table?"), "the new one is still there: {kept}");
    press(cx, "escape");
    assert_eq!(offered(&shell, "elif", cx), "And which table?");
}

#[gpui::test]
fn a_question_that_did_not_arrive_is_offered_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    let first = ask("elif", "Which port?", &mut fake, &shell, cx);
    press(cx, "escape");
    offered(&shell, "elif", cx);
    // Something was begun in its place and cleared again.
    cx.simulate_input("x");
    press(cx, "backspace");
    press(cx, "escape");
    answer(first, refused("not_linked"), cx);
    assert_eq!(offered(&shell, "elif", cx), "Which port?");
}

// ---- S3: a terminal stays in its project ----

const DOCS: &str = "C:\\code\\docs";

fn with_docs(fake: &mut Fake) {
    fake.project(DOCS, Layout::new(None), 1);
}

fn opened(r: &Request) -> bool {
    matches!(r, Request::OpenWorkspace { .. })
}

fn has_cart(fake: &Fake) -> bool {
    fake.layout(DOCS).has(&SessionId::parse(&id(3)).unwrap())
}

fn project_and_terminals(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (String, Vec<String>) {
    shell.read_with(cx, |s, _| (s.open.as_ref().unwrap().key.clone(), s.shown_terminals()))
}

#[gpui::test]
fn a_terminal_whose_project_did_not_open_is_not_shown_in_the_next(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, with_docs);
    shell.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx));
    let first = hold(&mut fake, opened, cx).pop().unwrap();
    answer(first, refused("open_workspace_failed"), cx);
    shell.update_in(cx, |s, window, cx| s.open_project(DOCS.into(), window, cx));
    fake.run(cx);
    assert_eq!(project_and_terminals(&shell, cx).1, [] as [String; 0]);
    shell.update_in(cx, |s, window, cx| s.save_layout(window, cx));
    fake.run(cx);
    assert!(!has_cart(&fake));
}

/// The project that was chosen last is the one that is open in the end, whichever answers first.
#[gpui::test]
fn the_project_chosen_last_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, with_docs);
    shell.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx));
    let cart = hold(&mut fake, opened, cx).pop().unwrap();
    shell.update_in(cx, |s, window, cx| s.open_project(DOCS.into(), window, cx));
    fake.run(cx);
    let web = fake.reply(&Request::OpenWorkspace { path: WEB.into(), cols: 1, rows: 1, empty: true, ended: true });
    answer(cart, web, cx);
    fake.run(cx);
    let docs = weavr_types::workspace_key(std::path::Path::new(DOCS));
    assert_eq!(project_and_terminals(&shell, cx), (docs, Vec::new()));
}
