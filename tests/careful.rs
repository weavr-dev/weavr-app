//! What a person could lose, or do twice without wanting to: a double click, a key held down, an
//! answer of the service that comes late.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;
use support::*;
use weavr_app::link::End;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::team::theirs;
use weavr_client::{Request, SessionView};
use weavr_types::{Continues, SessionId, SessionState};

/// Two quick clicks, before the service has answered the first.
fn double(cx: &mut VisualTestContext, label: &str) {
    assert!(click(cx, label), "{label}");
    let again = cx.debug_bounds(format!("button {label}").leak());
    if let Some(bounds) = again {
        cx.simulate_click(bounds.center(), Modifiers::default());
    }
}

fn started(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::StartAgain { .. } | Request::StartSession { .. }))
}

#[gpui::test]
fn a_double_click_starts_one_program(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    double(cx, "Start again");
    fake.run(cx);
    assert_eq!(started(&fake), 1);
}

#[gpui::test]
fn after_a_refusal_it_can_be_tried_again(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    fake.refuse = Some("start_failed");
    assert!(click(cx, "Start again"));
    fake.run(cx);
    fake.refuse = None;
    assert!(click(cx, "Start again"));
    fake.run(cx);
    assert_eq!(started(&fake), 2);
}

/// The service went away before it said anything: the next click counts.
#[gpui::test]
fn without_an_answer_it_can_be_tried_again_too(cx: &mut TestAppContext) {
    let silent = |fake: &mut Fake, what: fn(&Request) -> bool, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let mut heard = 0;
        while let Ok((request, answer)) = fake.ends.asks.try_recv() {
            heard += usize::from(what(&request));
            drop(answer);
        }
        cx.run_until_parked();
        assert_eq!(heard, 1);
    };
    let (mut fake, shell, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    assert!(click(cx, "Start again"));
    silent(&mut fake, |r| matches!(r, Request::StartAgain { .. }), cx);
    assert!(click(cx, "Start again"));
    fake.run(cx);
    assert_eq!(started(&fake), 1);

    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    read_it();
    assert!(click(cx, "Accept"));
    silent(&mut fake, |r| matches!(r, Request::InboxAccept { .. }), cx);
    assert!(click(cx, "Accept"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 1);
}

#[gpui::test]
fn an_empty_project_starts_one_program_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        s.close_tab(0, window, cx);
    });
    fake.run(cx);
    press(cx, "1");
    press(cx, "1");
    fake.run(cx);
    assert_eq!((started(&fake), fake.layout(API).tabs.len()), (1, 1));
    // With a tab there, two are two.
    shell.update_in(cx, |s, window, cx| {
        s.run(Command::NewShellTab, window, cx);
        s.run(Command::NewShellTab, window, cx);
    });
    fake.run(cx);
    assert_eq!(started(&fake), 3);
}

/// The program runs: it must be somewhere.
#[gpui::test]
fn a_program_whose_pane_was_closed_meanwhile_gets_a_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    assert!(click(cx, "Start again"));
    shell.update_in(cx, |s, window, cx| s.close_pane(window, cx));
    fake.run(cx);
    let new = fake.look.sessions.last().unwrap().id.clone();
    assert!(panes::tab_of(fake.layout(API), &new).is_some());
}

/// Enter that was meant for the program, or is still held down.
#[gpui::test]
fn enter_right_after_the_end_starts_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(started(&fake), 0);
    a_while_later(cx);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(started(&fake), 1);
}

#[gpui::test]
fn an_address_opens_once(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    piece(&fake, 1, "https://example.com/orders");
    cx.run_until_parked();
    let (at, cell) = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).place());
    let position = at + point(cell.width * 3., cell.height * 0.5);
    let modifiers = Modifiers::control();
    for click_count in [1, 2] {
        let button = MouseButton::Left;
        cx.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        cx.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    }
    shell.read_with(cx, |s, _| assert_eq!(s.messages.iter().filter(|m| m.text.contains("example.com")).count(), 1));
}

/// Whether a conversation goes on is not known of what ended behind another tab: it is asked
/// before its tab is closed.
#[gpui::test]
fn closing_the_ended_tabs_leaves_a_conversation_nobody_looked_at(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        for n in [4, 5, 6] {
            let pane = layout.new_tab(&n.to_string());
            layout.assign(pane, SessionId::parse(&id(n)).unwrap());
            fake.look.sessions.push(session(n, &format!("t{n}"), API));
        }
        layout.active_tab = 0;
    });
    for n in [4, 5, 6] {
        let one = fake.look.sessions.iter_mut().find(|s| s.id == id(n)).unwrap();
        one.state = SessionState::Exited;
        fake.ended.push(SessionView { continues: (n == 4).then_some(Continues::Yes), ..one.clone() });
    }
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseEndedTabs, window, cx));
    fake.run(cx);
    let there: Vec<String> = fake.layout(API).tabs.iter().flat_map(panes::terminals_in).collect();
    assert_eq!(there, [id(1), id(2), id(4)]);
}

/// It forgets tabs and last screens, also of agents that could go on.
#[gpui::test]
fn a_project_is_taken_off_the_list_only_after_a_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let forgotten = |fake: &Fake| fake.count(|r| matches!(r, Request::ForgetWorkspace { .. }));
    let choose = |s: &mut weavr_app::ui::shell::Shell, window: &mut gpui::Window, cx: &mut gpui::Context<_>| {
        s.open_menu(vec![MenuItem::ForgetProject(API.into())], point(px(0.), px(0.)), window, cx);
    };
    shell.update_in(cx, choose);
    press(cx, "enter");
    cx.run_until_parked();
    // The keyboard is on Cancel.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(forgotten(&fake), 0);
    shell.update_in(cx, choose);
    press(cx, "enter");
    assert!(click(cx, "Take it off the list"));
    fake.look.workspaces.retain(|w| w.path != std::path::Path::new(API));
    fake.run(cx);
    fake.show(cx);
    assert_eq!(forgotten(&fake), 1);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.open.as_ref().map(|o| o.path.clone()), Some(WEB.into()), "another project is opened");
    });
}

/// "The service did not answer" lay over the buttons with which to try again.
#[gpui::test]
fn a_message_does_not_cover_the_answer_buttons(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    let text = "The service did not answer. Look before you do it again: it may have been done.";
    for width in [1440., 1000., 910., 880., 760., 640., 430.] {
        cx.simulate_resize(size(px(width), px(700.)));
        shell.update(cx, |s, cx| s.say(text.into(), None, true, cx));
        cx.run_until_parked();
        let message = cx.debug_bounds(format!("words {text}").leak()).unwrap();
        assert!(message.left() >= px(0.) && message.right() <= px(width), "{width}: {message:?}");
        for button in ["button Accept", "button Decline"] {
            let button = cx.debug_bounds(button).unwrap();
            assert!(!message.intersects(&button), "{width}: {message:?} {button:?}");
        }
    }
}

#[gpui::test]
fn a_question_is_answered_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_questions(Some("req_1".into()), window, cx));
    read_it();
    double(cx, "Accept");
    fake.run(cx);
    // The list the service sends next may be from before.
    assert!(click(cx, "Accept"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::InboxAccept { .. })), 1);
}

#[gpui::test]
fn what_is_being_written_outlives_a_click_beside_it_and_a_silent_service(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    fake.question(|q| q["way"] = json!("yourself"));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.write_answer("req_1", window, cx));
    cx.simulate_input("In refunds");
    let questions = fake.look.questions.take();
    fake.show(cx);
    fake.look.questions = questions;
    fake.show(cx);
    shell.read_with(cx, |s, cx| assert_eq!(s.written["req_1"].read(cx).text(), "In refunds"));

    let share = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}]);
    shell.update_in(cx, |s, window, cx| s.open_ask(theirs(&share).remove(0), window, cx));
    cx.run_until_parked();
    let beside = point(px(5.), px(500.));
    cx.simulate_input("Which");
    cx.simulate_click(beside, Modifiers::default());
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Dialog(_)))));
    press(cx, "backspace");
    cx.simulate_keystrokes("ctrl-a");
    press(cx, "backspace");
    cx.simulate_click(beside, Modifiers::default());
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none(), "with nothing in it, it closes as before"));
}
