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

/// What is seen of the list, how wide, and where the terminals begin.
fn stands(shell: &Entity<Shell>, width: f32, cx: &mut VisualTestContext) -> (&'static str, f32, f32) {
    let seen = ["column", "strip"].into_iter().find_map(|name| Some((name, place(cx, name)?)));
    let (name, wide) = seen.map_or(("nothing", 0.), |(name, place)| {
        assert_eq!((place.left(), place.top()), (px(0.), px(0.)), "{name}");
        (name, f32::from(place.size.width))
    });
    // api and tests are side by side: from the left edge of one to the right edge of the other.
    let [left, right] = [1, 2].map(|n| place(cx, &format!("header {}", id(n))));
    let from = left.unwrap().left();
    if let Some(right) = right {
        assert!((right.right() - px(width)).abs() < px(2.), "{right:?} in {width}");
    }
    let corner = shell.update_in(cx, |s, window, _| s.panes_corner(window));
    assert_eq!(corner.y, px(TITLE_HEIGHT));
    assert!((corner.x - from).abs() < px(2.), "{corner:?} and {from:?}");
    (name, wide, f32::from(corner.x))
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
    for (settings, mut expected) in table {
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
