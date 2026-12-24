//! What only a Mac does: Cmd with C, V and Q, and what is kept when the app is quit.
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{ClipboardItem, TestAppContext};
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
