//! What an agent runs in the background: a row with an icon below the agent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_types::{Child, Kind};

fn child(kind: Kind, name: &str) -> Child {
    Child::new(kind, Some(name.into()))
}

/// This terminal has an agent called "Agent" that runs all of this in the background.
fn with_work(n: u8, children: Vec<Child>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.stage(&[(n, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].background = Some(children);
    fake.show(cx);
    (fake, shell, cx)
}

fn row(name: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(format!("work {name}").leak()).unwrap_or_else(|| panic!("no row of {name}"))
}

#[gpui::test]
fn each_kind_of_work_has_its_icon(cx: &mut TestAppContext) {
    let all = [(Kind::Shell, "cargo test"), (Kind::Subagent, "Find the tables"), (Kind::Task, "Something else")];
    let (_, _, cx) = with_work(3, all.map(|(kind, name)| child(kind, name)).to_vec(), cx);
    for (name, picture) in [
        ("cargo test", "icon of command"),
        // As beside the terminal of the agent, which has no tab here and is drawn before it.
        ("Find the tables", "agent Agent"),
        ("Something else", "icon of other work"),
    ] {
        let row = row(name, cx);
        let words = cx.debug_bounds(format!("cut {name}").leak()).unwrap();
        let icon = cx.debug_bounds(picture).unwrap_or_else(|| panic!("no {picture}"));
        assert!(row.contains(&icon.center()) && icon.right() <= words.left(), "{name}: {icon:?} in {row:?}");
    }
}

/// Not all work has a name, and two sub-agents can have the same one.
#[gpui::test]
fn the_arrows_reach_work_that_looks_the_same(cx: &mut TestAppContext) {
    let unnamed = Child::new(Kind::Task, None);
    let (_, shell, cx) = with_work(1, vec![unnamed.clone(), unnamed, child(Kind::Shell, "cargo test")], cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "home");
    let places: Vec<usize> = (0..6)
        .map(|_| {
            press(cx, "down");
            shell.read_with(cx, |s, _| s.tree_place(&s.tree_rows()))
        })
        .collect();
    assert_eq!(places, [1, 2, 3, 4, 5, 6]);
}
