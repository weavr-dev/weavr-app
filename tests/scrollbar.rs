//! The bar at the right of a terminal: the mouse goes through the history with it, and the program
//! hears nothing of that.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use gpui::{point, px, size};
use support::*;
use weavr_app::link::HISTORY;
use weavr_app::ui::shell::Shell;
use weavr_app_model::rail::LEAST_THUMB;
use weavr_types::SessionId;

/// Output that has been drawn.
fn print(fake: &Fake, n: u8, text: &str, cx: &mut VisualTestContext) {
    piece(fake, n, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
}

fn lines(count: usize) -> String {
    "one more line\r\n".repeat(count)
}

/// api and tests side by side; api has gone on for a while.
fn with_history(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    print(&fake, 1, &lines(300), cx);
    (fake, shell, cx)
}

fn thumb(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).thumb())
}

/// How far up the view is, and how long the history.
fn up(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (usize, usize) {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| {
        let view = s.views[&id(n)].0.read(cx);
        (view.scrolled(), view.screen().screen().scrollback_len())
    })
}

fn has_keyboard(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.update_in(cx, |s, window, cx| s.views[&id(n)].0.read(cx).focus.is_focused(window))
}

fn go(cx: &mut VisualTestContext, at: Point<Pixels>, held: bool) {
    cx.simulate_mouse_move(at, held.then_some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
}

fn take(cx: &mut VisualTestContext, at: Point<Pixels>) {
    go(cx, at, false);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn let_go(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    take(cx, at);
    let_go(cx, at);
}

/// Where the rail is: what the thumb goes along.
fn rail(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Pixels, Pixels) {
    let (rows, _) = shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).screen().screen().size());
    let (from, cell) = shell.read_with(cx, |s, cx| s.views[&id(n)].0.read(cx).place());
    (from.y, from.y + cell.height * f32::from(rows.get()))
}

#[gpui::test]
fn it_is_there_when_something_went_by_and_not_under_a_program_that_fills_the_screen(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    print(&fake, 1, "$ ", cx);
    assert_eq!((thumb(1, &shell, cx), cx.debug_bounds("history")), (None, None), "nothing went by");
    print(&fake, 1, &lines(300), cx);
    let there = thumb(1, &shell, cx).expect("a thumb");
    let (top, bottom) = rail(1, &shell, cx);
    assert!(there.size.height >= px(LEAST_THUMB) && there.top() > top, "{there:?}");
    assert!((there.bottom() - bottom).abs() < cx.update(|_, _| px(20.)), "at the newest line: {there:?}, {bottom:?}");
    // An editor has a screen of its own, without a history.
    print(&fake, 1, "\x1b[?1049h", cx);
    assert_eq!((thumb(1, &shell, cx), cx.debug_bounds("history")), (None, None));
    print(&fake, 1, &lines(100), cx);
    assert_eq!((thumb(1, &shell, cx), cx.debug_bounds("history")), (None, None), "nor when more goes by in it");
    print(&fake, 1, "\x1b[?1049l", cx);
    assert_eq!(thumb(1, &shell, cx), Some(there));
}

/// The program would draw its whole screen again, and an agent its whole conversation.
#[gpui::test]
fn it_takes_no_column_from_the_program(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    let told = fake.sizes_of(1);
    print(&fake, 1, &lines(300), cx);
    let rests = thumb(1, &shell, cx).expect("a thumb");
    go(cx, rests.center(), false);
    let pointed = thumb(1, &shell, cx).unwrap();
    assert!(pointed.size.width > rests.size.width, "wider under the pointer: {rests:?}, {pointed:?}");
    take(cx, rests.center());
    go(cx, rests.center() - point(px(300.), px(200.)), true);
    let held = thumb(1, &shell, cx).unwrap();
    assert_eq!(held.size.width, pointed.size.width, "and as long as it is held");
    let_go(cx, rests.center() - point(px(300.), px(200.)));
    assert_eq!(thumb(1, &shell, cx).unwrap().size.width, rests.size.width);
    print(&fake, 1, "\x1b[?1049h", cx);
    fake.run(cx);
    assert_eq!(fake.sizes_of(1), told);
    // It lies beside the last column, not over it.
    let (from, cell) = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).place());
    let columns = f32::from(told.last().unwrap().0);
    assert!(from.x + cell.width * columns <= pointed.left(), "{pointed:?}");
}

#[gpui::test]
fn dragging_goes_from_the_newest_line_to_the_oldest_and_back(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    let from = thumb(1, &shell, cx).expect("a thumb").center();
    let all = up(1, &shell, cx).1;
    let (top, bottom) = rail(1, &shell, cx);
    take(cx, from);
    assert_eq!(up(1, &shell, cx).0, 0, "taking it moves nothing");
    // A hand is not steady: it also goes on beside the bar, and over the pane next to it.
    go(cx, point(from.x + px(200.), from.y - px(60.)), true);
    let some = up(1, &shell, cx).0;
    assert!(some > 0 && some < all, "{some}");
    go(cx, point(from.x - px(90.), top - px(40.)), true);
    assert_eq!(up(1, &shell, cx).0, all);
    assert_eq!(thumb(1, &shell, cx).unwrap().top(), top);
    go(cx, point(from.x, bottom + px(40.)), true);
    assert_eq!(up(1, &shell, cx).0, 0);
    go(cx, point(from.x, from.y - px(60.)), true);
    assert_eq!(up(1, &shell, cx).0, some, "the same place again");
    let_go(cx, point(from.x, from.y - px(60.)));
    go(cx, point(from.x, top), false);
    assert_eq!(up(1, &shell, cx).0, some, "it was let go");
}

/// It was let go outside the window, where nobody tells.
#[gpui::test]
fn a_pointer_without_its_button_holds_nothing(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    let from = thumb(1, &shell, cx).expect("a thumb").center();
    take(cx, from);
    go(cx, from - point(px(0.), px(100.)), true);
    let there = up(1, &shell, cx).0;
    assert!(there > 0);
    go(cx, from, false);
    go(cx, from, true);
    assert_eq!(up(1, &shell, cx).0, there);
}

#[gpui::test]
fn a_press_beside_the_thumb_goes_on_by_a_page(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    let at = thumb(1, &shell, cx).expect("a thumb");
    let (top, bottom) = rail(1, &shell, cx);
    let above = point(at.center().x, top + px(2.));
    click(cx, above);
    let page = up(1, &shell, cx).0;
    press(cx, "shift-pageup");
    assert_eq!(up(1, &shell, cx).0, 2 * page, "as far as the keys go");
    assert!(page > 10);
    click(cx, point(at.center().x, bottom - px(2.)));
    assert_eq!(up(1, &shell, cx).0, page);
}

/// Somebody reads what went by in one pane and types into another.
#[gpui::test]
fn the_keyboard_stays_where_it_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_history(cx);
    print(&fake, 2, &lines(300), cx);
    assert!(has_keyboard(1, &shell, cx));
    let there = thumb(2, &shell, cx).expect("a thumb");
    take(cx, there.center());
    go(cx, there.center() - point(px(0.), px(100.)), true);
    let_go(cx, there.center() - point(px(0.), px(100.)));
    assert!(up(2, &shell, cx).0 > 0 && up(1, &shell, cx).0 == 0);
    click(cx, point(there.center().x, there.bottom() - px(2.)));
    assert!(has_keyboard(1, &shell, cx));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!((fake.typed(1), fake.typed(2)), ("x".to_owned(), String::new()));
}

#[gpui::test]
fn the_program_hears_nothing_and_nothing_is_selected(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_history(cx);
    for wants_the_mouse in [false, true] {
        if wants_the_mouse {
            print(&fake, 1, "\x1b[?1002h\x1b[?1006h", cx);
        }
        let there = thumb(1, &shell, cx).expect("a thumb").center();
        take(cx, there);
        go(cx, there - point(px(200.), px(100.)), true);
        go(cx, there - point(px(100.), px(150.)), true);
        let_go(cx, there - point(px(100.), px(150.)));
        go(cx, there - point(px(200.), px(150.)), false);
        assert!(up(1, &shell, cx).0 > 0);
        let (top, _) = rail(1, &shell, cx);
        click(cx, point(there.x, top + px(1.)));
        cx.simulate_mouse_down(there, MouseButton::Right, Modifiers::default());
        fake.run(cx);
        assert_eq!(fake.typed(1), "", "{wants_the_mouse}");
        shell.update(cx, |s, cx| {
            assert!(s.overlay.is_none(), "no menu opens");
            let view = s.views[&id(1)].0.clone();
            assert!(!view.update(cx, |view, cx| view.copy(cx)), "nothing is selected");
            view.update(cx, |view, _| view.screen().screen_mut().set_scrollback(0));
            cx.notify();
        });
    }
}

/// An agent goes on writing while somebody holds the thumb.
#[gpui::test]
fn what_comes_does_not_move_the_thumb_in_the_hand(cx: &mut TestAppContext) {
    let (fake, shell, cx) = with_history(cx);
    let from = thumb(1, &shell, cx).expect("a thumb").center();
    take(cx, from);
    let hand = from - point(px(0.), px(150.));
    go(cx, hand, true);
    let text = |cx: &mut VisualTestContext| shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).screen().screen().contents());
    print(&fake, 1, "a line to know it by\r\n", cx);
    let (there, (was, _), seen) = (thumb(1, &shell, cx).unwrap(), up(1, &shell, cx), text(cx));
    print(&fake, 1, &lines(400), cx);
    assert_eq!(thumb(1, &shell, cx), Some(there));
    go(cx, hand + point(px(5.), px(0.)), true);
    assert_eq!((thumb(1, &shell, cx), up(1, &shell, cx).0, text(cx)), (Some(there), was + 400, seen.clone()));
    // Let go, it shows how long the history is now, and the text stays.
    let_go(cx, hand);
    assert!(thumb(1, &shell, cx).unwrap().size.height < there.size.height);
    assert_eq!(text(cx), seen);
}

/// After hours the history is full: it gets no longer, and its oldest lines fall off.
#[gpui::test]
fn a_full_history_does_not_move_the_thumb_in_the_hand_either(cx: &mut TestAppContext) {
    let (fake, shell, cx) = with_history(cx);
    print(&fake, 1, &lines(HISTORY + 100), cx);
    assert_eq!(up(1, &shell, cx).1, HISTORY);
    let from = thumb(1, &shell, cx).expect("a thumb").center();
    take(cx, from);
    let hand = from - point(px(0.), px(150.));
    go(cx, hand, true);
    let there = (thumb(1, &shell, cx), up(1, &shell, cx).0);
    let row = |cx: &mut VisualTestContext, n: usize| {
        shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).screen().screen().rows(0, 80).nth(n).unwrap())
    };
    print(&fake, 1, &(0..400).map(|n| format!("line {n}\r\n")).collect::<String>(), cx);
    go(cx, hand + point(px(5.), px(0.)), true);
    assert_eq!((thumb(1, &shell, cx), up(1, &shell, cx)), (there.0, (there.1 + 400, HISTORY)));
    assert_eq!(row(cx, 0), "one more line", "the text stays, too");
    // One step of the pointer towards the end is as many lines of this text as before.
    go(cx, hand + point(px(0.), px(1.)), true);
    let step = there.1 + 400 - up(1, &shell, cx).0;
    assert!((1..40).contains(&step), "{step}");
    go(cx, hand, true);
    assert_eq!(up(1, &shell, cx).0, there.1 + 400);
}

/// In the hand it would show a place where the view is not any more.
#[gpui::test]
fn typing_takes_it_out_of_the_hand(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    let from = thumb(1, &shell, cx).expect("a thumb").center();
    take(cx, from);
    go(cx, from - point(px(0.), px(100.)), true);
    cx.simulate_input("x");
    assert_eq!(up(1, &shell, cx).0, 0);
    go(cx, from - point(px(0.), px(120.)), true);
    assert_eq!(up(1, &shell, cx).0, 0);
}

#[gpui::test]
fn the_wheel_turns_over_it_as_beside_it(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    let at = thumb(1, &shell, cx).expect("a thumb").center();
    go(cx, at, false);
    let delta = ScrollDelta::Lines(point(0., 3.));
    cx.simulate_event(ScrollEvent { position: at, delta, ..Default::default() });
    assert_eq!(up(1, &shell, cx).0, 3);
}

/// The pointer rested on it while another tab was in front.
#[gpui::test]
fn it_is_not_wide_for_a_pointer_that_left(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work_after(cx, |f| {
        let pane = f.layouts[0].1.new_tab("one");
        f.layouts[0].1.assign(pane, SessionId::parse(&id(4)).unwrap());
        f.look.sessions.push(session(4, "one", API));
        f.layouts[0].1.active_tab = 0;
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    print(&fake, 1, &lines(300), cx);
    let rests = thumb(1, &shell, cx).expect("a thumb");
    go(cx, rests.center(), false);
    assert_ne!(thumb(1, &shell, cx), Some(rests));
    shell.update_in(cx, |s, window, cx| s.go_to_tab(1, window, cx));
    go(cx, rests.center() - point(px(300.), px(0.)), false);
    shell.update_in(cx, |s, window, cx| s.go_to_tab(0, window, cx));
    assert_eq!(thumb(1, &shell, cx), Some(rests));
}

#[gpui::test]
fn it_is_clear_of_what_lies_over_the_terminal(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    for scale in [1., 1.3] {
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        press(cx, "shift-pageup");
        press(cx, "ctrl-shift-f");
        let at = thumb(1, &shell, cx).expect("a thumb").center();
        go(cx, at, false);
        let bar = cx.debug_bounds("history").unwrap();
        for other in ["find bar", "lines up"] {
            let other = cx.debug_bounds(other).unwrap();
            assert!(other.right() <= bar.left(), "{scale}: {other:?}, {bar:?}");
        }
        press(cx, "escape");
    }
}

#[gpui::test]
fn a_screen_reader_knows_what_it_is_and_where_it_stands(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with_history(cx);
    press(cx, "shift-pageup");
    let (now, all) = up(1, &shell, cx);
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let bars: Vec<_> = tree["nodes"].as_object().unwrap().values().filter(|n| n["aria"]["role"] == "ScrollBar").collect();
    assert_eq!(bars.len(), 1, "tests has no history");
    let said = bars[0]["aria"].to_string();
    assert!(said.contains("History of api") && said.contains(&format!("{now} lines up")), "{said}");
    assert!(all > now);
}
