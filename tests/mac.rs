//! What only a Mac does: Cmd with C, V and Q, and what is kept when the app is quit.
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{ClipboardItem, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::mac;
use weavr_app_model::keymap::Command;

#[gpui::test]
fn cmd_v_pastes_where_the_keyboard_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    cx.write_to_clipboard(ClipboardItem::new_string("cargo test".into()));
    fake.typed(1);
    press(cx, "cmd-v");
    assert_eq!(fake.typed(1), "cargo test");

    // The search has it now, and nothing goes to the terminal behind it.
    shell.update_in(cx, |s, window, cx| s.run(Command::Find, window, cx));
    cx.run_until_parked();
    press(cx, "cmd-v");
    let found =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.find.as_ref().unwrap().1.read(cx).text().to_owned());
    assert_eq!((found(cx), fake.typed(1)), ("cargo test".into(), String::new()));
    press(cx, "ctrl-a");
    cx.write_to_clipboard(ClipboardItem::new_string("other".into()));
    press(cx, "cmd-c");
    assert_eq!(cx.read_from_clipboard().and_then(|i| i.text()).as_deref(), Some("cargo test"));
}

/// Cmd+Q and the Dock end the app without closing its window first.
#[gpui::test]
fn quitting_keeps_what_was_not_saved_yet_and_ends_no_terminal(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.update(|_, cx| mac::menu(cx));
    fake.log_in();
    fake.question(|q| q["way"] = serde_json::json!("yourself"));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.write_answer("req_1", window, cx));
    cx.simulate_input("In refunds");
    let file = shell.read_with(cx, |s, _| s.unsent_file.clone());
    let written = || std::fs::read_to_string(&file).unwrap_or_default().contains("In refunds");
    assert!(!written());
    shell.update(cx, |s, _| s.settings.column_width = Some(333));
    assert_ne!(fake.kept().column_width, Some(333));
    fake.asked.clear();
    (**cx).update(|cx| cx.shutdown());
    assert_eq!(fake.kept().column_width, Some(333));
    assert!(written());
    fake.run(cx);
    assert!(fake.asked.is_empty(), "{:?}", fake.asked);
}

/// The window of a test cannot be moved: what would do it fails the test.
#[gpui::test]
fn a_button_or_a_tab_does_not_move_the_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let press = |what: &'static str, cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        let at = cx.debug_bounds(what).unwrap_or_else(|| panic!("no {what}")).center();
        cx.simulate_click(at, gpui::Modifiers::default());
        cx.run_until_parked();
    };
    let column = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.settings.column);
    press("hide column", cx);
    assert!(!column(cx));
    fake.show(cx);
    press(format!("bar {}", id(2)).leak(), cx);
    assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(2)));
    press("tab 0", cx);
    // Dragged along the bar, beyond the last tab.
    let tab = cx.debug_bounds("tab 0").unwrap().center();
    let left = Some(gpui::MouseButton::Left);
    let none = gpui::Modifiers::default();
    cx.simulate_mouse_down(tab, gpui::MouseButton::Left, none);
    for x in [20., 300., 600.] {
        cx.simulate_mouse_move(tab + gpui::point(gpui::px(x), gpui::px(0.)), left, none);
    }
    cx.simulate_mouse_up(tab, gpui::MouseButton::Left, none);
    // Pressed and let go on an empty place, then a file is dragged over it.
    let empty = gpui::point(gpui::px(900.), gpui::px(40.));
    cx.simulate_click(empty, none);
    cx.simulate_mouse_move(empty, left, none);
    press("show column", cx);
    assert!(column(cx));
}

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn dragging_an_empty_place_of_the_bar_moves_the_window(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = at_work(cx);
    let (at, none) = (|x| gpui::point(gpui::px(x), gpui::px(40.)), gpui::Modifiers::default());
    cx.simulate_mouse_down(at(900.), gpui::MouseButton::Left, none);
    cx.simulate_mouse_move(at(910.), Some(gpui::MouseButton::Left), none);
}

#[gpui::test]
fn control_c_and_v_are_the_programs_and_cmd_copies(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    piece(&fake, 1, "orders\r\n");
    cx.run_until_parked();
    cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
    let (at, cell) = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).place());
    let select = |cx: &mut VisualTestContext| {
        let there = at + gpui::point(cell.width * 2.5, cell.height * 0.5);
        for click_count in [1, 2] {
            let (button, position, modifiers) = (gpui::MouseButton::Left, there, gpui::Modifiers::default());
            cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
            cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
        }
    };
    let copied = |cx: &VisualTestContext| cx.read_from_clipboard().and_then(|i| i.text()).unwrap();
    fake.typed(1);
    select(cx);
    press(cx, "ctrl-c");
    press(cx, "ctrl-v");
    assert_eq!((fake.typed(1), copied(cx)), ("\x03\x16".into(), "before".into()));
    select(cx);
    press(cx, "cmd-c");
    assert_eq!((fake.typed(1), copied(cx)), (String::new(), "orders".into()));
}
