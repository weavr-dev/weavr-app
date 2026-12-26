//! An agent without the Weavr skill is offered it, once and without a window (`adapter-12`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::sync::{Arc, Mutex};

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::shell::Shell;

/// What the `weavr` program was asked, and the state of the skill that it tells.
#[derive(Clone)]
struct Weavr {
    asked: Arc<Mutex<Vec<String>>>,
    state: Arc<Mutex<&'static str>>,
    writes: bool,
}

impl Weavr {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// An agent called `tool` runs in the first terminal; the skill of Claude Code is in `state`.
fn with<'a>(
    state: &'static str,
    tool: &str,
    writes: bool,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, Weavr, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let weavr = Weavr { asked: Arc::default(), state: Arc::new(Mutex::new(state)), writes };
    let one = weavr.clone();
    shell.update(cx, |s, _| {
        s.teaching.weavr = Some(Arc::new(move |words: &[&str]| {
            one.asked.lock().unwrap().push(words.join(" "));
            if words == ["skill", "install"] {
                if one.writes {
                    *one.state.lock().unwrap() = "current";
                }
                return Some(String::new());
            }
            let state = *one.state.lock().unwrap();
            Some(format!(r#"[{{"path": "x", "tools": ["claude-code"], "state": "{state}"}}]"#))
        }));
    });
    fake.stage(&[(1, "idle")]);
    for agent in fake.look.agents.iter_mut().flatten() {
        agent.name = tool.into();
    }
    fake.show(cx);
    cx.run_until_parked();
    (fake, shell, weavr, cx)
}

fn there(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(format!("cut {words}").leak()).is_some()
}

const MISSING: &str = "Claude Code does not have the Weavr skill.";

#[gpui::test]
fn it_is_offered_and_installed_with_one_click(cx: &mut TestAppContext) {
    let (mut fake, shell, weavr, cx) = with("missing", "Claude Code", true, cx);
    assert!(there(cx, MISSING));
    read_it(cx);
    assert!(click(cx, "Install"));
    fake.run(cx);
    assert_eq!(weavr.asked(), ["skill --json", "skill install", "skill --json"]);
    assert!(!there(cx, MISSING));
    shell.read_with(cx, |s, _| {
        assert!(s.messages[0].text.starts_with("The Weavr skill is installed.") && !s.messages[0].failure);
    });
}

/// It has a place of its own: over the terminals, which make room, and below the tabs.
#[gpui::test]
fn the_line_covers_neither_the_tabs_nor_the_terminals(cx: &mut TestAppContext) {
    let (_fake, shell, _, cx) = with("missing", "Claude Code", true, cx);
    let below = |cx: &mut VisualTestContext| shell.update_in(cx, |s, window, _| s.panes_area(window).height);
    assert!(there(cx, MISSING));
    let (line, tab) =
        (cx.debug_bounds("cut Claude Code does not have the Weavr skill.").unwrap(), cx.debug_bounds("tab 0").unwrap());
    let button = cx.debug_bounds("button Install").unwrap();
    assert!(line.top() >= tab.bottom() && button.top() >= tab.bottom(), "{line:?} {button:?} {tab:?}");
    let with_it = below(cx);
    assert!(click(cx, "Not now"));
    cx.run_until_parked();
    assert!(below(cx) > with_it, "the terminals have the room again");
}

#[gpui::test]
fn one_of_another_version_is_brought_up_to_date(cx: &mut TestAppContext) {
    let (_fake, _, _, cx) = with("outdated", "Claude Code", true, cx);
    assert!(there(cx, "Claude Code has an older Weavr skill."));
    read_it(cx);
    assert!(click(cx, "Update"));
}

#[gpui::test]
fn what_could_not_be_written_is_said(cx: &mut TestAppContext) {
    let (_fake, shell, _, cx) = with("missing", "Claude Code", false, cx);
    read_it(cx);
    assert!(click(cx, "Install"));
    cx.run_until_parked();
    shell.read_with(cx, |s, _| assert!(s.messages[0].failure));
    assert!(!there(cx, MISSING), "it does not ask on and on");
}

#[gpui::test]
fn who_has_it_or_changed_it_is_not_asked(cx: &mut TestAppContext) {
    for state in ["current", "changed"] {
        let (_fake, _, weavr, cx) = with(state, "Claude Code", true, cx);
        assert_eq!(weavr.asked(), ["skill --json"], "once, although it looked more often");
        assert!(!there(cx, MISSING), "{state}");
    }
}

#[gpui::test]
fn a_tool_that_reads_no_skill_makes_nobody_look(cx: &mut TestAppContext) {
    let (_fake, _, weavr, _) = with("missing", "my-own-tool", true, cx);
    assert!(weavr.asked().is_empty());
}

#[gpui::test]
fn not_now_is_for_this_window_and_never_is_kept(cx: &mut TestAppContext) {
    let (mut fake, _, weavr, cx) = with("missing", "Claude Code", true, cx);
    assert!(click(cx, "Not now"));
    fake.show(cx);
    assert!(!there(cx, MISSING));
    assert_eq!(weavr.asked().len(), 1);
    let (fake, _, _, cx) = with("missing", "Claude Code", true, cx);
    read_it(cx);
    assert!(click(cx, "Don't ask again"));
    assert!(!there(cx, MISSING) && !fake.kept().offer_skill);
}
