//! What a new terminal can start (`adapter-15`): installed agents only, the most used first.
#![allow(clippy::unwrap_used)]
mod support;

use std::path::PathBuf;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::agents::AgentIcons;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Place, Shell};
use weavr_client::{OtherTool, Request};
use weavr_types::Provider;

fn other(id: &str, name: &str) -> OtherTool {
    OtherTool { id: id.into(), name: name.into(), program: id.into() }
}

fn only_claude(tool: Provider) -> Option<PathBuf> {
    (tool == Provider::ClaudeCode).then(|| PathBuf::from("claude"))
}

/// A page without a terminal in front, on a computer with Claude Code, Copilot and Qwen Code.
fn empty_page(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| {
        f.layouts[0].1.new_tab("2");
        f.other_tools = Some(vec![other("copilot", "GitHub Copilot"), other("qwen", "Qwen Code")]);
    });
    shell.update(cx, |s, cx| {
        s.finds = only_claude;
        cx.notify();
    });
    fake.run(cx);
    (fake, shell, cx)
}

fn open(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_new_terminal(Place::Tab, window, cx));
    cx.run_until_parked();
}

fn in_window(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Vec<String>, String) {
    shell.read_with(cx, |s, _| {
        let Some(Overlay::New(new)) = &s.overlay else { unreachable!("the window is open") };
        (new.choices.iter().map(|c| c.id.clone()).collect(), new.choices[new.at].id.clone())
    })
}

fn on_page(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.startable().into_iter().map(|c| c.id).collect())
}

fn agents_started(fake: &Fake) -> Vec<(String, Option<String>)> {
    let of = |r: &Request| match r {
        Request::StartAgent { tool, alias, model: None, task: None, .. } => Some((tool.clone(), alias.clone())),
        _ => None,
    };
    fake.asked.iter().filter_map(of).collect()
}

#[gpui::test]
fn ac_1_and_4_a_number_starts_the_same_in_the_window_and_on_the_page(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    let all = ["shell", "claude-code", "copilot", "qwen"];
    assert_eq!(on_page(&shell, cx), all);
    open(&shell, cx);
    fake.run(cx);
    assert_eq!(in_window(&shell, cx).0, all);
    press(cx, "escape");
    press(cx, "3");
    fake.run(cx);
    assert_eq!(agents_started(&fake), [("copilot".to_owned(), Some("copilot".to_owned()))]);
    open(&shell, cx);
    fake.run(cx);
    press(cx, "3");
    fake.run(cx);
    assert_eq!(agents_started(&fake)[1].0, "copilot");
    assert_eq!(fake.count(|r| matches!(r, Request::StartSession { .. })), 0);
}

#[gpui::test]
fn ac_11_only_a_start_from_the_window_is_counted(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    press(cx, "4");
    fake.run(cx);
    assert_eq!(agents_started(&fake).len(), 1, "from the page");
    assert!(fake.kept().started.is_empty());
    for _ in 0..2 {
        open(&shell, cx);
        fake.run(cx);
        let at = in_window(&shell, cx).0.iter().position(|id| id == "copilot").unwrap();
        shell.update_in(cx, |s, window, cx| s.start_from_list(at, window, cx));
        fake.run(cx);
    }
    let now = ["copilot", "shell", "claude-code", "qwen"];
    assert_eq!(fake.kept().started.get("copilot"), Some(&2), "it is written down");
    assert_eq!(on_page(&shell, cx), now);
    open(&shell, cx);
    assert_eq!(in_window(&shell, cx).0, now);
}

#[gpui::test]
fn ac_3_a_late_answer_adds_below_and_leaves_the_chosen_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    shell.update(cx, |s, _| {
        s.other_tools = None;
        s.settings.count_start("copilot");
    });
    open(&shell, cx);
    press(cx, "down");
    assert_eq!(in_window(&shell, cx), (vec!["shell".into(), "claude-code".into()], "claude-code".into()));
    fake.run(cx);
    let (rows, chosen) = in_window(&shell, cx);
    assert_eq!(rows, ["shell", "claude-code", "copilot", "qwen"]);
    assert_eq!(chosen, "claude-code");
    press(cx, "escape");
    open(&shell, cx);
    assert_eq!(in_window(&shell, cx).0[0], "copilot", "its right place the next time");
}

#[gpui::test]
fn ac_3_drawing_asks_the_service_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    let asked = |fake: &Fake| fake.count(|r| matches!(r, Request::AgentTools));
    let before = asked(&fake);
    assert!(before > 0, "it was asked when the page appeared");
    for _ in 0..5 {
        shell.update(cx, |_, cx| cx.notify());
        fake.run(cx);
    }
    assert_eq!(asked(&fake), before);
}

#[gpui::test]
fn ac_2_that_there_is_no_agent_is_said_once_it_is_known(cx: &mut TestAppContext) {
    const NONE: &str = "words No coding agent was found on this computer. One that you install appears here.";
    let (mut fake, shell, cx) = at_work(cx);
    shell.update(cx, |s, _| {
        s.finds = |_| None;
        s.other_tools = None;
    });
    open(&shell, cx);
    assert!(cx.debug_bounds(NONE).is_none(), "the service has not answered");
    fake.run(cx);
    assert!(cx.debug_bounds(NONE).is_some());
    press(cx, "escape");
    // One is installed meanwhile.
    fake.other_tools = Some(vec![other("copilot", "GitHub Copilot")]);
    open(&shell, cx);
    fake.run(cx);
    assert!(cx.debug_bounds(NONE).is_none());
    assert_eq!(in_window(&shell, cx).0, ["shell", "copilot"]);
}

/// A service of before: the agents that the app knows itself.
#[gpui::test]
fn an_older_service_has_no_others(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    fake.other_tools = None;
    open(&shell, cx);
    fake.run(cx);
    assert_eq!(in_window(&shell, cx).0, ["shell", "claude-code"]);
}

#[gpui::test]
fn ac_5_every_row_can_be_reached_in_a_low_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = empty_page(cx);
    fake.other_tools = Some((0..10).map(|n| other(&format!("t{n}"), &format!("Tool {n}"))).collect());
    cx.simulate_resize(size(px(1000.), px(420.)));
    open(&shell, cx);
    fake.run(cx);
    let seen = |cx: &mut VisualTestContext, at: usize| {
        let row = cx.debug_bounds(Box::leak(format!("start {at}").into_boxed_str())).unwrap();
        row.top() >= px(44.) && row.bottom() <= px(420.)
    };
    assert!(!seen(cx, 11), "it does not fit");
    for _ in 0..11 {
        press(cx, "down");
    }
    cx.run_until_parked();
    assert!(seen(cx, 11));
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(agents_started(&fake)[0].0, "t9");
}

/// Its own icon, as the agents with an adapter have it; the letters stay where there is none.
#[gpui::test]
fn another_agent_has_the_icon_of_its_program(cx: &mut TestAppContext) {
    fn here() -> std::ffi::OsString {
        std::env::temp_dir().join(format!("weavr-other-icons-{}", std::process::id())).into()
    }
    std::fs::create_dir_all(here()).unwrap();
    std::fs::write(PathBuf::from(here()).join("copilot.exe"), program_with_an_icon("GitHub Copilot CLI")).unwrap();
    let (mut fake, shell, cx) = empty_page(cx);
    shell.update(cx, |s, _| s.looks_on = here);
    open(&shell, cx);
    fake.run(cx);
    let has = |cx: &mut VisualTestContext, name: &str| {
        cx.update(|_, cx| cx.try_global::<AgentIcons>().is_some_and(|icons| icons.has(name)))
    };
    assert!(has(cx, "GitHub Copilot"));
    assert!(!has(cx, "Qwen Code"));
    std::fs::remove_dir_all(here()).unwrap();
}
