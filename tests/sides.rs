//! Where the list, the panels and the terminals stand in the window (`arrange-4`). The panels of
//! mods are in `mods.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::sync::Arc;
use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::ui::shell::{Shell, TITLE_HEIGHT};
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::{Settings, Strip};
use weavr_app_model::sides::Side;
use weavr_client::Request;

fn place(cx: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    place(cx, selector).is_some()
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn point_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = place(cx, selector).unwrap_or_else(|| panic!("no {selector}")).center();
    point_at(cx, at);
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn run(shell: &Entity<Shell>, command: Command, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    cx.run_until_parked();
}

fn list(column: bool, strip: Strip, column_width: Option<u16>) -> Settings {
    Settings { column, strip, column_width, ..Settings::default() }
}

/// What is seen of the list, how wide, and how far from its side the terminals begin.
fn stands(shell: &Entity<Shell>, width: f32, cx: &mut VisualTestContext) -> (&'static str, f32, f32) {
    let seen = ["column", "strip"].into_iter().find_map(|name| Some((name, place(cx, name)?)));
    let at_right = shell.read_with(cx, |s, _| s.settings.list_side == Side::Right);
    let (name, wide) = seen.map_or(("nothing", 0.), |(name, place)| {
        // At the right it stands below the window's own buttons.
        let (at, from) = if at_right { (place.right(), px(width)) } else { (place.left(), px(0.)) };
        assert_eq!((at, place.top()), (from, px(if at_right { TITLE_HEIGHT } else { 0. })), "{name}");
        (name, f32::from(place.size.width))
    });
    // api and tests are side by side: from the left edge of one to the right edge of the other.
    let [left, right] = [1, 2].map(|n| place(cx, &format!("header {}", id(n))));
    let from = left.unwrap().left();
    let to = if at_right { width - wide } else { width };
    if let Some(right) = right {
        assert!((right.right() - px(to)).abs() < px(2.), "{right:?} in {width}");
    }
    let corner = shell.update_in(cx, |s, window, _| s.panes_corner(window));
    assert_eq!(corner.y, px(TITLE_HEIGHT));
    assert!((corner.x - from).abs() < px(2.), "{corner:?} and {from:?}");
    (name, wide, if at_right { wide } else { f32::from(corner.x) })
}

/// AC-12: what was chosen before opens as it was, in windows of each width.
#[gpui::test]
fn ac_12_everything_stands_where_it_stood(cx: &mut TestAppContext) {
    let table = [
        (list(true, Strip::Icons, None), [("column", 232.), ("column", 232.), ("column", 268.), ("column", 268.)]),
        (list(true, Strip::Hidden, Some(420)), [("column", 380.), ("column", 420.), ("column", 420.), ("column", 420.)]),
        (list(false, Strip::Icons, None), [("strip", 46.); 4]),
        (list(false, Strip::Names, Some(420)), [("strip", 112.); 4]),
        (list(false, Strip::Hidden, None), [("nothing", 0.); 4]),
    ];
    for (settings, expected) in table {
        let mut cx = cx.clone();
        // As the release before wrote it, and read again.
        let (_fake, shell, cx) = at_work_with(Settings::read(&settings.write()), &mut cx, |_| {});
        for (width, (name, wide)) in [860., 1099., 1100., 1500.].into_iter().zip(expected) {
            cx.simulate_resize(size(px(width), px(800.)));
            assert_eq!(stands(&shell, width, cx), (name, wide, wide), "{settings:?} in {width}");
        }
    }
}

/// AC-2 and AC-12: the list stays open until the terminals would have less than 480, its strip stays
/// after that, and when the window has grown again all is as its owner left it.
#[gpui::test]
fn ac_2_the_strip_stays_where_the_open_list_has_no_room(cx: &mut TestAppContext) {
    let open = |wide: f32| ("column", wide);
    let table = [
        (list(true, Strip::Icons, None), [("nothing", 0.), ("strip", 46.), ("strip", 46.), open(212.), open(213.), open(232.)]),
        (list(true, Strip::Names, None), [("nothing", 0.), ("strip", 112.), ("strip", 112.), open(212.), open(213.), open(232.)]),
        (list(true, Strip::Hidden, Some(300)), [("nothing", 0.); 6].map(|it| it)),
        (
            list(false, Strip::Icons, None),
            [("nothing", 0.), ("strip", 46.), ("strip", 46.), ("strip", 46.), ("strip", 46.), ("strip", 46.)],
        ),
    ];
    let at_both = |(settings, expected): (Settings, [(&'static str, f32); 6])| {
        [Side::Left, Side::Right].map(|list_side| (Settings { list_side, ..settings.clone() }, expected))
    };
    for (settings, mut expected) in table.into_iter().flat_map(at_both) {
        if settings.strip == Strip::Hidden {
            expected[3..].copy_from_slice(&[open(212.), open(213.), open(300.)]);
        }
        let mut cx = cx.clone();
        let (_fake, shell, cx) = at_work_with(settings.clone(), &mut cx, |_| {});
        let widths = [559., 560., 691., 692., 693., 859.];
        for (at, width) in (0..6).chain((0..6).rev()).map(|at| (at, widths[at])) {
            cx.simulate_resize(size(px(width), px(700.)));
            let (name, wide) = expected[at];
            assert_eq!(stands(&shell, width, cx), (name, wide, wide), "{settings:?} in {width}");
            assert_eq!(there(cx, "show column"), name == "nothing");
        }
        // A window without room is not something that its owner chose.
        shell.read_with(cx, |s, _| assert_eq!(s.settings.column, settings.column));
    }
}

/// The text size of the system counts like a smaller window.
#[gpui::test]
fn ac_2_larger_text_leaves_less_room(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(864.), px(800.)));
    assert!(there(cx, "column"));
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(1.25, window, cx));
    assert!(there(cx, "strip") && !there(cx, "column"), "691.2 is too little");
    cx.simulate_resize(size(px(866.), px(800.)));
    assert!(there(cx, "column") && !there(cx, "strip"));
}

/// 3.2: small by itself it is looked at and opened as before, over the terminals. Nothing that is
/// pressed then changes what its owner chose, and its button says why it does not stay open.
#[gpui::test]
fn ac_2_without_room_the_list_opens_over_the_terminals(cx: &mut TestAppContext) {
    for column in [true, false] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_work_with(list(column, Strip::Icons, None), &mut cx, |_| {});
        cx.simulate_resize(size(px(680.), px(600.)));
        fake.run(cx);
        let sizes = [1, 2].map(|n| fake.sizes_of(n));
        point_at(cx, point(px(20.), px(400.)));
        wait(cx, 200);
        assert_eq!(place(cx, "column").unwrap().size.width, px(232.));
        assert!(there(cx, "no room column") && !there(cx, "pin column"));
        press_on(cx, "no room column");
        assert!(there(cx, "column"), "it says something and does nothing");
        point_at(cx, point(px(500.), px(400.)));
        wait(cx, 300);
        assert!(there(cx, "strip") && !there(cx, "column"));
        // The command opens it until something else is pressed, and closes it again.
        run(&shell, Command::ToggleColumn, cx);
        wait(cx, 1_000);
        assert!(there(cx, "column") && there(cx, "hide column") && !there(cx, "strip"));
        run(&shell, Command::ToggleColumn, cx);
        assert!(there(cx, "strip") && !there(cx, "column"));
        run(&shell, Command::ToggleColumn, cx);
        press_on(cx, "hide column");
        assert!(there(cx, "strip") && !there(cx, "column"));
        run(&shell, Command::ToggleColumn, cx);
        cx.simulate_mouse_down(point(px(600.), px(400.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(point(px(600.), px(400.)), MouseButton::Left, Modifiers::default());
        assert!(there(cx, "strip") && !there(cx, "column"));
        shell.read_with(cx, |s, _| assert_eq!(s.settings.column, column));
        fake.run(cx);
        assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes, "a look gave a terminal another size");
    }
}

/// AC-5: from 692 on both stand beside each other, and the line between two panes is where it is drawn.
#[gpui::test]
fn ac_5_lines_are_where_they_are_drawn_in_each_width(cx: &mut TestAppContext) {
    for width in [680., 700., 860., 1400.] {
        let mut cx = cx.clone();
        let (mut fake, _, cx) = at_work(&mut cx);
        cx.simulate_resize(size(px(width), px(700.)));
        fake.run(cx);
        let [api, tests] = [1, 2].map(|n| place(cx, &format!("header {}", id(n))).unwrap());
        let line = point((api.right() + tests.left()) / 2., px(400.));
        cx.simulate_mouse_down(line, MouseButton::Left, Modifiers::default());
        let to = line + point(px(40.), px(0.));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let held = place(cx, "held line").unwrap_or_else(|| panic!("nothing is held in {width}")).center().x;
        assert!((held - to.x).abs() < px(3.), "{held:?} for {to:?} in {width}");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        fake.run(cx);
        let now = place(cx, &format!("header {}", id(1))).unwrap().right();
        assert!((now - api.right() - px(40.)).abs() < px(3.), "{now:?} in {width}");
    }
}

/// One change of the window or of the list gives each terminal one new size.
#[gpui::test]
fn a_change_gives_each_terminal_one_size(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
    let mut before = sizes(&fake);
    let mut once = |fake: &mut Fake, cx: &mut VisualTestContext, what: &str| {
        fake.run(cx);
        wait(cx, 1_000);
        fake.run(cx);
        let now = sizes(fake);
        assert_eq!(now, before.map(|n| n + 1), "{what}");
        before = now;
    };
    for (width, what) in [(700., "still open"), (680., "the strip"), (559., "nothing"), (700., "open again")] {
        cx.simulate_resize(size(px(width), px(800.)));
        once(&mut fake, cx, what);
    }
    cx.simulate_resize(size(px(1400.), px(800.)));
    once(&mut fake, cx, "wide");
    for what in ["small", "open"] {
        run(&shell, Command::ToggleColumn, cx);
        once(&mut fake, cx, what);
    }
    // At the other side it takes as much from them.
    for words in ["Put it at the right", "Put it at the left"] {
        put_list(cx, words);
        fake.run(cx);
        wait(cx, 1_000);
        fake.run(cx);
        assert_eq!(sizes(&fake), before, "{words}");
    }
}

/// AC-5: the line over the terminals is higher where its buttons stand below its words, and that is
/// decided by the title bar, not by the window. The terminals begin where it ends.
#[gpui::test]
fn ac_5_the_terminals_begin_below_the_line_over_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update(cx, |s, _| {
        let missing = r#"[{"tools": ["antigravity"], "state": "missing"}]"#;
        s.teaching.weavr = Some(Arc::new(move |_: &[&str]| Some(missing.into())));
    });
    fake.stage(&[(1, "idle")]);
    for agent in fake.look.agents.iter_mut().flatten() {
        agent.name = "Antigravity".into();
    }
    let mut heights = Vec::new();
    for width in [1400., 860., 859., 692., 691., 600.] {
        cx.simulate_resize(size(px(width), px(700.)));
        fake.show(cx);
        let line = place(cx, "band").unwrap();
        let pane = place(cx, &format!("header {}", id(1))).unwrap();
        let corner = shell.update_in(cx, |s, window, _| s.panes_corner(window));
        assert_eq!((line.top(), line.bottom()), (px(TITLE_HEIGHT), corner.y), "{width}");
        assert!((pane.top() - corner.y).abs() <= px(2.), "{width}: {pane:?} below {line:?}");
        assert_eq!(line.left(), corner.x, "{width}");
        heights.push(f32::from(line.size.height));
    }
    let (low, high) = (heights[0], heights[2]);
    assert!(high > low);
    assert_eq!(heights, [low, low, high, high, low, high], "as the title bar has room");
}

// ---- the list at the right ----

/// Presses a row of the menu that is open, by its words.
fn choose(cx: &mut VisualTestContext, words: &str) {
    press_on(cx, &format!("cut {words}"));
}

fn put_list(cx: &mut VisualTestContext, words: &str) {
    press_on(cx, "menu of the list");
    choose(cx, words);
}

/// From the left edge of one to the right edge of the other.
fn panes(cx: &mut VisualTestContext) -> (f32, f32) {
    let [api, tests] = [1, 2].map(|n| place(cx, &format!("header {}", id(n))).unwrap());
    (api.left().into(), tests.right().into())
}

/// AC-3: from its menu, and back from the same one; it is there again after a restart.
#[gpui::test]
fn ac_3_the_list_is_put_at_the_right_from_its_menu(cx: &mut TestAppContext) {
    let first = cx.clone();
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    put_list(cx, "Put it at the right");
    let list = place(cx, "column").unwrap();
    assert_eq!((list.left(), list.right()), (px(1132.), px(1400.)));
    assert_eq!((list.top(), list.bottom()), (px(TITLE_HEIGHT), px(800.)));
    let (from, to) = panes(cx);
    assert!(from <= 2. && (to - 1132.).abs() <= 2., "{from} to {to}");
    // The title bar goes on over it, with the window's own buttons, and nothing offers what is there.
    // On a Mac the system draws these buttons, at the left.
    if !cfg!(target_os = "macos") {
        assert_eq!(place(cx, "control close-window").unwrap().right(), px(1400.));
    }
    assert!(!there(cx, "show column"));

    let kept = shell.read_with(cx, |s, _| Settings::read(&s.settings.write()));
    let mut again = first.clone();
    let (_fake, _, again) = at_work_with(kept, &mut again, |_| {});
    again.simulate_resize(size(px(1400.), px(800.)));
    assert_eq!(place(again, "column").unwrap(), list);

    put_list(cx, "Put it at the left");
    let list = place(cx, "column").unwrap();
    assert_eq!((list.left(), list.top(), list.right()), (px(0.), px(0.), px(268.)));
}

/// The list at the right in a window of 1400 by 800, open or small.
fn at_right(column: bool, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { list_side: Side::Right, ..list(column, Strip::Icons, None) };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |_| {});
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    (fake, shell, cx)
}

fn hold(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    point_at(cx, from);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for at in [from + (to - from) * 0.5, to] {
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }
}

fn let_go(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// 3.3: the row that is so has a mark, the list is made small and open there and never hidden, and
/// where this window has no room for the open one that is no choice.
#[gpui::test]
fn the_menu_of_the_list_has_what_can_be_done(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let rows = |cx: &mut VisualTestContext| {
        ["Put it at the left", "Put it at the right", "Put it at the bottom", "Make it small", "Keep it open", "Hide it"]
            .map(|words| there(cx, &format!("cut {words}")))
    };
    press_on(cx, "menu of the list");
    assert_eq!(rows(cx), [true, true, false, true, false, false]);
    // The one that is so changes nothing and says nothing.
    choose(cx, "Put it at the left");
    shell.read_with(cx, |s, _| assert!(s.settings.list_side == Side::Left && s.messages.is_empty() && s.overlay.is_none()));
    put_list(cx, "Make it small");
    assert!(there(cx, "strip") && !there(cx, "column"));
    // The other button of the mouse on its sign in the strip.
    let sign = place(cx, "strip").unwrap().origin + point(px(23.), px(20.));
    cx.simulate_mouse_down(sign, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(sign, MouseButton::Right, Modifiers::default());
    assert_eq!(rows(cx), [true, true, false, false, true, false]);
    choose(cx, "Put it at the right");
    assert_eq!(place(cx, "strip").unwrap().right(), px(1400.), "it stays small");
    shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, "List of terminals was moved: Right side of the window."));
    let sign = place(cx, "strip").unwrap().origin + point(px(23.), px(20.));
    cx.simulate_mouse_down(sign, MouseButton::Right, Modifiers::default());
    choose(cx, "Keep it open");
    assert!(there(cx, "column"));
    cx.simulate_resize(size(px(680.), px(600.)));
    let sign = place(cx, "strip").unwrap().origin + point(px(23.), px(20.));
    cx.simulate_mouse_down(sign, MouseButton::Right, Modifiers::default());
    assert_eq!(rows(cx), [true, true, false, false, false, false]);
}

/// 3.3: what the menu does is in the command list too, for the place where it is not.
#[gpui::test]
fn ac_3_the_list_is_put_elsewhere_from_the_command_list(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    for (words, side) in [("list of terminals right", Side::Right), ("list of terminals left", Side::Left)] {
        run(&shell, Command::Commands, cx);
        cx.simulate_input(words);
        press(cx, "enter");
        shell.read_with(cx, |s, _| assert_eq!(s.settings.list_side, side, "{words}"));
        let now =
            shell.read_with(cx, |s, cx| s.palette_items("put it", cx).into_iter().map(|item| item.label).collect::<Vec<_>>());
        let other = if side == Side::Left { "right" } else { "left" };
        assert_eq!(now, [format!("List of terminals: Put it at the {other}")]);
    }
}

/// AC-6: a look at the right, in time, without the keyboard and without a new size. It widens towards
/// the terminals.
#[gpui::test]
fn ac_6_the_small_list_is_looked_at_at_the_right(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_right(false, cx);
    let (sizes, before) = ([1, 2].map(|n| fake.sizes_of(n)), panes(cx));
    let (strip, far) = (point(px(1380.), px(400.)), point(px(600.), px(400.)));
    point_at(cx, strip);
    wait(cx, 160);
    assert!(there(cx, "strip") && !there(cx, "column"), "too early");
    wait(cx, 20);
    let list = place(cx, "column").unwrap();
    assert_eq!((list.left(), list.right(), list.top()), (px(1132.), px(1400.), px(TITLE_HEIGHT)));
    assert!(!there(cx, "strip"));
    // Its whole edge belongs to it, also what reaches beyond.
    point_at(cx, point(px(1129.), px(400.)));
    wait(cx, 1_000);
    assert!(there(cx, "column"));
    // The keyboard and the places of the terminals are as they were, also while its edge is pulled.
    fake.typed(1);
    cx.simulate_input("ls");
    let edge = place(cx, "column edge").unwrap().center();
    assert!((edge.x - px(1132.)).abs() <= px(4.), "{edge:?}");
    let to = point(px(1080.), px(400.));
    hold(cx, edge, to);
    assert!((place(cx, "held line").unwrap().center().x - to.x).abs() < px(3.));
    let_go(cx, to);
    let list = place(cx, "column").unwrap();
    assert_eq!((list.left(), list.right()), (px(1080.), px(1400.)));
    point_at(cx, far);
    wait(cx, 270);
    assert!(there(cx, "column"));
    wait(cx, 20);
    assert!(there(cx, "strip") && !there(cx, "column"));
    // Passing over it opens nothing, nor does the left edge where nothing is.
    for at in [strip, point(px(10.), px(400.))] {
        point_at(cx, at);
        wait(cx, if at == strip { 100 } else { 1_000 });
        point_at(cx, far);
        wait(cx, 1_000);
        assert!(!there(cx, "column"));
    }
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
    assert_eq!(([1, 2].map(|n| fake.sizes_of(n)), panes(cx)), (sizes, before));
}

/// AC-5: the edge of the list, its rows that are carried, the part of the team and its menus are where
/// they are drawn, open and small.
#[gpui::test]
fn ac_5_the_list_is_taken_where_it_is_drawn_at_the_right(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_right(true, cx);
    let edge = place(cx, "column edge").unwrap().center();
    let to = point(px(1050.), px(300.));
    hold(cx, edge, to);
    assert!((place(cx, "held line").unwrap().center().x - to.x).abs() < px(3.));
    assert_eq!(place(cx, "column").unwrap().left(), px(1132.), "only a line moves");
    let_go(cx, to);
    fake.run(cx);
    assert_eq!((place(cx, "column").unwrap().left(), fake.kept().column_width), (px(1050.), Some(350)));

    for small in [false, true] {
        if small {
            run(&shell, Command::ToggleColumn, cx);
        }
        let list = place(cx, if small { "strip" } else { "column" }).unwrap();
        let (from, to) = (place(cx, "workspace shop-web").unwrap().center(), place(cx, "workspace shop-api").unwrap().center());
        assert!(list.contains(&from));
        let to = to - point(px(0.), px(8.));
        hold(cx, from, to);
        let mark = place(cx, "drop mark").unwrap();
        assert!(mark.left() >= list.left() && mark.right() <= list.right() && mark.size.width > px(20.), "{mark:?} in {list:?}");
        // A little beside it is still at it, far away and at the other edge it is not.
        for (x, is_at) in [(list.left() - px(30.), true), (list.left() - px(50.), false), (px(5.), false)] {
            cx.simulate_mouse_move(point(x, to.y), MouseButton::Left, Modifiers::default());
            assert_eq!(there(cx, "drop mark"), is_at, "{x:?} beside {list:?}");
        }
        press(cx, "escape");
        let_go(cx, to);
    }
    // The menu of a row that the keys chose opens over the list, not at the other side.
    run(&shell, Command::ToggleColumn, cx);
    let list = place(cx, "column").unwrap();
    for key in ["menu", "shift-f10"] {
        run(&shell, Command::FocusTree, cx);
        press(cx, key);
        let menu = place(cx, "over").unwrap();
        assert!(menu.left() > list.left() && menu.top() > list.top() && menu.right() <= px(1400.), "{menu:?} for {list:?}");
        press(cx, "escape");
    }
}

/// With larger text the line and the list end where they are drawn, too: the open list, and the small
/// one while it is looked at.
#[gpui::test]
fn ac_5_the_edge_at_the_right_is_where_it_is_drawn_with_larger_text(cx: &mut TestAppContext) {
    for (scale, open) in [(1.25, true), (1.25, false), (1.5, true), (1.5, false)] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_right(open, &mut cx);
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        cx.run_until_parked();
        if !open {
            let strip = place(cx, "strip").unwrap().center();
            point_at(cx, strip);
            wait(cx, 1_000);
        }
        let edge = place(cx, "column edge").unwrap().center();
        assert!((place(cx, "column").unwrap().left() - edge.x).abs() < px(3.), "{scale} {open}");
        let to = edge - point(px(60.), px(0.));
        hold(cx, edge, to);
        assert!((place(cx, "held line").unwrap().center().x - to.x).abs() < px(3.), "{scale} {open}");
        let_go(cx, to);
        fake.run(cx);
        let list = place(cx, "column").unwrap();
        assert!(
            (list.left() - to.x).abs() < px(3.) && (px(1400.) - list.right()).abs() < px(1.),
            "{scale} {open}: {list:?} and {to:?}"
        );
    }
}

/// AC-5: the height of the team's part is reckoned from where the list begins below the title bar.
#[gpui::test]
fn ac_5_the_part_of_the_team_does_not_jump_at_the_right(cx: &mut TestAppContext) {
    let settings = Settings { list_side: Side::Right, shares_height: Some(150), ..Settings::default() };
    let (_fake, _, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        let one = |n: usize| {
            serde_json::json!({"session_id": format!("ses_t{n}"), "owner": "elif", "alias": format!("orders{n}"),
            "device": "desk", "provider": "some-tool", "state": "idle", "capabilities": ["ask"]})
        };
        fake.shared = (0..9).map(one).collect();
    });
    cx.simulate_resize(size(px(1400.), px(700.)));
    let top = |cx: &mut VisualTestContext| place(cx, "cut Team shares").unwrap().top();
    let (before, edge) = (top(cx), place(cx, "shares edge").unwrap().center());
    for by in [1., 30., -30.] {
        hold(cx, edge, edge + point(px(0.), px(by)));
        assert!((top(cx) - before - px(by)).abs() < px(2.), "{by}: {:?} after {before:?}", top(cx));
        press(cx, "escape");
        let_go(cx, edge);
    }
}

/// 3.2 at the right: opened over the terminals it leaves the title bar with the window's buttons free,
/// and its edge is pulled there too.
#[gpui::test]
fn ac_2_without_room_the_list_opens_over_the_terminals_from_the_right(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_right(true, cx);
    for (width, small) in [(680., "strip"), (520., "show column")] {
        cx.simulate_resize(size(px(width), px(600.)));
        fake.run(cx);
        let sizes = [1, 2].map(|n| fake.sizes_of(n));
        assert!(there(cx, small) && !there(cx, "column"));
        run(&shell, Command::ToggleColumn, cx);
        let list = place(cx, "column").unwrap();
        assert_eq!((list.right(), list.top(), list.bottom()), (px(width), px(TITLE_HEIGHT), px(600.)), "{width}");
        let edge = place(cx, "column edge").unwrap().center();
        let to = edge - point(px(40.), px(0.));
        hold(cx, edge, to);
        assert!((place(cx, "held line").unwrap().center().x - to.x).abs() < px(5.), "{width}");
        press(cx, "escape");
        let_go(cx, to);
        run(&shell, Command::ToggleColumn, cx);
        assert!(there(cx, small) && !there(cx, "column"));
        fake.run(cx);
        assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes);
    }
}

/// AC-14: a question of a teammate, the questions and the messages stand beside the list, whole in the
/// window, and the list is looked at over them.
#[gpui::test]
fn ac_14_what_comes_from_the_right_stands_beside_a_list_there(cx: &mut TestAppContext) {
    for column in [true, false] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_right(column, &mut cx);
        fake.log_in();
        fake.question(|_| {});
        fake.show(cx);
        for width in [1400., 1000., 760., 600.] {
            cx.simulate_resize(size(px(width), px(700.)));
            let list = place(cx, "column").or(place(cx, "strip")).unwrap();
            let card = place(cx, "over").unwrap();
            assert!(card.left() >= px(0.) && card.right() <= list.left(), "{width}: {card:?} {list:?}");
            run(&shell, Command::Questions, cx);
            let panel = place(cx, "over").unwrap();
            assert!(panel.left() >= px(0.) && panel.right() == list.left(), "{width}: {panel:?} {list:?}");
            press(cx, "escape");
        }
        if !column {
            cx.simulate_resize(size(px(1000.), px(700.)));
            run(&shell, Command::Questions, cx);
            point_at(cx, point(px(990.), px(400.)));
            wait(cx, 200);
            assert!(there(cx, "column"));
            // It lies over them: a press there is the list's.
            press_on(cx, "pin column");
            shell.read_with(cx, |s, _| assert!(s.settings.column));
        }
    }
}

/// AC-17: while the list is looked at, the terminals stand in the same place at each step, with and
/// without motion, and what is drawn first afterwards is final.
#[gpui::test]
fn ac_17_the_terminals_stand_still_while_the_list_is_looked_at(cx: &mut TestAppContext) {
    for (list_side, still) in [(Side::Left, false), (Side::Left, true), (Side::Right, false), (Side::Right, true)] {
        let mut cx = cx.clone();
        let settings = Settings { list_side, ..list(false, Strip::Icons, None) };
        let (_fake, _, cx) = at_work_with(settings, &mut cx, |_| {});
        cx.update(|_, cx| cx.set_reduce_motion(still));
        cx.simulate_resize(size(px(1400.), px(800.)));
        let before = panes(cx);
        let x = if list_side == Side::Left { 20. } else { 1380. };
        for (at, steps) in [(x, 30), (700., 40)] {
            point_at(cx, point(px(at), px(400.)));
            for step in 0..steps {
                assert_eq!(panes(cx), before, "{list_side:?} {still} {step}");
                let seen = place(cx, "column").map(|list| list.size.width);
                assert!(seen.is_none_or(|wide| wide == px(268.)), "it slides: {seen:?}");
                wait(cx, 10);
            }
            assert_eq!(there(cx, "column"), at == x);
        }
    }
}

// ---- as usual, and taken back ----

const USUAL: &str = "The sides are as usual. Tabs and panes stayed as they were.";

fn settings(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Settings {
    shell.read_with(cx, |s, _| s.settings.clone())
}

fn can_undo(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    let command = shell.read_with(cx, |s, _| s.possible(Command::TakeBack));
    assert!(command || !there(cx, "button Undo"), "a button that does nothing");
    command
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// AC-11: without a design the list is open at the left, as wide as at first. Tabs, panes and every
/// other choice stay. "Undo" brings all of it back.
#[gpui::test]
fn ac_11_as_usual_without_a_design_and_back(cx: &mut TestAppContext) {
    for (column, way) in [(true, "menu"), (false, "command")] {
        let mut cx = cx.clone();
        let chosen = Settings {
            list_side: Side::Right,
            column,
            strip: Strip::Names,
            column_width: Some(311),
            shares_height: Some(130),
            text_size: 15,
            ..Settings::default()
        };
        let (mut fake, shell, cx) = at_work_with(chosen, &mut cx, |_| {});
        cx.simulate_resize(size(px(1400.), px(800.)));
        let (before, layout, saved) = (settings(&shell, cx), fake.layout(API).clone(), saves(&mut fake, cx));
        if way == "menu" {
            press_on(cx, "menu of the list");
            choose(cx, "Put the sides back as usual");
        } else {
            run(&shell, Command::UsualPlaces, cx);
        }
        let usual = Settings { list_side: Side::Left, column: true, column_width: None, ..before.clone() };
        assert_eq!(settings(&shell, cx), usual, "{way}");
        assert_eq!(place(cx, "column").map(|list| (list.left(), list.size.width)), Some((px(0.), px(268.))));
        assert_eq!(told(&shell, cx), [USUAL]);
        press_on(cx, "button Undo");
        assert_eq!(settings(&shell, cx), before, "{way}");
        assert_eq!(fake.kept(), before, "the file");
        assert!(told(&shell, cx).is_empty() && !can_undo(&shell, cx));
        assert_eq!(saves(&mut fake, cx), saved, "{way}");
        assert_eq!(fake.layout(API), &layout, "{way}");
    }
}

fn saves(fake: &mut Fake, cx: &mut VisualTestContext) -> usize {
    fake.run(cx);
    fake.count(|request| matches!(request, Request::SaveLayout { .. }))
}

/// Where everything is as usual already it says so, and there is nothing to take back.
#[gpui::test]
fn as_usual_twice_offers_nothing_more(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    run(&shell, Command::UsualPlaces, cx);
    assert_eq!(told(&shell, cx), [USUAL]);
    assert!(!can_undo(&shell, cx));
}

/// 3.3: a move is taken back by its button or by the command, which stays when the line is gone,
/// until something of what it changed is changed again.
#[gpui::test]
fn a_move_of_the_list_is_taken_back_until_it_is_changed(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let side = |cx: &mut VisualTestContext| settings(&shell, cx).list_side;
    put_list(cx, "Put it at the right");
    press_on(cx, "button Undo");
    assert!(side(cx) == Side::Left && !can_undo(&shell, cx));

    put_list(cx, "Put it at the right");
    wait(cx, 9_000);
    assert!(told(&shell, cx).is_empty());
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.text_size = 16));
    run(&shell, Command::TakeBack, cx);
    assert_eq!((side(cx), settings(&shell, cx).text_size), (Side::Left, 16), "what it did not change stays");

    put_list(cx, "Put it at the right");
    run(&shell, Command::ToggleColumn, cx);
    assert!(!can_undo(&shell, cx) && told(&shell, cx).is_empty());
    run(&shell, Command::TakeBack, cx);
    assert_eq!(side(cx), Side::Right);
}

/// Whichever came last goes back first: tabs, panes and parts in one row.
#[gpui::test]
fn what_came_last_is_taken_back_first(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let tabs = |fake: &mut Fake, cx: &mut VisualTestContext| {
        fake.run(cx);
        fake.layout(API).tabs.len()
    };
    let side = |cx: &mut VisualTestContext| settings(&shell, cx).list_side;
    let first = tabs(&mut fake, cx);
    run(&shell, Command::OwnTab, cx);
    assert_eq!(tabs(&mut fake, cx), first + 1);
    put_list(cx, "Put it at the right");
    assert_eq!(told(&shell, cx).len(), 2, "each has its own button");
    run(&shell, Command::TakeBack, cx);
    assert_eq!((side(cx), tabs(&mut fake, cx)), (Side::Left, first + 1));
    run(&shell, Command::TakeBack, cx);
    assert_eq!(tabs(&mut fake, cx), first);

    // The other way round, and the older one by its own button.
    put_list(cx, "Put it at the right");
    run(&shell, Command::OwnTab, cx);
    shell.update_in(cx, |s, window, cx| {
        let offer = s.messages[1].offer.clone().unwrap();
        s.take_offer(offer, window, cx);
    });
    assert_eq!((side(cx), tabs(&mut fake, cx)), (Side::Left, first + 1));
    run(&shell, Command::TakeBack, cx);
    assert_eq!(tabs(&mut fake, cx), first);
    assert!(!can_undo(&shell, cx));

    // Closing does not end the move of a part, and is taken back before it.
    put_list(cx, "Put it at the right");
    run(&shell, Command::ClosePane, cx);
    fake.run(cx);
    run(&shell, Command::TakeBack, cx);
    assert_eq!(side(cx), Side::Right);
    run(&shell, Command::TakeBack, cx);
    assert_eq!(side(cx), Side::Left);
}

/// The sides do not belong to a workspace.
#[gpui::test]
fn without_a_workspace_it_is_the_same(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = window(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    assert!(shell.read_with(cx, |s, _| s.open.is_none()));
    let side = |cx: &mut VisualTestContext| settings(&shell, cx).list_side;
    put_list(cx, "Put it at the right");
    run(&shell, Command::UsualPlaces, cx);
    assert_eq!(side(cx), Side::Left);
    run(&shell, Command::TakeBack, cx);
    assert_eq!(side(cx), Side::Right);
    press(cx, "f1");
    cx.simulate_input("sides as usual");
    press(cx, "enter");
    assert_eq!(side(cx), Side::Left);
}
