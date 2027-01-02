//! Where things are: workspaces and tabs keep their place until a person moves them, and the
//! parts of the window keep the size a person gave them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::mac::MAC;
use weavr_app_model::places::SHORTCUTS;
use weavr_app_model::team::theirs;
use weavr_app_model::tree::Row;
use weavr_client::{RemoteConnected, RemoteStatus, Request};
use weavr_types::{SessionId, workspace_key};

fn bounds(cx: &mut VisualTestContext, selector: &str) -> gpui::Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn press_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
}

fn pull_to(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, Some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
}

fn let_go(fake: &mut Fake, cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

fn drag(fake: &mut Fake, cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    press_at(cx, from);
    pull_to(cx, from + point(px(8.), px(8.)));
    pull_to(cx, to);
    let_go(fake, cx, to);
}

fn names(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row: Row| match row {
        Row::Project { project, .. } => Some(project.name),
        _ => None,
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().filter_map(one).collect())
}

fn ordered(fake: &Fake) -> Vec<Vec<String>> {
    let one = |r: &Request| match r {
        Request::OrderWorkspaces { paths } => Some(paths.iter().map(|p| p.display().to_string()).collect()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// api with tests beside it, one, two and three, each in a tab.
fn four_tabs(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = at_work_after(cx, |f| {
        for (n, name) in [(4, "one"), (5, "two"), (6, "three")] {
            let pane = f.layouts[0].1.new_tab(name);
            f.layouts[0].1.tabs.last_mut().unwrap().title = Some(name.into());
            f.layouts[0].1.assign(pane, SessionId::parse(&id(n)).unwrap());
            f.look.sessions.push(session(n, name, API));
        }
        f.layouts[0].1.active_tab = 0;
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    (fake, shell, cx)
}

fn tabs(fake: &Fake) -> Vec<String> {
    fake.layout(API).tabs.iter().map(|t| t.title.clone().unwrap_or_else(|| "api".into())).collect()
}

// ---- workspaces ----

#[gpui::test]
fn working_in_a_workspace_moves_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
    // The service names the one that changed last first.
    fake.look.workspaces.reverse();
    fake.look.workspaces[0].updated_at_ms = 99;
    fake.show(cx);
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
}

#[gpui::test]
fn the_places_of_the_service_are_kept(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| f.project(&folder("Blog"), tab_with(8), 1));
    assert_eq!(names(&shell, cx), ["Blog", "shop-api", "shop-web"]);
    fake.look.workspaces[1].place = Some(0);
    fake.look.workspaces[0].place = Some(1);
    fake.show(cx);
    assert_eq!(names(&shell, cx), ["shop-web", "shop-api", "Blog"]);
}

#[gpui::test]
fn a_workspace_is_dragged_to_its_new_place(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let (from, to) = (bounds(cx, "cut shop-web").center(), bounds(cx, "cut shop-api").center());
    press_at(cx, from);
    pull_to(cx, from + point(px(0.), px(-8.)));
    pull_to(cx, to);
    assert!(there(cx, "drop mark"));
    let_go(&mut fake, cx, to);
    assert!(!there(cx, "drop mark"));
    assert_eq!(ordered(&fake), [[WEB, API]], "all of them, as they are shown");
    assert_eq!(names(&shell, cx), ["shop-web", "shop-api"]);
    shell.read_with(cx, |s, _| assert_eq!(s.project_name(), "shop-api", "it was moved, not opened"));
    // A look from before does not throw it back.
    fake.updates.send(weavr_app::link::Update::Look(Box::new(fake.look.clone()))).unwrap();
    fake.run(cx);
    assert_eq!(names(&shell, cx), ["shop-web", "shop-api"]);
    // And in the end it is as the service says.
    fake.show(cx);
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
}

#[gpui::test]
fn a_refused_move_goes_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.put_project(&workspace_key(WEB.as_ref()), 0, window, cx));
    let held = fake.hold(|r| matches!(r, Request::OrderWorkspaces { .. }), cx);
    assert_eq!(names(&shell, cx), ["shop-web", "shop-api"], "at once");
    for one in held {
        one.answer(weavr_client::Response::Error { code: "busy".into() }, cx);
    }
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
    shell.read_with(cx, |s, _| assert_eq!(s.messages.len(), 1));
}

#[gpui::test]
fn an_older_service_cannot_keep_places_and_that_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| f.look.contract = 4);
    let (from, to) = (bounds(cx, "cut shop-web").center(), bounds(cx, "cut shop-api").center());
    drag(&mut fake, cx, from, to);
    assert!(ordered(&fake).is_empty());
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
    shell.read_with(cx, |s, _| assert!(s.messages.iter().any(|m| m.text.contains("older than this app"))));
}

#[gpui::test]
fn the_menu_and_the_keys_move_a_workspace(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let at = bounds(cx, "cut shop-api").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    assert!(!there(cx, "cut Move up"), "it is the first");
    let at = bounds(cx, "cut Move down").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert_eq!(names(&shell, cx), ["shop-web", "shop-api"]);
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.tree_focus.clone(), cx);
        let rows = s.tree_rows();
        let at = rows.iter().rposition(|r| matches!(r, Row::Project { .. })).unwrap();
        s.put_tree_at(at, &rows);
    });
    press(cx, "alt-up");
    fake.run(cx);
    assert_eq!(names(&shell, cx), ["shop-api", "shop-web"]);
    assert_eq!(ordered(&fake).len(), 2);
}

/// A folder that nobody opened has terminals but is not stored: it has no place to keep.
#[gpui::test]
fn only_stored_workspaces_are_named(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |f| f.look.sessions.push(session(9, "x", &folder("mail"))));
    assert_eq!(names(&shell, cx), ["mail", "shop-api", "shop-web"]);
    shell.update_in(cx, |s, window, cx| s.put_project(&workspace_key(WEB.as_ref()), 1, window, cx));
    fake.run(cx);
    assert_eq!(ordered(&fake), [[WEB, API]]);
}

// ---- tabs ----

#[gpui::test]
fn a_tab_is_dragged_and_the_same_one_stays_in_front(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let (from, to) = (bounds(cx, "tab 0").center(), bounds(cx, "tab 2").center() + point(px(30.), px(0.)));
    drag(&mut fake, cx, from, to);
    assert_eq!(tabs(&fake), ["one", "two", "api", "three"]);
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.active_tab, 2));
    // One that is not in front does not come there.
    let (from, to) = (bounds(cx, "tab 3").center(), bounds(cx, "tab 0").center() - point(px(30.), px(0.)));
    drag(&mut fake, cx, from, to);
    assert_eq!(tabs(&fake), ["three", "one", "two", "api"]);
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.active_tab, 3));
}

#[gpui::test]
fn a_hand_that_shakes_still_clicks(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let at = bounds(cx, "tab 1").center();
    press_at(cx, at);
    pull_to(cx, at + point(px(3.), px(1.)));
    assert!(!there(cx, "drop mark"));
    let_go(&mut fake, cx, at + point(px(3.), px(1.)));
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.active_tab, 1));
    assert_eq!(tabs(&fake), ["api", "one", "two", "three"]);
}

#[gpui::test]
fn escape_and_a_place_far_away_leave_everything_as_it_was(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let (from, to) = (bounds(cx, "tab 1").center(), bounds(cx, "tab 3").center() + point(px(40.), px(0.)));
    press_at(cx, from);
    pull_to(cx, to);
    assert!(there(cx, "drop mark"));
    press(cx, "escape");
    assert!(!there(cx, "drop mark"));
    let_go(&mut fake, cx, to);
    // Over the list: among the terminals it would go beside a pane.
    drag(&mut fake, cx, from, point(px(100.), px(500.)));
    assert_eq!(tabs(&fake), ["api", "one", "two", "three"]);
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.active_tab, 0));
    assert_eq!(fake.typed(1), "", "Escape was not for the program");
}

#[gpui::test]
fn the_keys_and_the_menu_move_a_tab(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    press(cx, "ctrl-shift-pagedown");
    fake.run(cx);
    assert_eq!(tabs(&fake), ["one", "api", "two", "three"]);
    press(cx, "ctrl-shift-pageup");
    press(cx, "ctrl-shift-pageup");
    fake.run(cx);
    assert_eq!(tabs(&fake), ["api", "one", "two", "three"], "it ends at the edge");
    let at = bounds(cx, "tab 3").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    fake.run(cx);
    assert!(!there(cx, "cut Move to the right"));
    let at = bounds(cx, "cut Move to the left").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert_eq!(tabs(&fake), ["api", "one", "three", "two"]);
}

/// The rows of the open workspace are in the order of its tabs.
#[gpui::test]
fn a_terminal_that_is_dragged_takes_its_tab_with_it(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    // By their rows: the same names are in the tabs too.
    let mut row = |n| bounds(cx, &format!("row {}", id(n))).center();
    let (from, to) = (row(6), row(4) - point(px(0.), px(8.)));
    drag(&mut fake, cx, from, to);
    assert_eq!(tabs(&fake), ["api", "three", "one", "two"]);
}

#[gpui::test]
fn all_tabs_are_as_wide_as_each_other(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let width = |cx: &mut VisualTestContext, i: usize| bounds(cx, &format!("tab {i}")).size.width;
    let wide = width(cx, 1);
    assert_eq!([width(cx, 0), width(cx, 2), width(cx, 3)], [wide; 3]);
    shell.update_in(cx, |s, _, _| {
        let layout = &mut s.open.as_mut().unwrap().layout;
        layout.tabs[1].title = Some("a title that is much longer than any tab can be".into());
        for n in 0..12 {
            layout.new_tab(&format!("n{n}"));
        }
    });
    fake.show(cx);
    let less = width(cx, 1);
    assert!(less < wide);
    assert_eq!([width(cx, 0), width(cx, 5), width(cx, 15)], [less; 3]);
}

/// The button is there for the pointer only, and comes without moving the title.
#[gpui::test]
fn the_cross_comes_with_the_pointer(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    assert!((0..4).all(|i| !there(cx, &format!("close tab {i}"))));
    let before = bounds(cx, "tab 1");
    cx.simulate_mouse_move(before.center(), None, Modifiers::default());
    assert!(there(cx, "close tab 1") && !there(cx, "close tab 0"));
    assert_eq!(bounds(cx, "tab 1"), before);
    let cross = bounds(cx, "close tab 1").center();
    cx.simulate_click(cross, Modifiers::default());
    fake.run(cx);
    assert_eq!(tabs(&fake), ["api", "two", "three"]);
}

#[gpui::test]
fn a_long_title_goes_by_under_the_pointer_unless_things_should_stand_still(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    shell.update_in(cx, |s, _, _| {
        s.open.as_mut().unwrap().layout.tabs[1].title = Some("a title that is much longer than any tab can be".into());
    });
    fake.show(cx);
    assert!(!there(cx, "goes by 1"));
    let (short, long) = (bounds(cx, "tab 2").center(), bounds(cx, "tab 1").center());
    cx.simulate_mouse_move(short, None, Modifiers::default());
    assert!(!there(cx, "goes by 2"));
    cx.simulate_mouse_move(long, None, Modifiers::default());
    assert!(there(cx, "goes by 1"));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    shell.update(cx, |_, cx| cx.notify());
    assert!(!there(cx, "goes by 1"));
}

// ---- sizes ----

#[gpui::test]
fn the_column_is_made_wider_at_its_edge(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let edge = bounds(cx, "column edge").center();
    assert!((edge.x - px(SHORTCUTS + 268.)).abs() <= px(4.));
    press_at(cx, edge);
    pull_to(cx, point(px(SHORTCUTS + 350.), px(300.)));
    let_go(&mut fake, cx, point(px(SHORTCUTS + 350.), px(300.)));
    assert_eq!(fake.kept().column_width, Some(350));
    shell.update_in(cx, |s, window, _| assert_eq!(s.main_width(window), 1050. - SHORTCUTS));
    // Escape gives back what it was.
    let edge = bounds(cx, "column edge").center();
    press_at(cx, edge);
    pull_to(cx, point(px(SHORTCUTS + 250.), px(300.)));
    press(cx, "escape");
    let_go(&mut fake, cx, point(px(SHORTCUTS + 250.), px(300.)));
    shell.read_with(cx, |s, _| assert_eq!(s.settings.column_width, Some(350)));
    // Twice on the edge: as at first.
    let position = bounds(cx, "column edge").center();
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
    }
    cx.run_until_parked();
    assert_eq!(fake.kept().column_width, None);
    assert!((bounds(cx, "column edge").center().x - px(SHORTCUTS + 268.)).abs() <= px(4.));
}

#[gpui::test]
fn what_teammates_share_is_a_part_of_its_own_at_the_bottom(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_shares(9, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let heading = bounds(cx, "cut Team shares");
    // It has all that the workspaces leave, down to the foot, and these are not cut.
    let (foot, cut) = shell.update_in(cx, |s, window, _| (s.list_end(window), s.tree_scroll.max_offset().y));
    assert_eq!((shell.read_with(cx, |s, _| s.team_scroll.bounds().bottom()), cut), (px(foot), px(0.)));
    let edge = bounds(cx, "shares edge").center();
    press_at(cx, edge);
    pull_to(cx, edge + point(px(0.), px(100.)));
    let_go(&mut fake, cx, edge + point(px(0.), px(100.)));
    assert!((bounds(cx, "cut Team shares").top() - heading.top() - px(100.)).abs() < px(2.));
    assert!(fake.kept().shares_height.is_some());
    // Folded, only its heading is left and there is nothing to pull.
    let at = bounds(cx, "cut Team shares").center();
    cx.simulate_click(at, Modifiers::default());
    assert!(!there(cx, "shares edge"));
    assert!(bounds(cx, "cut Team shares").top() > heading.top());
}

/// Elif shares so many terminals.
fn with_shares(count: usize, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = at_work_after(cx, |f| {
        f.log_in();
        f.shared = shares(count);
    });
    cx.simulate_resize(size(px(1400.), px(700.)));
    (fake, shell, cx)
}

fn shares(count: usize) -> Value {
    let one = |n: usize| {
        json!({"session_id": format!("ses_t{n}"), "owner": "elif", "alias": format!("orders{n}"), "device": "desk",
            "provider": "some-tool", "state": "idle", "capabilities": ["ask"]})
    };
    (0..count).map(one).collect()
}

/// Its last row ends just above what is below the part.
#[gpui::test]
fn the_part_of_teammates_is_as_high_as_its_rows(cx: &mut TestAppContext) {
    let mut alone = cx.clone();
    let (_fake, shell, cx) = with_shares(2, cx);
    let part = shell.read_with(cx, |s, _| s.team_scroll.bounds());
    let last = bounds(cx, "theirs ses_t1").bottom();
    assert!(part.bottom() - last < px(8.), "{:?} are blank", part.bottom() - last);
    // Nothing in it can be pulled apart when there is only one.
    let (_fake, _, cx) = with_shares(1, &mut alone);
    assert!(!there(cx, "shares edge"));
}

#[gpui::test]
fn the_edge_of_teammates_shares_does_not_jump_and_keeps_what_was_chosen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_shares(3, cx);
    shell.update(cx, |s, cx| {
        s.settings.shares_height = Some(250);
        cx.notify();
    });
    let top = |cx: &mut VisualTestContext| bounds(cx, "cut Team shares").top();
    let (at_first, edge) = (top(cx), bounds(cx, "shares edge"));
    // Taken at its lowest point, and hardly moved.
    let taken = point(edge.center().x, edge.bottom() - px(1.));
    press_at(cx, taken);
    pull_to(cx, taken - point(px(0.), px(1.)));
    assert_eq!(top(cx), at_first, "it jumped");
    // Up there is nothing more to show; down it goes along.
    pull_to(cx, taken - point(px(0.), px(60.)));
    assert_eq!(top(cx), at_first);
    pull_to(cx, taken - point(px(0.), px(1.)));
    let_go(&mut fake, cx, taken - point(px(0.), px(1.)));
    assert_eq!(fake.kept().shares_height, Some(250));
    // With more rows it is as high as it was made.
    shell.update_in(cx, |s, window, cx| s.on_team_shares(theirs(&shares(9)), window, cx));
    cx.run_until_parked();
    assert_eq!(shell.update_in(cx, |s, window, _| s.shares_height(window)), 250.);
    shell.update_in(cx, |s, window, cx| s.on_team_shares(theirs(&shares(3)), window, cx));
    cx.run_until_parked();
    press_at(cx, taken);
    pull_to(cx, taken + point(px(0.), px(30.)));
    let_go(&mut fake, cx, taken + point(px(0.), px(30.)));
    assert_eq!(top(cx), at_first + px(30.));
}

// ---- the weave ----

#[gpui::test]
fn the_bars_are_in_the_order_of_the_rows(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    shell.update(cx, |s, _| s.settings.only_agents = false);
    fake.stage(&[(5, "waiting"), (1, "working")]);
    fake.show(cx);
    let list = [(1, "api"), (2, "tests"), (4, "one"), (5, "two"), (6, "three"), (3, "cart")];
    let mut before = (px(0.), px(0.));
    for (n, _) in list {
        let bar = bounds(cx, &format!("bar {}", id(n)));
        let row = bounds(cx, &format!("row {}", id(n)));
        assert!(bar.left() > before.0 && row.top() > before.1, "{n}");
        before = (bar.left(), row.top());
    }
}

/// The rows of each workspace, by the names of the terminals.
fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row: Row| match row {
        Row::Project { project, .. } => Some(project.name),
        Row::Terminal(terminal) => Some(format!("  {}", terminal.name)),
        Row::Ended(ended) => Some(format!("  ({})", ended.name)),
        _ => None,
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().filter_map(one).collect())
}

#[gpui::test]
fn opening_another_workspace_moves_no_terminal(cx: &mut TestAppContext) {
    // In both the tabs are not in the order in which their programs were started.
    let (mut fake, shell, cx) = at_work_after(cx, |f| {
        for (project, path, n, name) in [(1, WEB, 6, "pay"), (1, WEB, 4, "shop"), (0, API, 7, "docs"), (0, API, 5, "logs")] {
            let pane = f.layouts[project].1.new_tab(name);
            f.layouts[project].1.assign(pane, SessionId::parse(&id(n)).unwrap());
            f.look.sessions.push(session(n, name, path));
        }
        for one in &mut f.look.workspaces {
            (one.tabs, one.sessions_running) = (3, 3);
        }
        f.look.sessions.sort_by_key(|s| s.id.clone());
        for (at, one) in f.look.sessions.iter_mut().enumerate() {
            one.started_at_ms = at as i64;
        }
        f.layouts[0].1.active_tab = 0;
        f.layouts[1].1.active_tab = 0;
    });
    let before = listed(&shell, cx);
    let in_tabs = ["  cart", "  pay", "  shop"];
    assert!(before.windows(3).any(|rows| rows == in_tabs), "{before:?}");
    for n in [3, 1, 4, 5] {
        shell.update_in(cx, |s, window, cx| s.choose(&id(n), window, cx));
        fake.run(cx);
        assert_eq!(listed(&shell, cx), before, "after {n}");
    }
}

// ---- the title bar ----

/// It is beside the last tab, where the new one comes. With more tabs than there is room for it stays
/// in sight at their end.
#[gpui::test]
fn the_button_for_a_new_terminal_is_right_of_the_tabs(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let gap = |cx: &mut VisualTestContext, last: &str| bounds(cx, "new tab").left() - bounds(cx, last).right();
    assert!((px(0.)..px(1.)).contains(&gap(cx, "whole tab 3")), "{:?}", gap(cx, "whole tab 3"));
    shell.update_in(cx, |s, window, cx| s.go_to_tab(3, window, cx));
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseTab, window, cx));
    fake.run(cx);
    assert!((px(0.)..px(1.)).contains(&gap(cx, "whole tab 2")), "{:?}", gap(cx, "whole tab 2"));
    // Without the column the bars of the weave are before the tabs, too.
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    assert!((px(0.)..px(1.)).contains(&gap(cx, "whole tab 2")), "{:?}", gap(cx, "whole tab 2"));
    for _ in 0..12 {
        shell.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx));
        fake.run(cx);
        fake.show(cx);
    }
    cx.simulate_resize(size(px(640.), px(420.)));
    cx.run_until_parked();
    assert!(fake.layout(API).tabs.len() > 10);
    let button = bounds(cx, "new tab");
    assert!(button.size.width == px(38.) && button.right() < px(640.), "{button:?}");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::New(_)))));
}

/// The chosen tab is told by its colour alone; the ribbon says where something goes on.
#[gpui::test]
fn the_ribbon_of_a_tab_says_that_an_agent_works_or_asks(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let ribbons = |cx: &mut VisualTestContext| {
        let names = (0..4).flat_map(|i| ["works", "waits"].map(|what| format!("ribbon {i} {what}")));
        names.filter(|name| there(cx, name)).collect::<Vec<_>>()
    };
    fake.stage(&[(1, "idle"), (4, "idle")]);
    fake.show(cx);
    assert!(ribbons(cx).is_empty(), "nothing goes on: {:?}", ribbons(cx));
    fake.stage(&[(1, "working"), (4, "tool"), (5, "waiting")]);
    fake.show(cx);
    assert_eq!(ribbons(cx), ["ribbon 0 works", "ribbon 1 works", "ribbon 2 waits"]);
    // A question matters more than work in the same tab.
    fake.stage(&[(1, "working"), (2, "waiting")]);
    fake.show(cx);
    assert_eq!(ribbons(cx), ["ribbon 0 waits"]);
}

/// The one that waits stands still, and so do all for somebody who wants that.
#[gpui::test]
fn the_ribbon_moves_only_while_an_agent_works(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let moving = |cx: &mut VisualTestContext| (0..4).filter(|i| there(cx, &format!("ribbon {i} moves"))).collect::<Vec<_>>();
    fake.stage(&[(1, "working"), (4, "tool"), (5, "waiting")]);
    fake.show(cx);
    assert_eq!(moving(cx), [0, 1]);
    assert!(there(cx, "ribbon 0 works") && there(cx, "ribbon 2 waits"));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    shell.update(cx, |_, cx| cx.notify());
    assert!(moving(cx).is_empty() && there(cx, "ribbon 0 works"));
}

/// Behind another window the ribbon rests: its colours still say that work goes on, and it moves
/// again when the person has the window in front of them.
#[gpui::test]
fn the_ribbon_rests_while_the_window_is_not_in_front(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let moving = |cx: &mut VisualTestContext| (0..4).filter(|i| there(cx, &format!("ribbon {i} moves"))).collect::<Vec<_>>();
    fake.stage(&[(1, "working"), (5, "waiting")]);
    fake.show(cx);
    assert_eq!(moving(cx), [0], "it moves in front");
    cx.deactivate_window();
    fake.show(cx);
    assert!(moving(cx).is_empty() && there(cx, "ribbon 0 works"), "it rests, in its colours");
    cx.update(|window, _| window.activate_window());
    fake.show(cx);
    assert_eq!(moving(cx), [0], "it moves again in front");
}

/// A tab is round at its top: a ribbon with square ends beside that looks like a mistake.
#[gpui::test]
fn the_ribbon_goes_from_one_round_corner_of_its_tab_to_the_other(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    fake.stage(&[(1, "working"), (5, "waiting")]);
    fake.show(cx);
    let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.6);
    for (scale, still) in [(1., false), (1., true), (1.3, false), (1.3, true)] {
        shell.update_in(cx, |s, window, cx| {
            cx.set_reduce_motion(still);
            s.follow_text_scale(scale, window, cx);
        });
        for (i, what) in [(0, "works"), (2, "waits")] {
            let (face, ribbon) = (bounds(cx, &format!("face {i}")), bounds(cx, &format!("ribbon {i} {what}")));
            // Inside the line around the tab.
            assert!(near(ribbon.left(), face.left() + px(1.)), "{scale} {still} {what}: {ribbon:?} in {face:?}");
            assert!(near(ribbon.right(), face.right() - px(1.)), "{scale} {still} {what}: {ribbon:?} in {face:?}");
            let corners = ["left", "right"].map(|side| bounds(cx, &format!("corner {i} {side}")));
            assert!(corners[0].origin == face.origin && corners[1].top_right() == face.top_right(), "{corners:?} on {face:?}");
            assert!(corners.iter().all(|corner| corner.bottom() >= ribbon.bottom()), "all of the ribbon ends at a round corner");
        }
        assert!(!there(cx, "corner 1 left"), "nothing is cut off where nothing goes on");
    }
}

/// Agents work for hours: their ribbons may not have the terminals drawn again and again.
#[gpui::test]
fn a_ribbon_that_moves_draws_nothing_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    fake.stage(&[(1, "working"), (4, "working"), (5, "working")]);
    fake.show(cx);
    assert!(there(cx, "ribbon 0 moves"));
    let drawn = Rc::new(Cell::new(0));
    let count = drawn.clone();
    let _watch = cx.update(|_, cx| cx.observe(&shell, move |_, _| count.set(count.get() + 1)));
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!((drawn.get(), cx.update(|window, cx| window.simulate_next_frame(cx))), (0, 0));
}

/// Whichever pane has the focus decides, as it does for the name.
#[gpui::test]
fn a_tab_has_the_icon_of_its_program(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let icons = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let of = |i: usize, what: &str| format!("icon {i} {what}");
        [0, 1, 2, 3].map(|i| (there(cx, &of(i, "Agent")), there(cx, &of(i, "terminal"))))
    };
    let (agent, terminal) = ((true, false), (false, true));
    assert_eq!(icons(cx), [terminal; 4]);
    // The one beside api in the first tab, and one that is quiet.
    fake.stage(&[(2, "waiting"), (4, "idle")]);
    fake.show(cx);
    assert_eq!(icons(cx), [terminal, agent, terminal, terminal]);
    let pane = weavr_app_model::panes::tab_of(fake.layout(API), &id(2)).unwrap().1;
    shell.update_in(cx, |s, window, cx| s.focus_pane(pane, window, cx));
    assert_eq!(icons(cx), [agent, agent, terminal, terminal]);
    // Another program is started in it.
    fake.stage(&[(2, "waiting")]);
    fake.show(cx);
    assert_eq!(icons(cx), [agent, terminal, terminal, terminal]);
}

/// The icon takes its part of every tab, whether something goes on in it or not, and the sign of a
/// shared terminal takes more.
#[gpui::test]
fn a_title_goes_by_as_soon_as_it_is_cut(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    fake.log_in();
    let mut rooms = Vec::new();
    for shares in [Vec::new(), vec![shared_out(4, "logs")]] {
        fake.look.shares = shares;
        fake.show(cx);
        let has = f32::from(bounds(cx, "tab 1").size.width);
        let at = bounds(cx, "tab 1").center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        let mut cut = 0;
        for long in 5..40 {
            let title = "m".repeat(long);
            shell.update_in(cx, |s, _, _| s.open.as_mut().unwrap().layout.tabs[1].title = Some(title.clone()));
            fake.layouts[0].1.tabs[1].title = Some(title.clone());
            fake.show(cx);
            let needs = cx.update(|window, _| Shell::text_width(&title, gpui::FontWeight::NORMAL, window));
            assert_eq!(there(cx, "goes by 1"), needs > has, "{needs} in {has}");
            cut += usize::from(needs > has);
        }
        assert!((1..35).contains(&cut), "some fit and some do not: {cut}");
        rooms.push(has);
    }
    assert!(there(cx, "tab eye 1 open") && rooms[1] < rooms[0], "{rooms:?}");
}

#[gpui::test]
fn the_sign_of_a_browser_is_short(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let one = |n: u8, label: &str| RemoteConnected { browser_id: format!("b{n}"), label: label.into(), since_ms: 1 };
    let status = |connected| Some(RemoteStatus { on: true, connected, ..RemoteStatus::default() });
    fake.look.remote = status(vec![one(1, "Chrome · Windows")]);
    fake.show(cx);
    assert!(there(cx, "cut Chrome") && there(cx, "button Disconnect"));
    let sign = bounds(cx, "browser marker");
    assert!(sign.size.width < px(210.), "{sign:?}");
    // macOS draws its own buttons, at the left.
    assert_eq!(there(cx, "control minimise"), !MAC);
    assert!(MAC || sign.right() <= bounds(cx, "control minimise").left());
    fake.look.remote = status(vec![one(1, "Chrome · Windows"), one(2, "Safari · iPhone")]);
    fake.show(cx);
    assert!(there(cx, "cut Chrome +1"));
}

// ---- the page for starting something ----

/// Another tab in front, with nothing in it, in a window of this size.
fn empty_tab(cx: &mut TestAppContext, width: f32, height: f32) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = at_work_after(cx, |f| {
        f.layouts[0].1.new_tab("2");
    });
    cx.simulate_resize(size(px(width), px(height)));
    (fake, shell, cx)
}

fn wheel(cx: &mut VisualTestContext, position: Point<Pixels>, by: Point<Pixels>) {
    let delta = gpui::ScrollDelta::Pixels(by);
    cx.simulate_event(gpui::ScrollEvent { position, delta, ..Default::default() });
    cx.run_until_parked();
}

#[gpui::test]
fn the_page_for_starting_something_is_in_the_middle_where_it_fits(cx: &mut TestAppContext) {
    let (_, _, cx) = empty_tab(cx, 1200., 900.);
    let (first, last) = (bounds(cx, "empty title"), bounds(cx, "button Close this pane"));
    let (above, below) = (first.top() - px(44.), px(900.) - last.bottom());
    assert!((above - below).abs() < px(2.), "{above:?} {below:?}");
}

/// Low enough also where no agent is installed and the page is short.
#[gpui::test]
fn in_a_low_pane_it_begins_at_its_title_and_is_scrolled(cx: &mut TestAppContext) {
    let (_, _, cx) = empty_tab(cx, 640., 150.);
    let title = bounds(cx, "empty title");
    assert!(title.top() >= px(44.), "{title:?}");
    assert!(bounds(cx, "button Close this pane").top() > px(150.), "it does not fit");
    let middle = point(px(320.), px(100.));
    wheel(cx, middle, point(px(0.), px(-3000.)));
    let last = bounds(cx, "button Close this pane");
    assert!(last.bottom() <= px(150.) && last.top() >= px(44.), "{last:?}");
    wheel(cx, middle, point(px(0.), px(3000.)));
    assert_eq!(bounds(cx, "empty title"), title);
}

/// How many can be started depends on the computer, so the last row may be the first one too.
#[gpui::test]
fn the_keys_keep_the_chosen_row_in_sight(cx: &mut TestAppContext) {
    let (_, shell, cx) = empty_tab(cx, 640., 150.);
    let seen = |cx: &mut VisualTestContext| {
        let at = shell.read_with(cx, |s, _| s.empty_at);
        let row = bounds(cx, &format!("start {at}"));
        row.top() >= px(44.) && row.bottom() <= px(150.)
    };
    assert!(!seen(cx), "it begins at its title");
    for _ in 0..9 {
        press(cx, "down");
        assert!(seen(cx));
    }
    wheel(cx, point(px(320.), px(100.)), point(px(0.), px(-3000.)));
    assert!(!seen(cx), "the wheel goes where it is turned");
    for _ in 0..9 {
        press(cx, "up");
        assert!(seen(cx));
    }
    press(cx, "tab");
    let close = bounds(cx, "button Close this pane");
    assert!(close.top() >= px(44.) && close.bottom() <= px(150.), "what has the keyboard is seen: {close:?}");
}

// ---- more tabs than fit ----

/// api with tests beside it, and so many more tabs, named after their number.
fn many_tabs(cx: &mut TestAppContext, more: usize) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = at_work_after(cx, |f| {
        for n in 1..=more {
            let pane = f.layouts[0].1.new_tab(&n.to_string());
            f.layouts[0].1.tabs[n].title = Some(format!("n{n}"));
            f.layouts[0].1.assign(pane, SessionId::parse(&id(n as u8 + 10)).unwrap());
            f.look.sessions.push(session(n as u8 + 10, &format!("n{n}"), API));
        }
        f.layouts[0].1.active_tab = 0;
    });
    cx.simulate_resize(size(px(1000.), px(700.)));
    (fake, shell, cx)
}

/// The numbers on the buttons at both ends of the row; 0 where there is none.
fn hidden(cx: &mut VisualTestContext) -> [usize; 2] {
    cx.run_until_parked();
    ["left", "right"].map(|side| (1..60).find(|n| there(cx, &format!("hidden {side} {n}"))).unwrap_or(0))
}

/// The same, counted from where the tabs are.
fn out_of_sight(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> [usize; 2] {
    let numbers = hidden(cx);
    let row = shell.read_with(cx, |s, _| s.tabs.bounds());
    let edge = |cx: &mut VisualTestContext, side: &str, n: usize| bounds(cx, &format!("hidden {side} {n}"));
    let from = if numbers[0] > 0 { edge(cx, "left", numbers[0]).right() } else { row.left() };
    let to = if numbers[1] > 0 { edge(cx, "right", numbers[1]).left() } else { row.right() };
    let count = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.tabs.len());
    let tabs: Vec<_> = (0..count).map(|i| bounds(cx, &format!("whole tab {i}"))).collect();
    let left = tabs.iter().filter(|tab| tab.left() < from - px(1.5)).count();
    [left, tabs.iter().filter(|tab| tab.right() > to + px(1.5)).count()]
}

#[gpui::test]
fn the_ends_of_the_row_say_how_many_tabs_are_hidden(cx: &mut TestAppContext) {
    let (_, shell, cx) = many_tabs(cx, 23);
    for (width, scale) in
        [(1000., 1.), (1000., 1.25), (1440., 1.), (1437., 1.1), (1440., 1.5), (692., 1.), (640., 1.), (640., 1.5)]
    {
        cx.simulate_resize(size(px(width), px(700.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        for front in [0, 1, 11, 22, 23, 9] {
            shell.update_in(cx, |s, window, cx| s.go_to_tab(front, window, cx));
            let numbers = hidden(cx);
            assert_eq!(numbers, out_of_sight(&shell, cx), "{width} x{scale}, tab {front}");
            assert!((numbers[0]..24 - numbers[1]).contains(&front), "{front} is seen: {numbers:?}");
            assert!(numbers[0] == 0 || front > 0, "no button at the first tab: {numbers:?}");
            assert!(numbers[1] == 0 || front < 23, "and none at the last: {numbers:?}");
        }
        // Neither the wheel nor a stop in the middle of a tab makes them wrong.
        let at = shell.read_with(cx, |s, _| s.tabs.bounds()).center();
        for by in [90., 33., -210., -3000.] {
            wheel(cx, at, point(px(0.), px(by)));
            assert_eq!(hidden(cx), out_of_sight(&shell, cx), "{width} x{scale}, by {by}");
        }
        assert_eq!(hidden(cx)[1], 0, "the end");
    }
}

/// The tabs go by below a pointer that rests: the one that is there at last comes to the front.
#[gpui::test]
fn the_tab_that_the_row_stops_at_comes_to_the_front(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = many_tabs(cx, 9);
    let row = shell.read_with(cx, |s, _| s.tabs.bounds());
    let from = bounds(cx, &format!("header {}", id(1)));
    press_at(cx, from.origin + point(px(12.), from.size.height / 2.));
    pull_to(cx, from.center());
    pull_to(cx, point(row.right() - px(4.), row.center().y));
    for _ in 0..200 {
        cx.executor().advance_clock(std::time::Duration::from_millis(16));
        cx.run_until_parked();
    }
    assert!(there(cx, &format!("header {}", id(19))));
    press(cx, "escape");
    fake.run(cx);
    assert!(!there(cx, &format!("header {}", id(19))));
}

/// With the keys there is no pointer at the end of the row: it goes with the line in it, and with the
/// tab that is looked at.
#[gpui::test]
fn a_long_row_follows_the_keys(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = many_tabs(cx, 9);
    // The last tab in sight ends with the row, or is cut by it.
    for width in [700., 760., 840., 900., 1000., 1070., 1150., 1230.] {
        cx.simulate_resize(size(px(width), px(700.)));
        fake.run(cx);
        let row = shell.read_with(cx, |s, _| s.tabs.bounds());
        // Above the pane beside it, above both, and into the row.
        for key in ["ctrl-shift-y", "up", "up", "up"] {
            press(cx, key);
        }
        for place in 0..9 {
            let mark = bounds(cx, "drop mark");
            assert!(row.left() <= mark.left() && mark.right() <= row.right() + px(1.), "{width}, {place}: {mark:?} in {row:?}");
            press(cx, "right");
        }
        press(cx, "escape");
        assert_eq!(shell.read_with(cx, |s, _| s.tabs.offset().x), px(0.), "{width}: the one in front is in sight again");
        for key in ["ctrl-shift-y", "pageup"] {
            press(cx, key);
        }
        let tab = bounds(cx, "whole tab 9");
        assert!(row.left() <= tab.left() && tab.right() <= row.right() + px(1.), "{width}: {tab:?} in {row:?}");
        press(cx, "escape");
        assert!(shell.read_with(cx, |s, _| s.tabs.max_offset().x) > px(0.), "{width}: the row is longer than its room");
    }
}

/// The row goes on while something is held at its end, and not while that is below it.
#[gpui::test]
fn a_long_row_goes_on_only_under_what_is_held_there(cx: &mut TestAppContext) {
    // At some widths a tab that is cut by the end of the row is the last one that is seen.
    for (header, width) in [(false, 1000.), (true, 1000.), (false, 1040.), (false, 1080.), (false, 1120.), (true, 1160.)] {
        let (mut fake, shell, cx) = many_tabs(cx, 9);
        cx.simulate_resize(size(px(width), px(700.)));
        let hidden = out_of_sight(&shell, cx);
        let row = shell.read_with(cx, |s, _| s.tabs.bounds());
        let from = if header { bounds(cx, &format!("header {}", id(1))) } else { bounds(cx, "tab 0") };
        press_at(cx, from.origin + point(px(12.), from.size.height / 2.));
        let wait = |cx: &mut VisualTestContext| {
            for _ in 0..30 {
                cx.executor().advance_clock(std::time::Duration::from_millis(16));
                cx.run_until_parked();
            }
        };
        pull_to(cx, point(row.right() - px(4.), px(300.)));
        wait(cx);
        assert_eq!(out_of_sight(&shell, cx), hidden, "beside a pane");
        pull_to(cx, point(row.right() - px(4.), row.center().y));
        wait(cx);
        assert!(out_of_sight(&shell, cx)[0] > hidden[0], "at the end of the row");
        // In the empty part of the title bar it is still the last place that is seen.
        pull_to(cx, point(row.right() + px(20.), row.center().y));
        let mark = bounds(cx, "drop mark");
        assert!(mark.left() >= row.left() && mark.right() <= row.right() + px(3.), "{width}: {mark:?} in {row:?}");
        press(cx, "escape");
        fake.run(cx);
    }
}

#[gpui::test]
fn a_click_on_the_number_goes_to_the_tabs_it_counts(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = many_tabs(cx, 23);
    let before = hidden(cx);
    assert_eq!(before[0], 0);
    let at = bounds(cx, &format!("hidden right {}", before[1])).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    let after = hidden(cx);
    assert_eq!(after[0], 24 - before[1], "it begins with the first that was hidden");
    shell.read_with(cx, |s, _| assert_eq!(s.open.as_ref().unwrap().layout.active_tab, 0, "the one in front stays"));
    let at = bounds(cx, &format!("hidden left {}", after[0])).center();
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(hidden(cx), before);
}

#[gpui::test]
fn where_all_tabs_fit_there_is_no_number(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = many_tabs(cx, 3);
    cx.simulate_resize(size(px(1400.), px(700.)));
    fake.show(cx);
    assert_eq!(hidden(cx), [0, 0]);
}

#[gpui::test]
fn a_hidden_tab_that_waits_is_told_from_its_button(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = many_tabs(cx, 23);
    let waits = |cx: &mut VisualTestContext| ["left", "right"].map(|side| there(cx, &format!("waits {side}")));
    fake.stage(&[(1, "waiting"), (33, "working")]);
    fake.show(cx);
    assert_eq!(waits(cx), [false, false], "it is seen in the row");
    fake.stage(&[(33, "waiting")]);
    fake.show(cx);
    assert_eq!(waits(cx), [false, true]);
    shell.update_in(cx, |s, window, cx| s.go_to_tab(20, window, cx));
    fake.stage(&[(1, "waiting"), (33, "idle")]);
    fake.show(cx);
    assert_eq!(waits(cx), [true, false]);
}

// ---- a name that is changed where it stands ----

/// One of several presses in the same place, and letting go.
fn click_no(cx: &mut VisualTestContext, position: Point<Pixels>, click_count: usize) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(position, None, modifiers);
    cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
    cx.run_until_parked();
}

fn click_twice(fake: &mut Fake, cx: &mut VisualTestContext, at: Point<Pixels>) {
    click_no(cx, at, 1);
    fake.run(cx);
    click_no(cx, at, 2);
    fake.run(cx);
}

fn front(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.active_tab)
}

fn renamed(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| match r {
        Request::Rename { target, alias } => Some(format!("{target} {alias}")),
        Request::RenameWorkspace { path, title } => Some(format!("{} {title}", path.display())),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

#[gpui::test]
fn two_clicks_change_the_name_of_a_tab_in_its_place(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let at = bounds(cx, "tab 1").center();
    click_no(cx, at, 1);
    assert_eq!((front(&shell, cx), there(cx, "rename here")), (1, false), "the first shows it at once");
    fake.run(cx);
    click_no(cx, at, 2);
    let (field, tab) = (bounds(cx, "rename here"), bounds(cx, "whole tab 1"));
    assert!(field.left() > tab.left() && field.right() <= tab.right(), "{field:?} in {tab:?}");
    assert!(!there(cx, "over"), "no window");
    // All of it is selected.
    cx.simulate_input("pay");
    press(cx, "enter");
    fake.run(cx);
    assert!(!there(cx, "rename here"));
    assert_eq!(tabs(&fake), ["api", "pay", "two", "three"]);
    assert_eq!(renamed(&fake), [format!("{} pay", id(4))], "and its terminal, as from the window");
    cx.simulate_input("x");
    assert_eq!(fake.typed(4), "x", "the keyboard is back in the terminal");
}

#[gpui::test]
fn escape_keeps_the_old_name_and_an_empty_one_goes_back(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let at = bounds(cx, "tab 1").center();
    click_twice(&mut fake, cx, at);
    cx.simulate_input("pay");
    press(cx, "escape");
    fake.run(cx);
    assert!(!there(cx, "rename here"));
    // Nothing was changed: nothing is sent, and a tab without a title does not get one.
    for i in [1, 0] {
        let at = bounds(cx, &format!("tab {i}")).center();
        click_twice(&mut fake, cx, at);
        assert!(there(cx, "rename here"));
        press(cx, "enter");
        fake.run(cx);
    }
    assert_eq!((tabs(&fake), renamed(&fake).len()), (["api", "one", "two", "three"].map(String::from).to_vec(), 0));
    assert_eq!(fake.layout(API).tabs[0].title, None);
    click_twice(&mut fake, cx, at);
    press(cx, "backspace");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs[1].title, None, "its own name again");
}

#[gpui::test]
fn a_click_elsewhere_keeps_the_new_name(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let (at, other) = (bounds(cx, "tab 1").center(), bounds(cx, "tab 3").center());
    click_twice(&mut fake, cx, at);
    cx.simulate_input("pay");
    // In the field itself it only moves the cursor.
    let inside = bounds(cx, "rename here").center();
    click_no(cx, inside, 1);
    assert!(there(cx, "rename here"));
    click_no(cx, other, 1);
    fake.run(cx);
    assert!(!there(cx, "rename here"));
    assert_eq!(tabs(&fake), ["api", "pay", "two", "three"]);
    assert_eq!(front(&shell, cx), 3, "and does what it is for");
    // So does a command.
    click_twice(&mut fake, cx, other);
    cx.simulate_input("mail");
    press(cx, "ctrl-1");
    fake.run(cx);
    assert_eq!((tabs(&fake)[3].as_str(), front(&shell, cx)), ("mail", 0));
}

#[gpui::test]
fn two_clicks_on_the_cross_rename_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let title = bounds(cx, "tab 1").center();
    // The tab that comes there was pressed before.
    let two = bounds(cx, "tab 2").center();
    click_no(cx, two, 1);
    fake.run(cx);
    cx.simulate_mouse_move(title, None, Modifiers::default());
    let cross = bounds(cx, "close tab 1").center();
    click_twice(&mut fake, cx, cross);
    assert_eq!(tabs(&fake), ["api", "two", "three"]);
    assert!(!there(cx, "rename here"));
    // Nor when the second is beside the cross of the tab that came.
    cx.simulate_mouse_move(title, None, Modifiers::default());
    let cross = bounds(cx, "close tab 1").center();
    click_no(cx, cross, 1);
    fake.run(cx);
    click_no(cx, title, 2);
    assert!(!there(cx, "rename here"));
}

#[gpui::test]
fn the_second_press_moves_no_tab(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
    let (at, far) = (bounds(cx, "tab 1").center(), bounds(cx, "tab 3").center() + point(px(40.), px(0.)));
    click_no(cx, at, 1);
    fake.run(cx);
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(gpui::MouseDownEvent { button, position: at, modifiers, click_count: 2, first_mouse: false });
    pull_to(cx, far);
    assert!(!there(cx, "drop mark"));
    let_go(&mut fake, cx, far);
    assert_eq!(tabs(&fake), ["api", "one", "two", "three"]);
}

/// The first click opens it, and that may take longer than the second click.
#[gpui::test]
fn two_clicks_change_the_name_of_a_workspace_in_its_place(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let at = bounds(cx, "cut shop-web").center();
    click_no(cx, at, 1);
    let mut opens = fake.hold(|r| matches!(r, Request::OpenWorkspace { .. }), cx);
    assert_eq!(opens.len(), 1, "at once");
    click_no(cx, at, 2);
    assert!(there(cx, "rename here"));
    cx.simulate_input("we");
    opens.remove(0).go_on(&mut fake, cx);
    shell.read_with(cx, |s, _| assert_eq!(s.project_name(), "shop-web", "it is open"));
    cx.simulate_input("b");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(renamed(&fake), [format!("{WEB} web")]);
    assert_eq!([1, 2, 3].map(|n| fake.typed(n)), [""; 3]);
    cx.simulate_input("x");
    assert_eq!(fake.typed(3), "x", "the keyboard goes to what was opened");
}

#[gpui::test]
fn a_name_that_is_refused_in_its_place_is_told(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let at = bounds(cx, "cut shop-web").center();
    click_twice(&mut fake, cx, at);
    cx.simulate_input("web");
    press(cx, "enter");
    for one in fake.hold(|r| matches!(r, Request::RenameWorkspace { .. }), cx) {
        one.answer(weavr_client::Response::Error { code: "invalid_request".into() }, cx);
    }
    shell.read_with(cx, |s, _| assert!(s.messages[0].failure && s.messages[0].text.contains("shop-web")));
}

/// It was closed in the terminal interface: the keyboard does not stay in a field that is gone.
#[gpui::test]
fn a_tab_that_goes_takes_its_field_with_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let at = bounds(cx, "tab 1").center();
    click_twice(&mut fake, cx, at);
    shell.update_in(cx, |s, window, cx| s.close_tab(1, window, cx));
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none()));
    assert_eq!(renamed(&fake).len(), 0);
}
