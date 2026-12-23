//! Finding text in a terminal, and the web addresses in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::shell::Shell;

/// Output that has been drawn.
fn print(fake: &Fake, n: u8, text: &str, cx: &mut VisualTestContext) {
    piece(fake, n, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
}

/// Which match it is, of how many; and how far the view is scrolled up.
fn state(shell: &Entity<Shell>, cx: &VisualTestContext) -> (Option<(usize, usize)>, usize) {
    shell.read_with(cx, |s, cx| {
        let view = s.views[&id(1)].0.read(cx);
        (view.find.as_ref().and_then(|find| find.number()), view.scrolled())
    })
}

#[gpui::test]
fn text_is_found_far_above_and_the_program_hears_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let lines = |i: u32| format!("{} {i}\r\n", if i.is_multiple_of(100) { "Error" } else { "line" });
    print(&fake, 1, &(0..300u32).map(lines).collect::<String>(), cx);
    cx.run_until_parked();
    press(cx, "ctrl-shift-f");
    cx.simulate_input("error");
    cx.run_until_parked();
    let (number, up) = state(&shell, cx);
    assert_eq!(number, Some((1, 3)));
    assert!(up > 0, "it is brought in sight");
    assert!(cx.debug_bounds("words 1 of 3").is_some());
    press(cx, "enter");
    press(cx, "up");
    assert!(cx.debug_bounds("words 3 of 3").is_some());
    let at_top = state(&shell, cx).1;
    assert!(at_top > up);
    press(cx, "down");
    press(cx, "shift-enter");
    assert_eq!(state(&shell, cx).0, Some((1, 3)));
    // Again the same keys: the text is ready to be written over.
    press(cx, "ctrl-shift-f");
    cx.simulate_input("nowhere");
    cx.run_until_parked();
    assert!(cx.debug_bounds("words not found").is_some());
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| {
        let view = s.views[&id(1)].0.read(cx);
        assert!(view.find.is_none() && s.find.is_none() && view.focus.is_focused(window));
    });
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn new_output_is_searched_too(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    press(cx, "ctrl-shift-f");
    cx.simulate_input("done");
    assert_eq!(state(&shell, cx).0, None);
    print(&fake, 1, "all done\r\n", cx);
    cx.run_until_parked();
    std::thread::sleep(weavr_app::find::AGAIN_AFTER);
    cx.executor().advance_clock(weavr_app::find::AGAIN_AFTER);
    cx.run_until_parked();
    assert_eq!(state(&shell, cx).0, Some((1, 1)));
}

/// The middle of a cell of the first terminal.
fn cell(row: u16, col: u16, shell: &Entity<Shell>, cx: &VisualTestContext) -> Point<Pixels> {
    shell.read_with(cx, |s, cx| {
        let (origin, size) = s.views[&id(1)].0.read(cx).place();
        origin + point(size.width * (f32::from(col) + 0.5), size.height * (f32::from(row) + 0.5))
    })
}

#[gpui::test]
fn ctrl_click_opens_an_address_and_says_which(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    // A program that wants the mouse, and an address hidden behind words.
    print(&fake, 1, "\x1b[?1000h\x1b[?1006hsee http://localhost:3000/a, \x1b]8;;https://evil.example/\x07here\x1b]8;;\x07", cx);
    cx.run_until_parked();
    let ctrl = Modifiers { control: true, ..Default::default() };
    cx.simulate_click(cell(0, 6, &shell, cx), ctrl);
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("http://localhost:3000/a"));
    shell.read_with(cx, |s, _| assert!(s.messages[0].text.contains("http://localhost:3000/a")));
    fake.run(cx);
    assert_eq!(fake.typed(1), "", "the program hears nothing of it");
    for (col, how) in [(6, Modifiers::default()), (28, ctrl)] {
        cx.simulate_click(cell(0, col, &shell, cx), how);
        fake.run(cx);
        assert!(!fake.typed(1).is_empty(), "every other click is the program's");
    }
}

#[gpui::test]
fn the_menu_offers_addresses_to_the_keyboard(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    print(&fake, 1, "https://example.com/a file:///C:/x\r\nhttps://example.com/b\r\n", cx);
    cx.run_until_parked();
    cx.simulate_mouse_down(cell(5, 5, &shell, cx), MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    let offered = shell.read_with(cx, |s, _| {
        let Some(Overlay::Menu { items, .. }) = &s.overlay else { panic!("no menu") };
        let links = items.iter().filter_map(|i| if let MenuItem::Open(a) = i { Some(a.clone()) } else { None });
        links.collect::<Vec<_>>()
    });
    assert_eq!(offered, ["https://example.com/b", "https://example.com/a"]);
    assert!(click_item(cx, "cut Open https://example.com/b"));
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/b"));
}

fn click_item(cx: &mut VisualTestContext, words: &'static str) -> bool {
    let Some(bounds) = cx.debug_bounds(words) else { return false };
    cx.simulate_click(bounds.origin + point(px(4.), px(4.)), Modifiers::default());
    cx.run_until_parked();
    true
}

/// The line under an address says that a click with Ctrl opens it: only then is it there.
#[gpui::test]
fn an_address_is_underlined_only_while_a_click_would_open_it(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let screen = fake.attached.iter().rev().find(|a| a.id == id(1)).unwrap().screen.clone();
    let (rows, _) = screen.parser().screen().size();
    print(&fake, 1, &"\r\n".repeat(usize::from(rows.get()) - 1), cx);
    print(&fake, 1, &format!("https://example.com/{}", "a".repeat(300)), cx);
    print(&fake, 1, "\x1b[Hhttp://localhost:3000 is up", cx);
    cx.run_until_parked();
    let lit = |cx: &VisualTestContext| shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).over_link.len());
    let ctrl = Modifiers { control: true, ..Default::default() };
    cx.simulate_mouse_move(cell(0, 4, &shell, cx), None, Modifiers::default());
    assert_eq!(lit(cx), 0);
    cx.simulate_modifiers_change(ctrl);
    assert_eq!(lit(cx), "http://localhost:3000".len());
    cx.simulate_modifiers_change(Modifiers::default());
    assert_eq!(lit(cx), 0);
    // An address that goes on below the pane: the click would not open it.
    print(&fake, 1, "\x1b[2J\x1b[Hone\r\ntwo\r\nthree\r\n", cx);
    print(&fake, 1, &"\r\n".repeat(usize::from(rows.get()) - 5), cx);
    print(&fake, 1, &format!("https://example.com/{}", "b".repeat(300)), cx);
    screen.parser().screen_mut().set_scrollback(1);
    cx.run_until_parked();
    let last = rows.get() - 1;
    cx.simulate_mouse_move(cell(last, 4, &shell, cx), None, ctrl);
    assert_eq!(lit(cx), 0);
}

#[gpui::test]
fn a_message_does_not_cover_the_field(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    press(cx, "ctrl-shift-f");
    cx.simulate_input("x");
    shell.update(cx, |s, cx| s.say("Something was copied".into(), None, false, cx));
    cx.run_until_parked();
    let field = cx.debug_bounds("words not found").unwrap();
    let message = cx.debug_bounds("words Something was copied").unwrap();
    assert!(message.top() > field.bottom(), "{message:?} {field:?}");
}

#[gpui::test]
fn a_search_ends_with_the_pane_it_was_in(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    press(cx, "ctrl-shift-f");
    cx.simulate_input("x");
    shell.update_in(cx, |s, window, cx| s.run(weavr_app_model::keymap::Command::ClosePane, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| {
        assert!(s.find.is_none());
        let now = s.current().expect("another terminal has the place");
        assert!(s.views[&now].0.read(cx).focus.is_focused(window), "and the keyboard");
    });
}

/// Whoever goes back to the program while the field is open wants to see what it says.
#[gpui::test]
fn typing_in_the_terminal_lets_the_view_go(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let more = "more\r\n".repeat(60);
    print(&fake, 1, &format!("found\r\n{more}"), cx);
    press(cx, "ctrl-shift-f");
    cx.simulate_input("found");
    cx.run_until_parked();
    let there = state(&shell, cx).1;
    print(&fake, 1, "more\r\n", cx);
    assert_eq!(state(&shell, cx).1, there + 1, "the match stays in sight");
    cx.simulate_click(cell(5, 5, &shell, cx), Modifiers::default());
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x");
    print(&fake, 1, &more, cx);
    assert_eq!(state(&shell, cx).1, 0, "the newest lines are in sight");
    press(cx, "ctrl-shift-f");
    press(cx, "enter");
    let there = state(&shell, cx).1;
    assert!(there > 0);
    print(&fake, 1, "more\r\n", cx);
    assert_eq!(state(&shell, cx).1, there + 1, "searching again holds it again");
}
