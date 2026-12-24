//! Terminals that a person keeps at the top of the list (`session-9`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::link::End;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::Settings;
use weavr_app_model::text::Lang;
use weavr_app_model::tree::Row;
use weavr_client::SessionView;
use weavr_types::SessionState;

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

/// The list by its names; the workspace of a pinned one is behind it.
fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let from = |from: Option<String>| from.map(|name| format!(" of {name}")).unwrap_or_default();
    let one = |row: Row| match row {
        Row::Pinned => Some("Pinned".to_owned()),
        Row::Project { project, .. } => Some(project.name),
        Row::Terminal(t) => Some(format!("  {}{}", t.name, from(t.pinned_from))),
        Row::Ended(t) => Some(format!("  ({}){}", t.name, from(t.pinned_from))),
        _ => None,
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().filter_map(one).collect())
}

fn turn(shell: &Entity<Shell>, n: u8, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run_for(Command::Pin, &id(n), window, cx));
    cx.run_until_parked();
}

/// Takes the row of `n` and lets it go at `to`.
fn drag(n: u8, to: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    let from = bounds(cx, &format!("row {}", id(n))).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for at in [from + point(px(0.), px(9.)), to] {
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

/// The service says how many run in each workspace; fewer means that one ended.
fn all_run(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        fake.look.workspaces[0].sessions_running = 2;
        fake.look.workspaces[1].sessions_running = 1;
    })
}

const ALL: [&str; 5] = ["shop-api", "  api", "  tests", "shop-web", "  cart"];

#[gpui::test]
fn a_menu_pins_a_terminal_and_takes_it_back(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    assert_eq!(listed(&shell, cx), ALL);
    assert!(!there(cx, "pinned"), "without one this part takes no room");
    let menu = |words: &str, cx: &mut VisualTestContext| {
        let row = bounds(cx, &format!("row {}", id(3))).center();
        cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(row, MouseButton::Right, Modifiers::default());
        let at = bounds(cx, &format!("cut {words}")).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    menu("Pin to the top", cx);
    // From a workspace that is not open, too, and its name is beside it.
    assert_eq!(listed(&shell, cx), ["Pinned", "  cart of shop-web", "shop-api", "  api", "  tests", "shop-web"]);
    assert!(bounds(cx, "pinned").bottom() <= bounds(cx, &format!("row {}", id(3))).top());
    assert_eq!(fake.kept().pinned, [id(3)], "kept for the next start");
    menu("Unpin", cx);
    assert_eq!(listed(&shell, cx), ALL);
}

#[gpui::test]
fn pinned_terminals_are_there_after_a_start(cx: &mut TestAppContext) {
    let pinned = vec![id(9), id(2), id(3)];
    let settings = Settings { language: Some(Lang::En), pinned, ..Settings::default() };
    let (mut fake, shell, cx) = window_with(settings, cx);
    two_projects(&mut fake);
    fake.show(cx);
    let top = ["Pinned", "  tests of shop-api", "  cart of shop-web"];
    assert_eq!(listed(&shell, cx)[..3], top, "without the one that is nowhere");
}

#[gpui::test]
fn one_whose_program_ended_stays_and_so_does_the_one_that_follows_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = all_run(cx);
    turn(&shell, 1, cx);
    turn(&shell, 2, cx);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    // The service lists it on, as one that ended.
    let one = &mut fake.look.sessions[0];
    (one.state, one.exit_code) = (SessionState::Exited, Some(0));
    fake.ended = vec![one.clone()];
    fake.show(cx);
    assert_eq!(listed(&shell, cx)[..3], ["Pinned", "  (api) of shop-api", "  tests of shop-api"]);
    shell.update_in(cx, |s, window, cx| s.start_over(&id(1), false, true, window, cx));
    fake.run(cx);
    fake.show(cx);
    let all = listed(&shell, cx);
    assert_eq!(all[..3], ["Pinned", "  api of shop-api", "  tests of shop-api"], "in its place");
    assert_ne!(fake.kept().pinned[0], id(1), "it is another one now");
}

#[gpui::test]
fn dragging_pins_puts_in_order_and_unpins(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    // To the top of a list in which nothing is pinned.
    let top = bounds(cx, "cut shop-api").center() - point(px(0.), px(12.));
    drag(3, top, &mut fake, cx);
    assert_eq!(listed(&shell, cx)[..2], ["Pinned", "  cart of shop-web"]);
    // Above it, and a tab moves nowhere by that.
    let above = bounds(cx, &format!("row {}", id(3))).top() + px(3.);
    drag(2, point(top.x, above), &mut fake, cx);
    assert_eq!(listed(&shell, cx), ["Pinned", "  tests of shop-api", "  cart of shop-web", "shop-api", "  api", "shop-web"]);
    let below = bounds(cx, &format!("row {}", id(3))).bottom() - px(3.);
    drag(2, point(top.x, below), &mut fake, cx);
    assert_eq!(listed(&shell, cx)[..3], ["Pinned", "  cart of shop-web", "  tests of shop-api"]);
    assert_eq!(fake.kept().pinned, [id(3), id(2)]);
    // Away from the others.
    let away = bounds(cx, "cut shop-web").center();
    drag(3, away, &mut fake, cx);
    assert_eq!(fake.kept().pinned, [id(2)]);
    // Over the terminals it is let go nowhere.
    drag(2, point(px(900.), px(300.)), &mut fake, cx);
    assert_eq!(fake.kept().pinned, [id(2)]);
}

#[gpui::test]
fn the_keys_move_a_pinned_row(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    for n in [1, 2, 3] {
        turn(&shell, n, cx);
    }
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "home");
    press(cx, "enter");
    press(cx, "down");
    press(cx, "alt-down");
    assert_eq!(fake.kept().pinned, [id(2), id(1), id(3)]);
    press(cx, "alt-up");
    press(cx, "alt-up");
    assert_eq!(fake.kept().pinned, [id(1), id(2), id(3)]);
}

/// One that ended in a workspace that is not open has no pane, and can still be let go.
#[gpui::test]
fn the_menu_of_an_ended_one_elsewhere_offers_only_that(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = all_run(cx);
    turn(&shell, 3, cx);
    let cart = fake.look.sessions.pop().unwrap();
    fake.ended = vec![SessionView { state: SessionState::Exited, ..cart }];
    fake.look.workspaces[1].sessions_running = 0;
    fake.show(cx);
    assert_eq!(listed(&shell, cx)[..2], ["Pinned", "  (cart) of shop-web"]);
    shell.update_in(cx, |s, window, cx| s.open_terminal_menu(&id(3), false, point(px(40.), px(200.)), window, cx));
    shell.read_with(cx, |s, _| {
        let Some(Overlay::Menu { items, .. }) = &s.overlay else { panic!("no menu") };
        assert_eq!(*items, [MenuItem::For(Command::Pin, id(3))]);
    });
}
