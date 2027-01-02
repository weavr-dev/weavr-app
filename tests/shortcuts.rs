//! The bar of shortcuts (`arrange-9`), the list that it opens, and the looks at that (`arrange-1`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{
    Bounds, Entity, Modifiers, MouseButton, MouseExitEvent, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::mac::{MAC, beside_strip};
use weavr_app_model::places::SHORTCUTS;
use weavr_app_model::settings::Settings;
use weavr_client::SessionView;
use weavr_types::{Child, Kind, SessionId, SessionState};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = bounds(cx, selector).center();
    cx.simulate_click(at, NONE);
    cx.run_until_parked();
}

fn toggle(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    cx.run_until_parked();
}

fn small() -> Settings {
    Settings { column: false, ..Settings::default() }
}

/// A row of every kind: pinned (3), an agent that waits and is shared (1), one that works (2), a
/// helper of the first one that failed (4), work in the background, and a terminal of a teammate.
fn every_kind(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { pinned: vec![id(3)], only_agents: false, ..settings };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        let layout = &mut fake.layouts[0].1;
        let pane = layout.new_tab("checker");
        layout.assign(pane, SessionId::parse(&id(4)).unwrap());
        layout.active_tab = 0;
        let (state, started_by) = (SessionState::Exited, Some(id(1)));
        fake.ended.push(SessionView { state, exit_code: Some(3), started_by, ..session(4, "checker", API) });
        fake.shared = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
            "provider": "some-tool", "state": "idle", "capabilities": ["ask"]}]);
        let ends = weavr_types::iso8601_utc(now_ms() + 600_000);
        let share = json!({"id": "grt_1", "session_id": id(1), "session_alias": "api", "grantee": "elif", "team": "Shop",
            "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
        fake.look.shares = vec![serde_json::from_value(share).unwrap()];
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.stage(&[(1, "waiting"), (2, "working")]);
    let search = Child::new(Kind::Subagent, Some("Refunds".into()));
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![search]);
    fake.show(cx);
    (fake, shell, cx)
}

/// Where each row begins and ends, by names that the strip and the open column share.
fn heights(cx: &mut VisualTestContext) -> Vec<(String, Pixels, Pixels)> {
    let row = |n: u8| format!("row {}", id(n));
    let rows = ["pinned".into(), row(3), "workspace shop-api".into(), row(1), row(2), row(4), "work Refunds".into()];
    let more = ["workspace shop-web", "team shares", "theirs ses_far"].map(String::from);
    let one = |row: String| {
        let b = bounds(cx, &row);
        (row, b.top(), b.bottom())
    };
    rows.into_iter().chain(more).map(one).collect()
}

// ---- small and open ----

// ---- what stands beside it ----

// ---- a look at it ----

const RESTS: Duration = Duration::from_millis(170);
const LEAVES: Duration = Duration::from_millis(280);
const SHORT: Duration = Duration::from_millis(10);

fn move_to(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_move(point(px(x), px(y)), None, NONE);
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

/// The pointer rests on the button until the column is open.
fn peek(cx: &mut VisualTestContext) {
    move_to(cx, 20., 100.);
    wait(cx, RESTS);
    assert!(there(cx, "column"), "it did not open");
}

fn small_in(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = every_kind(small(), cx);
    move_to(cx, 700., 400.);
    (fake, shell, cx)
}

#[gpui::test]
fn ac_4_a_look_opens_after_a_rest_and_closes_after_leaving(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = small_in(cx);
    move_to(cx, 20., 100.);
    wait(cx, RESTS - SHORT);
    assert!(!there(cx, "column"), "too early");
    // It moves on over the button: that is still a rest.
    move_to(cx, 24., 110.);
    wait(cx, SHORT);
    assert_eq!(bounds(cx, "column").left(), px(SHORTCUTS), "beside the bar");
    assert!(there(cx, "shortcuts") && !there(cx, "hide column"));
    // Over the whole of it.
    move_to(cx, 250., 300.);
    wait(cx, LEAVES * 3);
    assert!(there(cx, "column"));
    move_to(cx, 700., 300.);
    wait(cx, LEAVES - SHORT);
    assert!(there(cx, "column"));
    // Back in time.
    move_to(cx, 100., 300.);
    wait(cx, LEAVES);
    assert!(there(cx, "column"));
    move_to(cx, 700., 300.);
    wait(cx, LEAVES);
    assert!(!there(cx, "column") && there(cx, "shortcuts"));
    // Out of the window at its left edge.
    peek(cx);
    cx.simulate_event(MouseExitEvent::default());
    wait(cx, LEAVES);
    assert!(!there(cx, "column"));
}

#[gpui::test]
fn ac_4_passing_over_it_opens_nothing(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = small_in(cx);
    for _ in 0..3 {
        move_to(cx, 20., 100.);
        wait(cx, RESTS - SHORT);
        move_to(cx, 300., 400.);
        wait(cx, RESTS * 2);
        assert!(!there(cx, "column"));
    }
    // Nor does something that is pulled over it, like words that are being chosen.
    let left = MouseButton::Left;
    cx.simulate_mouse_down(point(px(500.), px(400.)), left, NONE);
    cx.simulate_mouse_move(point(px(20.), px(100.)), left, NONE);
    wait(cx, RESTS * 2);
    assert!(!there(cx, "column"));
    cx.simulate_mouse_up(point(px(20.), px(100.)), left, NONE);
}

#[gpui::test]
fn ac_4_it_stays_while_something_of_it_is_held(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = small_in(cx);
    // A menu.
    peek(cx);
    let row = bounds(cx, "workspace shop-api").center();
    cx.simulate_mouse_move(row, None, NONE);
    cx.simulate_mouse_down(row, MouseButton::Right, NONE);
    cx.simulate_mouse_up(row, MouseButton::Right, NONE);
    move_to(cx, 700., 300.);
    wait(cx, LEAVES * 2);
    assert!(there(cx, "column") && there(cx, "over"));
    press(cx, "escape");
    wait(cx, LEAVES);
    assert!(!there(cx, "column"), "without the menu it closes");
    // A name.
    peek(cx);
    let name = bounds(cx, "cut shop-api").center();
    cx.simulate_mouse_move(name, None, NONE);
    let path = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().path.clone());
    shell.update_in(cx, |s, window, cx| s.rename_project_here(path, window, cx));
    move_to(cx, 700., 300.);
    wait(cx, LEAVES * 2);
    assert!(there(cx, "column") && there(cx, "rename here"));
    press(cx, "escape");
    wait(cx, LEAVES);
    assert!(!there(cx, "column"));
    // A row.
    peek(cx);
    let from = bounds(cx, "workspace shop-web").center();
    cx.simulate_mouse_move(from, None, NONE);
    cx.simulate_mouse_down(from, MouseButton::Left, NONE);
    cx.simulate_mouse_move(from + point(px(9.), px(0.)), MouseButton::Left, NONE);
    cx.simulate_mouse_move(point(px(700.), from.y), MouseButton::Left, NONE);
    wait(cx, LEAVES * 2);
    assert!(there(cx, "column"));
    cx.simulate_mouse_up(point(px(700.), from.y), MouseButton::Left, NONE);
    move_to(cx, 701., 300.);
    wait(cx, LEAVES);
    assert!(!there(cx, "column"));
    fake.run(cx);
}

#[gpui::test]
fn ac_1_a_pin_keeps_it_open_and_makes_room_for_it(cx: &mut TestAppContext) {
    let (fake, shell, cx) = small_in(cx);
    peek(cx);
    let before = heights(cx);
    let pin = bounds(cx, "pin column").center();
    cx.simulate_mouse_move(pin, None, NONE);
    press_on(cx, "pin column");
    assert!(fake.kept().column);
    assert_eq!(heights(cx), before);
    shell.update_in(cx, |s, window, _| assert_eq!(s.main_width(window), 1400. - SHORTCUTS - 268.));
    move_to(cx, 700., 300.);
    wait(cx, LEAVES * 2);
    assert!(there(cx, "column") && there(cx, "hide column") && !there(cx, "pin column"));
    // Made small with the pointer on the list, by the keyboard: the pointer did not ask for a look.
    move_to(cx, 20., 100.);
    toggle(&shell, cx);
    move_to(cx, 21., 100.);
    wait(cx, RESTS * 2);
    assert!(there(cx, "shortcuts") && !there(cx, "column"));
    move_to(cx, 700., 400.);
    peek(cx);
}

#[gpui::test]
fn ac_5_a_look_gives_no_terminal_a_new_size_and_takes_no_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = small_in(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
    fake.run(cx);
    fake.typed(2);
    let sizes = [1, 2].map(|n| fake.sizes_of(n));
    let places = shell.update_in(cx, |s, window, _| s.places(window));
    peek(cx);
    cx.simulate_input("ls");
    // Also while its edge is pulled.
    let edge = bounds(cx, "column edge").center();
    cx.simulate_mouse_move(edge, None, NONE);
    cx.simulate_mouse_down(edge, MouseButton::Left, NONE);
    cx.simulate_mouse_move(point(px(SHORTCUTS + 330.), px(300.)), MouseButton::Left, NONE);
    cx.simulate_mouse_up(point(px(SHORTCUTS + 330.), px(300.)), MouseButton::Left, NONE);
    assert_eq!(bounds(cx, "column").size.width, px(330.));
    move_to(cx, 700., 300.);
    wait(cx, LEAVES);
    assert!(!there(cx, "column"));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(2), "lsx");
    assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes);
    assert_eq!(shell.update_in(cx, |s, window, _| s.places(window)), places);
}

/// AC-10. It opens for the keyboard, and closes when that has done its work there.
#[gpui::test]
fn ac_10_the_keyboard_goes_to_the_list_and_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = every_kind(small(), cx);
    let go = |cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
        wait(cx, LEAVES * 2);
        assert!(there(cx, "column"), "it stays as long as the keyboard is there");
    };
    let is_there = |cx: &mut VisualTestContext| shell.update_in(cx, |s, window, _| s.tree_focus.is_focused(window));
    go(cx);
    assert!(is_there(cx));
    press(cx, "escape");
    assert!(!there(cx, "column") && !is_there(cx));
    assert!(!fake.kept().column, "it is as small as it was");
    go(cx);
    shell.update(cx, |s, _| {
        let rows = s.tree_rows();
        s.put_tree_at(rows.iter().position(|row| row.id() == id(2)).unwrap(), &rows);
    });
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));
    assert!(!there(cx, "column") && !is_there(cx));
}

/// What is worked out for the parts of the column is what is drawn there, small and open.
#[gpui::test]
fn the_heights_that_are_reckoned_with_are_those_of_the_rows(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = every_kind(Settings::default(), cx);
    let check = |cx: &mut VisualTestContext, what: &str| {
        cx.run_until_parked();
        shell.update_in(cx, |s, window, _| {
            let needs = s.column_needs();
            let end = |list: &gpui::ScrollHandle| list.bounds_for_item(list.children_count() - 1).unwrap().bottom();
            let tree = f32::from(end(&s.tree_scroll) - s.tree_scroll.bounds().top()) + 6.;
            assert_eq!(needs.tree, tree, "{what}");
            assert_eq!(s.shares_height(window), needs.team, "{what}");
            let blank = s.team_scroll.bounds().bottom() - end(&s.team_scroll);
            assert_eq!(blank, px(6.), "{what}");
        });
    };
    check(cx, "open");
    // Headings with nothing between them.
    shell.update_in(cx, |s, window, cx| {
        for project in s.projects() {
            s.fold(&project.key, window, cx);
        }
    });
    check(cx, "folded");
}

// ---- the bar ----

/// AC-1, AC-3: it is there in every window, nothing lies under it, and no agent stands in it.
#[gpui::test]
fn the_bar_is_always_there_and_no_agent_is_in_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = every_kind(small(), cx);
    assert!(there(cx, "waiting 1") && !there(cx, &format!("row {}", id(1))) && !there(cx, "column"));
    for (width, height) in [(1400., 800.), (700., 600.), (559., 500.), (480., 340.)] {
        cx.simulate_resize(size(px(width), px(height)));
        for column in [true, false] {
            shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.column = column));
            fake.run(cx);
            let bar = bounds(cx, "shortcuts");
            assert_eq!((bar.origin, bar.size), (Point::default(), size(px(SHORTCUTS), px(height))), "{width} {column}");
            for part in ["foot find", "foot workspaces", "foot team", "foot settings"] {
                let part = bounds(cx, part);
                assert!(part.left() >= px(0.) && part.right() <= bar.right() && part.bottom() <= bar.bottom(), "{part:?}");
            }
            let first = bounds(cx, &format!("header {}", id(1)));
            assert!(first.left() >= bar.right(), "{width} {column}: {first:?}");
        }
    }
    // In a low window the last ones of the upper group have no room.
    assert!(there(cx, "foot artifacts") && !there(cx, "foot jobs"));
}

/// AC-2.
#[gpui::test]
fn each_button_does_what_its_command_does(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = every_kind(Settings::default(), cx);
    press_on(cx, "foot workspaces");
    assert!(!there(cx, "column") && !fake.kept().column);
    press_on(cx, "foot workspaces");
    assert!(there(cx, "column") && fake.kept().column);
    assert_eq!(bounds(cx, "column").left(), px(SHORTCUTS));
    let pages = [("artifacts", Page::Artifacts), ("mods", Page::Mods), ("agents", Page::Agents), ("jobs", Page::Jobs)];
    for (button, page) in pages {
        press_on(cx, &format!("foot {button}"));
        fake.run(cx);
        let open = shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(now)) if now == page));
        assert!(open, "{button}");
        assert!(there(cx, "shortcuts"), "it stays beside the page");
    }
    press_on(cx, "foot find");
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Palette(..)))));
}

/// On a Mac the window's own buttons are wider than the bar.
#[gpui::test]
fn the_title_bar_begins_beside_the_bar(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = at_work_with(small(), cx, |_| {});
    cx.simulate_resize(size(px(1400.), px(800.)));
    assert!(bounds(cx, "whole tab 0").left() >= px(SHORTCUTS + beside_strip(MAC, false, SHORTCUTS)));
}
