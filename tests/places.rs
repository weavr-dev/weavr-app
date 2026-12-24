//! Where things are: workspaces and tabs keep their place until a person moves them, and the
//! parts of the window keep the size a person gave them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::tree::Row;
use weavr_client::{RemoteConnected, RemoteStatus, Request};
use weavr_types::SessionId;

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
    let (mut fake, shell, cx) = at_work_after(cx, |f| f.project("C:\\code\\Blog", tab_with(8), 1));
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
    shell.update_in(cx, |s, window, cx| s.put_project("c:/code/shop-web", 0, window, cx));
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
    let (mut fake, shell, cx) = at_work_after(cx, |f| f.look.sessions.push(session(9, "x", "C:\\code\\mail")));
    assert_eq!(names(&shell, cx), ["mail", "shop-api", "shop-web"]);
    shell.update_in(cx, |s, window, cx| s.put_project("c:/code/shop-web", 1, window, cx));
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
    drag(&mut fake, cx, from, point(px(800.), px(500.)));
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
    let (from, to) = (bounds(cx, "cut three").center(), bounds(cx, "cut one").center() - point(px(0.), px(8.)));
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
    assert!((edge.x - px(268.)).abs() <= px(4.));
    press_at(cx, edge);
    pull_to(cx, point(px(350.), px(300.)));
    let_go(&mut fake, cx, point(px(350.), px(300.)));
    assert_eq!(fake.kept().column_width, Some(350));
    shell.update_in(cx, |s, window, _| assert_eq!(s.main_width(window), 1050.));
    // Escape gives back what it was.
    let edge = bounds(cx, "column edge").center();
    press_at(cx, edge);
    pull_to(cx, point(px(250.), px(300.)));
    press(cx, "escape");
    let_go(&mut fake, cx, point(px(250.), px(300.)));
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
    assert!((bounds(cx, "column edge").center().x - px(268.)).abs() <= px(4.));
}

#[gpui::test]
fn what_teammates_share_is_a_part_of_its_own_at_the_bottom(cx: &mut TestAppContext) {
    let share = |n: usize| {
        json!({"session_id": format!("ses_t{n}"), "owner": "elif", "alias": format!("orders{n}"), "device": "desk",
            "provider": "some-tool", "state": "idle", "capabilities": ["ask"]})
    };
    let (mut fake, _, cx) = at_work_after(cx, |f| {
        f.log_in();
        f.shared = (0..9).map(share).collect();
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    let heading = bounds(cx, "cut Team shares");
    assert!(heading.top() > px(400.), "at the bottom, not after the last workspace: {heading:?}");
    let edge = bounds(cx, "shares edge").center();
    press_at(cx, edge);
    pull_to(cx, edge - point(px(0.), px(100.)));
    let_go(&mut fake, cx, edge - point(px(0.), px(100.)));
    assert!((bounds(cx, "cut Team shares").top() - heading.top() + px(100.)).abs() < px(2.));
    assert!(fake.kept().shares_height.is_some());
    // Folded, only its heading is left and there is nothing to pull.
    let at = bounds(cx, "cut Team shares").center();
    cx.simulate_click(at, Modifiers::default());
    assert!(!there(cx, "shares edge"));
    assert!(bounds(cx, "cut Team shares").top() > heading.top());
}

// ---- the weave ----

#[gpui::test]
fn the_bars_are_in_the_order_of_the_rows(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = four_tabs(cx);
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

/// It is where it was whatever happens to the tabs, so that it can be pressed without looking.
#[gpui::test]
fn the_button_for_a_new_terminal_stays_left_of_the_tabs(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four_tabs(cx);
    let button = bounds(cx, "new tab");
    assert!(button.right() <= bounds(cx, "tab 0").left(), "{button:?}");
    shell.update_in(cx, |s, window, cx| s.go_to_tab(3, window, cx));
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseTab, window, cx));
    fake.run(cx);
    assert_eq!(bounds(cx, "new tab"), button);
    // Without the column it is beside the button that shows it, and before the bars of the weave.
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    let button = bounds(cx, "new tab");
    assert!(button.left() < px(48.), "{button:?}");
    fake.look.sessions.push(session(7, "four", API));
    fake.show(cx);
    assert_eq!(bounds(cx, "new tab"), button);
    cx.simulate_resize(size(px(640.), px(420.)));
    assert_eq!(bounds(cx, "new tab").left(), button.left());
    let at = button.center();
    cx.simulate_click(at, Modifiers::default());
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
    assert!(sign.right() <= bounds(cx, "control minimise").left());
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

#[gpui::test]
fn in_a_low_pane_it_begins_at_its_title_and_is_scrolled(cx: &mut TestAppContext) {
    let (_, _, cx) = empty_tab(cx, 640., 250.);
    let title = bounds(cx, "empty title");
    assert!(title.top() >= px(44.), "{title:?}");
    assert!(bounds(cx, "button Close this pane").top() > px(250.), "it does not fit");
    let middle = point(px(320.), px(150.));
    wheel(cx, middle, point(px(0.), px(-3000.)));
    let last = bounds(cx, "button Close this pane");
    assert!(last.bottom() <= px(250.) && last.top() >= px(44.), "{last:?}");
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
