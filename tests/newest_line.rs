//! The way back to the newest line of a pane that was scrolled up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::shell::Shell;

fn print(fake: &Fake, n: u8, text: &str, cx: &mut VisualTestContext) {
    piece(fake, n, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
}

fn up(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).scrolled())
}

fn has_keyboard(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.update_in(cx, |s, window, cx| s.views[&id(n)].0.read(cx).focus.is_focused(window))
}

fn button(cx: &mut VisualTestContext) -> Option<Point<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds("lines up").map(|at| at.center())
}

/// api (1), which has the keyboard, and tests (2) side by side; one of them is scrolled up.
fn scrolled(n: u8, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    print(&fake, n, &"one more line\r\n".repeat(300), cx);
    shell.update(cx, |s, cx| s.views[&id(n)].0.clone().update(cx, |view, cx| view.read_back(true, cx)));
    assert!(up(n, &shell, cx) > 0 && has_keyboard(1, &shell, cx));
    fake.run(cx);
    let _ = fake.typed(n);
    (fake, shell, cx)
}

/// The program there has the mouse, and hears nothing of the press.
#[gpui::test]
fn a_press_goes_to_the_newest_line_of_that_pane_and_takes_the_keyboard_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = scrolled(2, cx);
    print(&fake, 2, "\x1b[?1003h\x1b[?1006h", cx);
    let at = button(cx).expect("a way back");
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(up(2, &shell, cx), 0);
    assert!(has_keyboard(2, &shell, cx));
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)), "its pane is the one in front");
    fake.run(cx);
    assert_eq!(fake.typed(2), "");
    assert_eq!(shell.read_with(cx, |s, cx| s.views[&id(2)].0.read(cx).selected()), None);
    assert_eq!(button(cx), None, "there is nothing to go back to");
}

/// Two quick presses would mark a word, and a drag from there some lines.
#[gpui::test]
fn it_selects_nothing(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = scrolled(1, cx);
    let at = button(cx).expect("a way back");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at - gpui::point(px(200.), px(200.)), Some(MouseButton::Left), Modifiers::default());
    let selected = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).selected());
    assert_eq!(selected(cx), None);
    cx.simulate_mouse_up(at - gpui::point(px(200.), px(200.)), MouseButton::Left, Modifiers::default());
    assert_eq!(selected(cx), None);
    assert!(up(1, &shell, cx) > 0, "let go elsewhere, it was no press");
}

/// Enter does what a press does, and is not typed into the terminal that has the keyboard then.
#[gpui::test]
fn the_keyboard_reaches_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = scrolled(1, cx);
    let pane = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.tabs[0].focus.0 as usize);
    cx.update(|window, cx| weavr_app::ui::stops::go_to(("newest", pane).into(), window, cx));
    cx.run_until_parked();
    assert!(!has_keyboard(1, &shell, cx));
    press(cx, "enter");
    assert_eq!((up(1, &shell, cx), has_keyboard(1, &shell, cx)), (0, true));
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
}

/// A search holds the view on its text; whoever asks for the newest line wants to see what comes.
#[gpui::test]
fn it_also_leaves_what_was_searched_for(cx: &mut TestAppContext) {
    let (fake, shell, cx) = scrolled(1, cx);
    press(cx, "ctrl-shift-f");
    cx.simulate_input("one more");
    shell.update(cx, |s, cx| s.views[&id(1)].0.clone().update(cx, |view, cx| view.read_back(true, cx)));
    let at = button(cx).expect("a way back");
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(up(1, &shell, cx), 0);
    print(&fake, 1, &"and more\r\n".repeat(50), cx);
    assert_eq!(up(1, &shell, cx), 0, "the newest line stays in sight");
}

#[gpui::test]
fn a_screen_reader_calls_it_by_what_it_does(cx: &mut TestAppContext) {
    for (lang, name) in
        [(weavr_app_model::text::Lang::En, "Go to the newest line"), (weavr_app_model::text::Lang::Tr, "En yeni satıra git")]
    {
        let (fake, shell, cx) = at_work_in(lang, cx);
        print(&fake, 1, &"one more line\r\n".repeat(300), cx);
        shell.update(cx, |s, cx| s.views[&id(1)].0.clone().update(cx, |view, cx| view.read_back(true, cx)));
        cx.simulate_accessibility_activation();
        for _ in 0..2 {
            shell.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values();
        let named = nodes.filter(|n| n["aria"]["role"] == "Button" && n["aria"].to_string().contains(name));
        assert_eq!(named.count(), 1, "{name}");
    }
}
