//! Nothing takes the keyboard from a terminal but the person: no reply, no timer, nothing that the
//! service or a teammate does. A line that is begun arrives whole where it was begun, and its Enter
//! does nothing else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Entity, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::link::{End, Trouble, Update};
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::team::theirs;
use weavr_client::{Request, Response, SessionView, UpdateView};
use weavr_types::{Continues, SessionId, SessionState};

type Window<'a> = (Fake, Entity<Shell>, &'a mut VisualTestContext);
type Step = fn(&mut Fake, &Entity<Shell>, &mut VisualTestContext);

fn payments() -> serde_json::Value {
    json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}])
}

/// "api" has the keyboard, "tests" is beside it, "cart" is in the other project.
fn in_api(cx: &mut TestAppContext) -> Window<'_> {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.shared = payments();
    });
    back_to_api(&shell, cx);
    fake.run(cx);
    for n in [1, 2, 3] {
        fake.typed(n);
    }
    (fake, shell, cx)
}

/// A tool for code sends its message with Enter, and with Shift+Enter begins a new line of it. A
/// shell has no such line: there the key stays what it was.
#[gpui::test]
fn shift_enter_begins_a_new_line_where_an_agent_is(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_api(cx);
    press(cx, "shift-enter");
    assert_eq!(fake.typed(1), "\r", "a shell");
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    press(cx, "shift-enter");
    assert_eq!(fake.typed(1), "\x1b\r");
    press(cx, "enter");
    assert_eq!(fake.typed(1), "\r", "it is still sent");
    fake.stage(&[]);
    fake.show(cx);
    press(cx, "shift-enter");
    assert_eq!(fake.typed(1), "\r", "the agent is gone");
}

/// The page that names these keys stays open, and the program hears nothing of them.
#[gpui::test]
fn control_with_plus_and_minus_changes_the_size_of_the_text(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    let size = |cx: &VisualTestContext| shell.read_with(cx, |s, _| s.settings.text_size);
    let usual = size(cx);
    for (key, larger) in [("ctrl-+", 1), ("ctrl-=", 2), ("ctrl--", 1)] {
        press(cx, key);
        assert_eq!(size(cx), usual + larger, "{key}");
    }
    assert_eq!(fake.typed(1), "");
    press(cx, "ctrl-,");
    press(cx, "ctrl--");
    assert_eq!(size(cx), usual);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(_)))));
}

fn back_to_api(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    cx.run_until_parked();
}

/// What only a person may ask for.
fn does_something(r: &Request) -> bool {
    !matches!(
        r,
        Request::OpenWorkspace { .. }
            | Request::SaveLayout { .. }
            | Request::Teams
            | Request::TeamMembers { .. }
            | Request::TeamSessions
            | Request::UpdateStatus { look: false }
            | Request::PersonHere
    )
}

fn done(fake: &Fake) -> Vec<&Request> {
    fake.asked.iter().filter(|r| does_something(r)).collect()
}

fn enter(cx: &mut VisualTestContext, held: bool) {
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke, is_held: held, prefer_character_input: false });
}

fn enter_up(cx: &mut VisualTestContext) {
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
}

/// `event` comes in the middle of a line in "api".
fn line_through(what: &str, event: Step, (mut fake, shell, cx): Window) {
    cx.simulate_input("git pu");
    event(&mut fake, &shell, cx);
    let before = done(&fake).len();
    cx.simulate_input("sh 1");
    press(cx, "enter");
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    fake.run(cx);
    assert_eq!(fake.typed(1), "git push 1\r", "{what}");
    for n in [2, 3, 103, 104] {
        assert_eq!(fake.typed(n), "", "{what}: another terminal got a part of it");
    }
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()), "{what}: a window opened");
    assert_eq!(done(&fake).split_off(before), Vec::<&Request>::new(), "{what}");
}

fn changed_elsewhere(fake: &mut Fake, change: impl FnOnce(&mut weavr_types::Layout)) {
    change(&mut fake.layouts[0].1);
    fake.revision += 1;
}

const EVENTS: [(&str, Step); 23] = [
    ("a question comes", |fake, _, cx| {
        fake.question(|_| {});
        fake.show(cx);
    }),
    ("one that its owner has to write to", |fake, _, cx| {
        fake.question(|q| q["way"] = json!("yourself"));
        fake.show(cx);
    }),
    ("its answer is ready to be sent", |fake, _, cx| {
        fake.question(|_| {});
        fake.show(cx);
        fake.question(|q| {
            q["status"] = json!("awaiting_release");
            q["draft"] = json!("In refunds.");
        });
        fake.show(cx);
    }),
    ("a question goes", |fake, _, cx| {
        fake.question(|_| {});
        fake.show(cx);
        fake.look.questions = Some(Vec::new());
        fake.show(cx);
    }),
    ("a question whose answer was begun in an earlier window", |fake, shell, cx| {
        shell.update(cx, |s, _| s.unsent.answer("req_1", "In refu"));
        fake.question(|q| q["way"] = json!("yourself"));
        fake.show(cx);
        assert!(shell.read_with(cx, |s, _| s.written.contains_key("req_1")));
    }),
    ("a teammate answers", |fake, _, cx| {
        let sent = |status: &str, unread: bool| {
            vec![json!({"request_id": "req_7", "owner": "elif", "alias": "payments", "question": "Which table?",
                "status": status, "answer": "In refunds.", "unread": unread, "tell": true})]
        };
        fake.sent = sent("sending", false);
        fake.show(cx);
        fake.sent = sent("answered", true);
        fake.show(cx);
    }),
    ("a teammate shares another terminal", |fake, _, cx| {
        fake.shared.as_array_mut().unwrap().push(json!({"session_id": "ses_new", "owner": "deniz", "alias": "docs",
            "device": "desk", "provider": "claude-code", "state": "idle", "capabilities": ["ask"]}));
        cx.executor().advance_clock(Duration::from_secs(60));
        fake.run(cx);
    }),
    ("another agent needs somebody", |fake, _, cx| {
        fake.stage(&[(2, "working"), (3, "working")]);
        fake.show(cx);
        fake.stage(&[(2, "waiting"), (3, "waiting")]);
        fake.show(cx);
    }),
    ("the terminal beside it ends", |fake, _, cx| {
        end(fake, 2, End::Exited(Some(1)));
        fake.look.sessions.retain(|s| s.id != id(2));
        fake.show(cx);
    }),
    ("a terminal starts elsewhere", |fake, _, cx| {
        fake.look.sessions.push(SessionView { unplaced: true, ..session(9, "theirs", API) });
        fake.show(cx);
    }),
    ("a terminal starts elsewhere and gets a tab", |fake, _, cx| {
        fake.look.sessions.push(session(9, "theirs", API));
        fake.show(cx);
        cx.executor().advance_clock(Duration::from_secs(3));
        fake.run(cx);
    }),
    ("another tab is in front in the terminal interface", |fake, shell, cx| {
        changed_elsewhere(fake, |layout| {
            let pane = layout.new_tab("theirs");
            layout.assign(pane, SessionId::parse(&id(3)).unwrap());
            layout.active_tab = 1;
        });
        shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
        fake.run(cx);
    }),
    ("another pane has the focus there", |fake, shell, cx| {
        changed_elsewhere(fake, |layout| layout.tabs[0].focus = panes::panes(&layout.tabs[0])[1].0);
        shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
        fake.run(cx);
    }),
    ("a layout is refused because of that", |fake, shell, cx| {
        changed_elsewhere(fake, |layout| layout.tabs[0].focus = panes::panes(&layout.tabs[0])[1].0);
        shell.update_in(cx, |s, window, cx| s.save_layout(window, cx));
        fake.run(cx);
    }),
    ("the service goes and comes back", |fake, _, cx| {
        fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
        fake.run(cx);
        fake.show(cx);
    }),
    ("the service comes back with another tab in front", |fake, _, cx| {
        fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
        fake.run(cx);
        changed_elsewhere(fake, |layout| layout.tabs[0].focus = panes::panes(&layout.tabs[0])[1].0);
        fake.show(cx);
    }),
    ("an older service comes", |fake, _, cx| {
        fake.look.older = true;
        fake.show(cx);
    }),
    ("a new version is installed", |fake, shell, cx| {
        fake.newer = UpdateView { installed: Some("9.9.9+bbbbbbb".into()), ..UpdateView::default() };
        shell.update(cx, |s, cx| s.app_replaced("9.9.9+bbbbbbb".into(), cx));
        fake.run(cx);
    }),
    ("a new version is held back", |fake, _, cx| {
        fake.newer = UpdateView { problem: Some("update_sources_differ".into()), ..UpdateView::default() };
        cx.executor().advance_clock(Duration::from_secs(61));
        fake.run(cx);
    }),
    ("Weavr is started again with a folder", |fake, shell, cx| {
        shell.update_in(cx, |s, window, cx| s.started_again(Some(PathBuf::from(WEB)), window, cx));
        fake.run(cx);
    }),
    ("the account is gone", |fake, _, cx| {
        fake.look.account = None;
        fake.look.link = None;
        fake.show(cx);
    }),
    ("the window is left and comes back", |fake, _, cx| {
        cx.deactivate_window();
        fake.run(cx);
        cx.update(|window, _| window.activate_window());
        fake.run(cx);
    }),
    ("time passes", |fake, shell, cx| {
        shell.update(cx, |s, cx| s.say("Something was told.".into(), None, true, cx));
        for _ in 0..12 {
            cx.executor().advance_clock(Duration::from_secs(10));
            fake.run(cx);
        }
    }),
];

#[gpui::test]
fn whatever_happens_a_line_arrives_whole(cx: &mut TestAppContext) {
    for (what, event) in EVENTS {
        line_through(what, event, in_api(cx));
    }
}

/// The person did something, went back to the terminal, and the service answers in the middle of
/// the next line.
#[gpui::test]
fn a_late_reply_does_not_come_between(cx: &mut TestAppContext) {
    type What = fn(&Request) -> bool;
    fn start(r: &Request) -> bool {
        matches!(r, Request::StartSession { .. })
    }
    let refused = || Response::Error { code: "not_linked".into() };
    let acts: [(&str, Step, What, Option<Response>); 11] = [
        ("a new tab", |_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx)), start, None),
        ("a split", |_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::SplitRight, window, cx)), start, None),
        (
            "a new tab is refused",
            |_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx)),
            start,
            Some(refused()),
        ),
        (
            "another project",
            |_, s, cx| s.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx)),
            |r| matches!(r, Request::OpenWorkspace { path, .. } if path.as_os_str() == WEB),
            None,
        ),
        (
            "a terminal of another project",
            |_, s, cx| s.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx)),
            |r| matches!(r, Request::OpenWorkspace { path, .. } if path.as_os_str() == WEB),
            None,
        ),
        ("a new name", rename, |r| matches!(r, Request::Rename { .. }), None),
        ("a name is refused", rename, |r| matches!(r, Request::Rename { .. }), Some(refused())),
        ("a question arrives", ask, |r| matches!(r, Request::AskRemote { .. }), None),
        ("a question is refused", ask, |r| matches!(r, Request::AskRemote { .. }), Some(refused())),
        ("a share is given", share, |r| matches!(r, Request::Grant { .. }), None),
        ("a share is refused", share, |r| matches!(r, Request::Grant { .. }), Some(refused())),
    ];
    for (what, act, held, reply) in acts {
        let (mut fake, shell, cx) = in_api(cx);
        act(&mut fake, &shell, cx);
        let late = fake.hold(held, cx).pop().unwrap_or_else(|| panic!("{what}: nothing was asked"));
        if shell.read_with(cx, |s, _| s.overlay.is_some()) {
            press(cx, "escape");
        }
        cx.simulate_input("git pu");
        match reply {
            Some(reply) => late.answer(reply, cx),
            None => late.go_on(&mut fake, cx),
        }
        fake.show(cx);
        let before = done(&fake).len();
        cx.simulate_input("sh 1");
        press(cx, "enter");
        fake.run(cx);
        assert_eq!(fake.typed(1), "git push 1\r", "{what}");
        for n in [2, 3, 103, 104] {
            assert_eq!(fake.typed(n), "", "{what}: another terminal got a part of it");
        }
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none()), "{what}: a window opened");
        assert_eq!(done(&fake).split_off(before), Vec::<&Request>::new(), "{what}");
    }
}

fn rename(_: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    cx.simulate_input("x");
    press(cx, "enter");
}

fn ask(_: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_ask(theirs(&payments()).remove(0), window, cx));
    cx.simulate_input("Which port?");
    press(cx, "enter");
}

fn share(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    assert!(click_seen(cx, "Share"));
}

fn messages(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn click_message(cx: &mut VisualTestContext, words: &str) {
    let at = cx.debug_bounds(format!("words {words}").leak()).unwrap_or_else(|| panic!("no {words}")).center();
    cx.simulate_click(at, Default::default());
}

/// What was asked for is not lost: it is told, and one click goes there.
#[gpui::test]
fn what_came_late_is_one_click_away(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx));
    let late = fake.hold(|r| matches!(r, Request::StartSession { .. }), cx).pop().unwrap();
    cx.simulate_input("git");
    late.go_on(&mut fake, cx);
    let words = "cmd is running. Click to go there.";
    assert_eq!(messages(&shell, cx), [words]);
    click_message(cx, words);
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(103)));

    back_to_api(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    let late = fake.hold(|r| matches!(r, Request::OpenWorkspace { .. }), cx).pop().unwrap();
    cx.simulate_input("git");
    late.go_on(&mut fake, cx);
    let words = "shop-web can be opened now. Click to go there.";
    assert!(messages(&shell, cx).iter().any(|m| m == words), "{:?}", messages(&shell, cx));
    click_message(cx, words);
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(3)));
}

/// Nobody typed meanwhile: then it goes where the person wanted to go.
#[gpui::test]
fn without_a_key_in_between_it_goes_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx));
    fake.run(cx);
    cx.simulate_input("ls");
    assert_eq!((fake.typed(1), fake.typed(103)), (String::new(), "ls".into()));
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    cx.simulate_input("ls");
    assert_eq!(fake.typed(3), "ls");
}

/// From the desktop, while another program is in front.
#[gpui::test]
fn started_again_from_outside_it_opens_the_folder(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    cx.deactivate_window();
    shell.update_in(cx, |s, window, cx| s.started_again(Some(PathBuf::from(WEB)), window, cx));
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(3)));
    // In front it is told, and opens with a click.
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.started_again(Some(PathBuf::from(API)), window, cx));
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(3)));
    click_message(cx, "shop-api can be opened now. Click to go there.");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(1)));
}

/// The pane of the line was closed elsewhere: the rest of it goes nowhere, not into a neighbour.
#[gpui::test]
fn the_rest_of_a_line_does_not_go_to_a_neighbour(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    cx.simulate_input("git pu");
    changed_elsewhere(&mut fake, |layout| {
        let pane = panes::panes(&layout.tabs[0])[0].0;
        layout.close(pane);
    });
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    let before = done(&fake).len();
    cx.simulate_input("sh 1");
    press(cx, "enter");
    fake.show(cx);
    cx.simulate_input("1");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((fake.typed(1), fake.typed(2)), ("git pu".into(), String::new()));
    assert_eq!(done(&fake).len(), before, "{:?}", done(&fake));
    assert!(messages(&shell, cx).iter().any(|m| m.starts_with("What you were typing in is gone.")));
    press(cx, "escape");
    cx.simulate_input("ls");
    assert_eq!(fake.typed(2), "ls");
}

/// The service is back and the project is not there yet: no key starts a program meanwhile.
#[gpui::test]
fn keys_start_nothing_while_the_terminals_come_back(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_api(cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    fake.updates.send(Update::Look(Box::new(fake.look.clone()))).unwrap();
    let late = fake.hold(|r| matches!(r, Request::OpenWorkspace { path, .. } if path.as_os_str() == API), cx);
    let before = done(&fake).len();
    cx.simulate_input("1");
    press(cx, "enter");
    late.into_iter().for_each(|late| late.go_on(&mut fake, cx));
    fake.run(cx);
    assert_eq!(done(&fake).len(), before, "{:?}", done(&fake));
}

/// The other way round: what is written into a field does not end up in a terminal. Every field has
/// a test of its own: the windows of one test stay open, and each makes the next one slower.
fn written_in_a_field(open: Step, cx: &mut TestAppContext) {
    for (what, event) in EVENTS {
        let (mut fake, shell, cx) = in_api(cx);
        open(&mut fake, &shell, cx);
        fake.run(cx);
        cx.simulate_input("ab");
        event(&mut fake, &shell, cx);
        cx.simulate_input("cd");
        fake.run(cx);
        for n in [1, 2, 3] {
            assert_eq!(fake.typed(n), "", "{what}");
        }
    }
}

#[gpui::test]
fn what_is_written_to_find_does_not_go_to_a_terminal(cx: &mut TestAppContext) {
    written_in_a_field(|_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::Find, window, cx)), cx);
}

#[gpui::test]
fn a_new_name_does_not_go_to_a_terminal(cx: &mut TestAppContext) {
    written_in_a_field(|_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx)), cx);
}

#[gpui::test]
fn what_is_written_in_the_command_list_does_not_go_to_a_terminal(cx: &mut TestAppContext) {
    written_in_a_field(|_, s, cx| s.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx)), cx);
}

#[gpui::test]
fn what_is_written_in_the_settings_does_not_go_to_a_terminal(cx: &mut TestAppContext) {
    written_in_a_field(|_, s, cx| s.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx)), cx);
}

/// Enter is held down a little too long, and another window is under it by then.
#[gpui::test]
fn a_held_enter_belongs_to_where_it_was_pressed(cx: &mut TestAppContext) {
    // The command list, and then the question before an end: its first button is Cancel.
    let (mut fake, shell, cx) = in_api(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    cx.simulate_input("end the program");
    let hold = |fake: &mut Fake, cx: &mut VisualTestContext| {
        enter(cx, false);
        fake.run(cx);
        read_it(cx);
        for _ in 0..3 {
            enter(cx, true);
            fake.run(cx);
        }
        enter_up(cx);
        fake.run(cx);
    };
    hold(&mut fake, cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::End { .. })), "Cancel was pressed"));
    press(cx, "enter");
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none(), "an Enter of its own does"));
    assert_eq!(fake.typed(1), "");

    // A name, and then the terminal is there again.
    rename_begun(&shell, cx);
    hold(&mut fake, cx);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    assert_eq!(fake.typed(1), "", "a shell would have run what stands there");

    // A question to a teammate, and then its page with Close.
    shell.update_in(cx, |s, window, cx| s.open_ask(theirs(&payments()).remove(0), window, cx));
    cx.simulate_input("Which port?");
    hold(&mut fake, cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Questions(_)))));
    press(cx, "escape");
    assert_eq!(fake.count(|r| matches!(r, Request::AskRemote { .. })), 1);

    // In the terminal itself a held Enter goes on.
    hold(&mut fake, cx);
    assert_eq!(fake.typed(1), "\r\r\r\r");
}

fn rename_begun(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::RenameTerminal, window, cx));
    cx.simulate_input("x");
}

/// It ended in the middle of a line: the Enter of that line starts nothing.
#[gpui::test]
fn the_enter_of_a_line_does_not_start_a_program_again(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_api(cx);
    fake.look.sessions[0].program = Some("claude".into());
    fake.show(cx);
    end(&fake, 1, End::Exited(Some(1)));
    a_while_later(cx);
    let again = |r: &Request| matches!(r, Request::StartAgain { .. } | Request::StartSession { .. });
    cx.simulate_input("go on");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(again), 0);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(again), 1);
}

/// A tab with an agent that can go on is closed after a question; that one comes late here.
#[gpui::test]
fn a_question_before_closing_does_not_open_over_a_line(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let pane = layout.new_tab("2");
        layout.assign(pane, SessionId::parse(&id(4)).unwrap());
        layout.active_tab = 0;
        let program = Some("claude".into());
        fake.ended = vec![SessionView { state: SessionState::Lost, left: true, program, ..session(4, "old", API) }];
    });
    fake.typed(1);
    let close = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            let spot = s.spot_of_tab(1).unwrap();
            s.run_for_tab(Command::CloseTab, spot, window, cx);
        });
    };
    close(&shell, cx);
    let late = fake.hold(|r| matches!(r, Request::OpenWorkspace { .. }), cx).pop().expect("the service is asked first");
    cx.simulate_input("git pu");
    fake.ended[0].continues = Some(Continues::Yes);
    late.go_on(&mut fake, cx);
    cx.simulate_input("sh 1");
    press(cx, "enter");
    assert_eq!(fake.typed(1), "git push 1\r");
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    assert!(messages(&shell, cx).iter().any(|m| m.contains("old")), "{:?}", messages(&shell, cx));
    // Asked for once more, the question is there at once.
    close(&shell, cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Close { .. }))));
}

/// The project was taken off the list, and another one comes in its place.
#[gpui::test]
fn the_next_project_does_not_get_the_rest_of_a_line(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_api(cx);
    shell.update_in(cx, |s, window, cx| s.forget_project(API.into(), window, cx));
    let late = fake.hold(|r| matches!(r, Request::ForgetWorkspace { .. }), cx).pop().unwrap();
    cx.simulate_input("git pu");
    late.go_on(&mut fake, cx);
    cx.simulate_input("sh 1");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((fake.typed(1), fake.typed(3)), ("git pu".into(), String::new()));
}

/// Windows told of it before the window had its project: the click is not forgotten.
#[gpui::test]
fn a_notification_clicked_early_leads_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window_in(weavr_app_model::text::Lang::En, cx);
    two_projects(&mut fake);
    fake.updates.send(Update::Look(Box::new(fake.look.clone()))).unwrap();
    let late = fake.hold(|r| matches!(r, Request::OpenWorkspace { path, .. } if path.as_os_str() == API), cx);
    shell.update_in(cx, |s, window, cx| s.on_notification(&id(2), window, cx));
    late.into_iter().for_each(|late| late.go_on(&mut fake, cx));
    cx.simulate_input("y");
    assert_eq!((fake.typed(1), fake.typed(2)), (String::new(), "y".into()));
}

/// Pressed in the program that was in front before, and still down when this window is.
#[gpui::test]
fn an_enter_held_down_since_another_program_does_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_api(cx);
    press(cx, "enter");
    assert_eq!(fake.typed(1), "\r");
    cx.deactivate_window();
    fake.run(cx);
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    enter(cx, true);
    enter_up(cx);
    assert_eq!(fake.typed(1), "");
    press(cx, "enter");
    assert_eq!(fake.typed(1), "\r");
}
