//! Closing tabs and panes: what is idle ends and can be taken back, the rest is asked about.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::link::End;
use weavr_app::ui::closing::TAKE_BACK;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::settings::Settings;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};
use weavr_types::{Continues, Layout, SessionId, SessionState, Stage};

/// api and tests side by side in the first tab, logs in the second.
fn two_tabs(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_with(settings, cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let pane = layout.new_tab("2");
        layout.assign(pane, SessionId::parse(&id(4)).unwrap());
        layout.active_tab = 0;
        fake.look.sessions.push(session(4, "logs", API));
    })
}

fn at_once(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    two_tabs(Settings::default(), cx)
}

fn ended(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| if let Request::Terminate { target } = r { Some(target.clone()) } else { None };
    fake.asked.iter().filter_map(one).collect()
}

fn tabs(layout: &Layout) -> Vec<Vec<String>> {
    layout.tabs.iter().map(panes::terminals_in).collect()
}

fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row| match row {
        Row::Terminal(t) => Some(t.name),
        Row::Ended(t) => Some(format!("({})", t.name)),
        _ => None,
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().filter_map(one).collect())
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn asks(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.overlay.is_some())
}

fn run(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, command: Command) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    fake.run(cx);
}

/// Another window has changed the tabs, and this one takes them over.
fn stored_elsewhere(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, layout: Layout) {
    fake.layouts[0].1 = layout;
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
}

/// Longer than the time in which it can be taken back.
fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(TAKE_BACK);
    fake.run(cx);
}

#[gpui::test]
fn what_is_idle_ends_with_its_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert_eq!(tabs(fake.layout(API)), [[id(4)]]);
    assert_eq!(listed(&shell, cx), ["logs", "cart"], "nothing of it is left in the list");
    assert_eq!(told(&shell, cx), ["api, tests was closed."]);
    assert!(ended(&fake).is_empty() && !asks(&shell, cx), "until it cannot be taken back");
    fake.show(cx);
    assert_eq!(listed(&shell, cx), ["logs", "cart"], "a look at the service does not bring it back");
    later(&mut fake, cx);
    assert_eq!(ended(&fake), [id(1), id(2)]);
    assert!(told(&shell, cx).is_empty());
    fake.show(cx);
    assert_eq!((listed(&shell, cx).len(), ended(&fake).len()), (2, 2));
}

#[gpui::test]
fn what_was_closed_comes_back_as_it_was(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let before = fake.layout(API).tabs.clone();
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(click(cx, "Undo"));
    fake.run(cx);
    assert_eq!((fake.layout(API).tabs.clone(), fake.layout(API).active_tab), (before.clone(), 0));
    cx.simulate_input("x");
    assert_eq!(fake.typed(1), "x", "the keyboard is in it again");
    later(&mut fake, cx);
    assert!(ended(&fake).is_empty());
    // A pane too, by the list of commands.
    run(&shell, &mut fake, cx, Command::ClosePane);
    assert_eq!(tabs(fake.layout(API))[0], [id(2)]);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert_eq!(fake.layout(API).tabs, before);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

/// The terminal interface has changed the tabs meanwhile: it gets one of its own.
#[gpui::test]
fn it_comes_back_also_when_the_tabs_are_others(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    run(&shell, &mut fake, cx, Command::ClosePane);
    fake.layouts[0].1.close_tab(0);
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert_eq!(tabs(fake.layout(API)), [[id(4)], [id(1)]]);
}

/// In the terminal interface, or in another window.
#[gpui::test]
fn a_tab_that_was_pinned_elsewhere_is_not_closed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let mut pinned = fake.layout(API).clone();
    let pane = pinned.tabs[0].focus;
    assert!(pinned.pin_tab(pane, true));
    stored_elsewhere(&shell, &mut fake, cx, pinned.clone());
    run(&shell, &mut fake, cx, Command::CloseTab);
    later(&mut fake, cx);
    assert!(ended(&fake).is_empty());
    // A pane beside another one is closed, and its tab stays pinned.
    run(&shell, &mut fake, cx, Command::ClosePane);
    assert_eq!(tabs(fake.layout(API)), [[id(2)], [id(4)]]);
    assert!(fake.layout(API).tabs[0].pinned);
    let mut saves = fake.asked.iter().filter(|r| matches!(r, Request::SaveLayout { .. })).peekable();
    assert!(saves.peek().is_some());
    assert!(saves.all(|r| matches!(r, Request::SaveLayout { knows_pins: true, .. })));
}

/// Another window has stored tabs that still show all of it.
#[gpui::test]
fn what_the_tabs_from_elsewhere_still_have_comes_to_the_front_and_not_twice(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let mut theirs = fake.layout(API).clone();
    theirs.active_tab = 1;
    run(&shell, &mut fake, cx, Command::CloseTab);
    stored_elsewhere(&shell, &mut fake, cx, theirs);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert_eq!(tabs(fake.layout(API)), [vec![id(1), id(2)], vec![id(4)]]);
    assert_eq!(fake.layout(API).active_tab, 0);
    cx.simulate_input("x");
    assert_eq!(fake.typed(1), "x");
    later(&mut fake, cx);
    assert!(ended(&fake).is_empty());
}

/// Of two that were closed together, the other window still shows one.
#[gpui::test]
fn only_the_one_that_is_missing_gets_a_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let mut theirs = fake.layout(API).clone();
    theirs.close(panes::tab_of(&theirs, &id(1)).unwrap().1);
    run(&shell, &mut fake, cx, Command::CloseTab);
    stored_elsewhere(&shell, &mut fake, cx, theirs);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert_eq!(tabs(fake.layout(API)), [[id(2)], [id(4)], [id(1)]]);
    assert_eq!(fake.layout(API).active_tab, 2);
}

#[gpui::test]
fn one_question_for_a_tab_in_which_something_goes_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    fake.going = Some(vec![(1, "Claude Code", Some(Stage::Working)), (2, "cargo", None)]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    for words in ["Close api, tests?", "api: Claude Code is working.", "tests: cargo is running."] {
        assert!(cx.debug_bounds(format!("words {words}").leak()).is_some(), "{words}");
    }
    // The keyboard is on Cancel.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((fake.layout(API).tabs.len(), ended(&fake).len(), asks(&shell, cx)), (2, 0, false));

    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(click_seen(cx, "Keep in the background"));
    fake.run(cx);
    assert_eq!((fake.layout(API).tabs.len(), ended(&fake).len()), (1, 0));
    assert_eq!(listed(&shell, cx), ["logs", "api", "tests", "cart"]);
    assert!(told(&shell, cx)[0].starts_with("api, tests keeps running."), "{:?}", told(&shell, cx));

    fake.going = Some(vec![(4, "OpenCode", Some(Stage::Waiting))]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(cx.debug_bounds("words logs: OpenCode waits for your answer.").is_some());
    assert!(click_seen(cx, "End and close"));
    fake.run(cx);
    assert_eq!(ended(&fake), [id(4)], "at once: the person was asked");
    assert!(fake.layout(API).tabs.is_empty());
    assert_eq!(listed(&shell, cx), ["api", "tests", "cart"]);
}

#[gpui::test]
fn what_cannot_be_told_is_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    fake.going = None;
    run(&shell, &mut fake, cx, Command::ClosePane);
    assert!(cx.debug_bounds("words Weavr cannot tell whether something runs in it.").is_some());
    assert_eq!(tabs(fake.layout(API))[0].len(), 2);
}

#[gpui::test]
fn who_wants_to_be_asked_is_asked_always(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = two_tabs(Settings { ask_before_closing: true, ..Settings::default() }, cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(cx.debug_bounds("words Close api, tests?").is_some());
    assert!(click_seen(cx, "End and close"));
    fake.run(cx);
    assert_eq!(ended(&fake), [id(1), id(2)]);
}

/// Also one that is not in front, which stays where it is.
#[gpui::test]
fn the_middle_button_closes_a_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let at = cx.debug_bounds("tab 1").unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    fake.run(cx);
    assert_eq!(tabs(fake.layout(API)), [[id(1), id(2)]]);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1))));
    later(&mut fake, cx);
    assert_eq!(ended(&fake), [id(4)]);
}

/// It began while it could still be taken back.
#[gpui::test]
fn what_began_something_in_the_last_moment_goes_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    fake.going = Some(vec![(2, "Claude Code", Some(Stage::Working))]);
    later(&mut fake, cx);
    assert_eq!(ended(&fake), [id(1)]);
    assert_eq!(told(&shell, cx), ["tests began something and goes on in the background."]);
    assert_eq!(listed(&shell, cx), ["logs", "tests", "cart"]);
}

#[gpui::test]
fn another_workspace_ends_the_time_to_take_it_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    assert_eq!(ended(&fake), [id(1), id(2)]);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

#[gpui::test]
fn a_terminal_can_be_put_in_the_background(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    run(&shell, &mut fake, cx, Command::ToBackground);
    later(&mut fake, cx);
    assert_eq!((tabs(fake.layout(API))[0].clone(), ended(&fake).len()), (vec![id(2)], 0));
    assert_eq!(listed(&shell, cx), ["tests", "logs", "api", "cart"]);
}

/// An older service cannot say what goes on: closing ends nothing there.
#[gpui::test]
fn with_an_older_service_the_programs_run_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    fake.look.contract = 7;
    fake.show(cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    later(&mut fake, cx);
    assert_eq!((fake.layout(API).tabs.len(), ended(&fake).len()), (1, 0));
    assert_eq!(listed(&shell, cx), ["logs", "api", "tests", "cart"]);
}

/// No empty tab stays behind, here or in a workspace that is not open.
#[gpui::test]
fn an_ended_terminal_takes_its_pane_with_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    let end = |shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, n: u8| {
        shell.update_in(cx, |s, window, cx| s.end_program(id(n), window, cx));
        fake.run(cx);
    };
    end(&shell, &mut fake, cx, 4);
    assert_eq!(tabs(fake.layout(API)), [[id(1), id(2)]]);
    end(&shell, &mut fake, cx, 1);
    assert_eq!(tabs(fake.layout(API)), [[id(2)]]);
    shell.update_in(cx, |s, window, cx| {
        s.open_project(WEB.into(), window, cx);
    });
    fake.run(cx);
    end(&shell, &mut fake, cx, 2);
    assert!(fake.layout(API).tabs.is_empty(), "{:?}", fake.layout(API).tabs);
    assert_eq!(listed(&shell, cx), ["cart"]);
    assert!(told(&shell, cx).is_empty(), "{:?}", told(&shell, cx));
}

#[gpui::test]
fn one_that_the_service_does_not_end_is_in_the_list_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_once(cx);
    fake.refuse = Some("caller_unverified");
    shell.update_in(cx, |s, window, cx| s.end_program(id(4), window, cx));
    fake.run(cx);
    assert!(listed(&shell, cx).contains(&"logs".to_owned()));
    shell.read_with(cx, |s, _| assert!(s.messages[0].failure));
}

/// The name after the agent, which it had while that ran.
#[gpui::test]
fn a_tab_whose_program_ended_keeps_its_name(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.look.sessions[0].alias = weavr_types::default_name().to_string();
        fake.stage(&[(1, "idle")]);
    });
    let name = |shell: &Entity<Shell>, cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.shown_name(&id(1)).unwrap());
    let before = name(&shell, cx);
    assert_eq!(before, "agent");
    end(&fake, 1, End::Exited(Some(0)));
    fake.look.sessions[0].state = SessionState::Exited;
    fake.look.agents = Some(Vec::new());
    fake.show(cx);
    assert_eq!(name(&shell, cx), before);
    assert!(listed(&shell, cx).contains(&format!("({before})")), "{:?}", listed(&shell, cx));
}

/// One that ended and could go on, beside one that works: one question says both.
#[gpui::test]
fn the_question_also_says_that_a_conversation_is_given_up(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let old = fake.look.sessions.remove(1);
        let program = Some("claude".into());
        let continues = Some(Continues::Yes);
        fake.ended = vec![SessionView { state: SessionState::Lost, left: true, program, continues, ..old }];
        fake.going = Some(vec![(1, "Claude Code", Some(Stage::Working))]);
    });
    run(&shell, &mut fake, cx, Command::CloseTab);
    shell.read_with(cx, |s, _| {
        let Some(weavr_app::ui::overlay::Overlay::Close(leaving)) = &s.overlay else { panic!("no question") };
        assert_eq!((leaving.lines.len(), leaving.running.clone()), (2, vec![id(1)]));
    });
}

/// A script or an agent ends one from outside. The service drops its pane then, and so does the
/// window, without being left and come back to.
#[gpui::test]
fn a_pane_whose_terminal_was_ended_elsewhere_goes_at_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let has = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.spot_of(&id(2)).is_some());
    assert!(has(cx));
    let layout = &mut fake.layouts[0].1;
    let pane = panes::tab_of(layout, &id(2)).unwrap().1;
    layout.close(pane);
    fake.revision += 1;
    fake.look.sessions[1].state = SessionState::Exited;
    fake.show(cx);
    assert!(!has(cx));
}
