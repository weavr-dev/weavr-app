//! What only a Mac does: the keys with Cmd and Option, and what is kept when the app is quit.
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{ClipboardItem, Entity, KeyDownEvent, Keystroke, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::mac;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::{Settings, Strip};
use weavr_client::Request;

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
    // That somebody was here a moment ago starts and ends nothing.
    fake.asked.retain(|r| !matches!(r, Request::PersonHere));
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
    // Small, it leaves a strip below the window's own buttons.
    press("hide column", cx);
    assert!(!column(cx) && cx.debug_bounds("strip").is_some() && cx.debug_bounds("show column").is_none());
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    // Hidden, its signs stand in the bar.
    shell.update(cx, |s, _| s.settings.strip = Strip::Hidden);
    press("hide column", cx);
    assert!(!column(cx) && cx.debug_bounds("strip").is_none());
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

fn searched(shell: &Entity<Shell>, cx: &VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.find.as_ref().unwrap().1.read(cx).text().to_owned())
}

fn tabs(shell: &Entity<Shell>, cx: &VisualTestContext) -> usize {
    shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.tabs.len())
}

#[gpui::test]
fn cmd_with_t_f_and_comma_open_what_they_open_on_a_mac(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let before = tabs(&shell, cx);
    press(cx, "cmd-t");
    fake.run(cx);
    assert_eq!(tabs(&shell, cx), before + 1);
    // Still held: one tab for each press.
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("cmd-t").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    fake.run(cx);
    assert_eq!(tabs(&shell, cx), before + 1);
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    press(cx, "cmd-f");
    assert!(shell.read_with(cx, |s, _| s.find.is_some()));
    press(cx, "cmd-,");
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(_)))));
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
}

/// They reach no program in a terminal, unlike the same letters with Ctrl.
#[gpui::test]
fn cmd_with_b_d_n_o_p_and_a_digit(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    fake.run(cx);
    fake.typed(1);
    let column = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.settings.column);
    let before = column(cx);
    press(cx, "cmd-b");
    assert_eq!(column(cx), !before);
    press(cx, "cmd-b");
    assert_eq!(column(cx), before);
    press(cx, "cmd-t");
    fake.run(cx);
    let front = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.active_tab);
    assert_ne!(front(cx), 0);
    press(cx, "cmd-1");
    assert_eq!(front(cx), 0);
    type Is = fn(&Overlay) -> bool;
    let opens: [(&str, Is); 3] = [
        ("cmd-n", |o| matches!(o, Overlay::New(_))),
        ("cmd-o", |o| matches!(o, Overlay::Dialog(_))),
        ("cmd-p", |o| matches!(o, Overlay::Palette(_))),
    ];
    for (keys, is) in opens {
        press(cx, keys);
        assert!(shell.read_with(cx, |s, _| s.overlay.as_ref().is_some_and(is)), "{keys}");
        press(cx, "escape");
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none()), "{keys}");
    }
    let panes = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| {
            let layout = &s.open.as_ref().unwrap().layout;
            weavr_app_model::panes::panes(&layout.tabs[layout.active_tab]).len()
        })
    };
    let before = panes(cx);
    press(cx, "cmd-d");
    fake.run(cx);
    assert_eq!(panes(cx), before + 1);
    assert_eq!(fake.typed(1), "");
}

/// The page that names these keys stays open.
#[gpui::test]
fn cmd_with_plus_and_minus_changes_the_size_of_the_text(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    let size = |cx: &VisualTestContext| shell.read_with(cx, |s, _| s.settings.text_size);
    let usual = size(cx);
    press(cx, "cmd-,");
    press(cx, "cmd-+");
    assert_eq!(size(cx), usual + 1);
    press(cx, "cmd-=");
    assert_eq!(size(cx), usual + 2);
    press(cx, "cmd--");
    assert_eq!(size(cx), usual + 1);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(_)))));
}

#[gpui::test]
fn cmd_w_closes_a_tab_as_its_button_does_and_never_the_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { ask_before_closing: false, ..Settings::default() }, cx, |_| {});
    let all = tabs(&shell, cx);
    // What lies over the terminals goes first.
    press(cx, "cmd-,");
    press(cx, "cmd-w");
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
    assert_eq!(tabs(&shell, cx), all);
    // Something goes on in it: the question comes first.
    fake.going = Some(vec![(1, "Claude Code", None)]);
    press(cx, "cmd-w");
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Close(_)))));
    assert_eq!(tabs(&shell, cx), all);
    press(cx, "escape");
    fake.going = Some(Vec::new());
    for left in (0..all).rev() {
        press(cx, "cmd-w");
        fake.run(cx);
        assert_eq!(tabs(&shell, cx), left);
        assert!(shell.read_with(cx, |s, _| s.can_take_back()), "it can be undone, also the last one");
    }
    press(cx, "cmd-w");
    fake.run(cx);
    assert_eq!((tabs(&shell, cx), cx.windows().len()), (0, 1));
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

#[gpui::test]
fn a_line_of_text_knows_the_keys_of_a_mac(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    press(cx, "cmd-f");
    for (keys, expected) in [
        ("cmd-left", "|one two three"),
        ("alt-left", "one two |three"),
        ("alt-left alt-left", "one |two three"),
        ("cmd-left alt-right", "one| two three"),
        ("cmd-left cmd-right", "one two three|"),
        // With Shift what lies between is chosen, and typed over.
        ("alt-shift-left", "one two |"),
        ("cmd-shift-left", "|"),
        ("cmd-left cmd-shift-right", "|"),
        ("cmd-a", "|"),
    ] {
        press(cx, "cmd-a");
        cx.simulate_input("one two three");
        cx.simulate_keystrokes(keys);
        cx.simulate_input("|");
        assert_eq!(searched(&shell, cx), expected, "{keys}");
    }
    press(cx, "cmd-a");
    press(cx, "cmd-x");
    assert_eq!(searched(&shell, cx), "");
    press(cx, "cmd-v");
    assert_eq!(searched(&shell, cx), "|");
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
}

/// With Ctrl it is the right button there.
#[gpui::test]
fn the_window_names_the_keys_of_a_mac(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    press(cx, "cmd-,");
    let words = |cx: &mut VisualTestContext, words: &str| cx.debug_bounds(format!("words {words}").leak()).is_some();
    cx.run_until_parked();
    assert!(words(cx, "Cmd+plus and Cmd+minus do the same."));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Keyboard, window, cx));
    cx.run_until_parked();
    assert!(words(cx, "Cmd+click opens a web address in a terminal. The terminal's menu offers it too."));
    assert!(words(cx, "Close the tab"), "a key of its own only here");
}

/// A name typed in its place is not a window over the terminals: it is kept, as with every command.
#[gpui::test]
fn cmd_w_keeps_a_name_that_was_being_typed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        let spot = s.spot_of_tab(0).unwrap();
        s.rename_tab_here(spot, window, cx);
    });
    cx.run_until_parked();
    press(cx, "cmd-a");
    cx.simulate_input("payments");
    let named = |fake: &Fake| fake.layouts.iter().any(|(_, l)| l.tabs.iter().any(|t| t.title.as_deref() == Some("payments")));
    fake.going = Some(vec![(1, "Claude Code", None)]);
    press(cx, "cmd-w");
    fake.run(cx);
    assert!(named(&fake));
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Close(_)))), "and the tab closes as usual");
}
