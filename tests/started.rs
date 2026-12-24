//! Terminals that were started elsewhere: by a command, by an agent, in a browser. Each gets a tab
//! by itself, and nothing the person does is disturbed by it.
#![allow(clippy::unwrap_used, clippy::panic)]

mod support;

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use support::*;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_client::{Request, SessionView};
use weavr_types::{Layout, SessionId};

/// They appear in the next look; then whoever started them has had time for a tab of its own.
fn started(fake: &mut Fake, new: Vec<SessionView>, cx: &mut VisualTestContext) {
    fake.look.sessions.extend(new);
    fake.show(cx);
    settle(fake, cx);
}

fn settle(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(3));
    fake.run(cx);
}

/// What is in each tab of the workspace as the service has it.
fn tabs(fake: &Fake, path: &str) -> Vec<Vec<String>> {
    fake.layout(path).tabs.iter().map(panes::terminals_in).collect()
}

fn put(layout: &mut Layout, n: u8) {
    let pane = layout.new_tab("theirs");
    layout.assign(pane, SessionId::parse(&id(n)).unwrap());
    layout.active_tab = 0;
}

#[gpui::test]
fn each_gets_one_tab_behind_the_others(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let before = shell.read_with(cx, |s, _| s.current());
    started(&mut fake, vec![session(5, "build", API)], cx);
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(5)]]);
    assert_eq!(fake.layout(API).active_tab, 0);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.current(), before);
        assert_eq!(s.messages.iter().map(|m| m.text.to_string()).collect::<Vec<_>>(), ["build is running. Click to go there."]);
    });
    started(&mut fake, vec![session(6, "a", API), session(7, "b", API)], cx);
    fake.show(cx);
    settle(&mut fake, cx);
    assert_eq!(tabs(&fake, API)[1..], [vec![id(5)], vec![id(6)], vec![id(7)]], "only once");
    shell.read_with(cx, |s, _| assert_eq!(s.messages.last().unwrap().text.to_string(), "2 terminals were started here."));
}

#[gpui::test]
fn in_another_workspace_it_is_there_when_that_is_opened(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    started(&mut fake, vec![session(5, "build", WEB)], cx);
    assert_eq!((tabs(&fake, API).len(), tabs(&fake, WEB).len()), (1, 1));
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    assert_eq!(tabs(&fake, WEB), [vec![id(3)], vec![id(5)]]);
    shell.read_with(cx, |s, _| assert_eq!((s.current(), s.messages.len()), (Some(id(3)), 0)));
}

#[gpui::test]
fn one_that_goes_on_in_the_background_stays_there(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| {
        let layout = &mut fake.layouts.iter_mut().find(|(path, _)| path.as_os_str() == API).unwrap().1;
        put(layout, 5);
        layout.close_tab(1);
        fake.look.sessions.push(session(5, "logs", API));
    });
    fake.show(cx);
    settle(&mut fake, cx);
    assert_eq!(tabs(&fake, API).len(), 1);
}

/// The terminal interface is open on the same workspace and was quicker.
#[gpui::test]
fn one_that_has_a_tab_elsewhere_gets_no_second(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.look.sessions.push(session(5, "build", API));
    fake.show(cx);
    let layout = &mut fake.layouts.iter_mut().find(|(path, _)| path.as_os_str() == API).unwrap().1;
    put(layout, 5);
    fake.revision += 1;
    settle(&mut fake, cx);
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(5)]]);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.open.as_ref().unwrap().layout.tabs.len(), 2);
        assert!(s.messages.is_empty(), "nothing of the person's was undone");
    });
}

/// The list names it before the service has answered whoever asked for it here.
#[gpui::test]
fn one_started_here_goes_where_it_was_meant_to(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::SplitRight, window, cx));
    let late = fake.hold(|r| matches!(r, Request::StartSession { .. }), cx).pop().unwrap();
    let reply = fake.reply(&late.request);
    fake.show(cx);
    settle(&mut fake, cx);
    settle(&mut fake, cx);
    late.answer(reply, cx);
    fake.show(cx);
    settle(&mut fake, cx);
    let tabs = tabs(&fake, API);
    assert_eq!((tabs.len(), tabs[0].len()), (1, 3), "{tabs:?}");
}

/// An agent may start many: each has its tab, and none is announced.
#[gpui::test]
fn helpers_of_an_agent_come_quietly(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    let helper = |n| SessionView { started_by: Some(id(1)), ..session(n, "helper", API) };
    started(&mut fake, vec![helper(5), helper(6)], cx);
    assert_eq!(tabs(&fake, API).len(), 3);
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

#[gpui::test]
fn the_first_one_in_an_empty_workspace_is_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.look.sessions.retain(|s| s.workspace.as_os_str() != API);
        fake.layouts.iter_mut().find(|(path, _)| path.as_os_str() == API).unwrap().1 = Layout::new(None);
        fake.layouts.iter_mut().for_each(|(_, layout)| {
            while layout.tabs.first().is_some_and(|t| panes::terminals_in(t).is_empty()) {
                layout.close_tab(0)
            }
        });
    });
    started(&mut fake, vec![session(5, "build", API)], cx);
    assert_eq!(tabs(&fake, API), [vec![id(5)]]);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(5))));
}
