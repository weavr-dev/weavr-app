//! `session-18`: pictures and keys that are pasted for an agent or for people.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;

use gpui::{ClipboardItem, Entity, Image, ImageFormat, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_client::Request;
use weavr_types::ChatPiece;

/// Made here, so that no file has one.
fn key() -> String {
    format!("gh{}{}", "p_", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8")
}

fn picture() -> Image {
    // One pixel.
    let png = include_bytes!("../assets/agents/codex-dark.png");
    Image::from_bytes(ImageFormat::Png, png.to_vec())
}

/// An agent in the first terminal, a shell in the second.
fn with(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { chat_view: true, ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.stage(&[(1, "idle")]);
        let agents = fake.look.agents.as_mut().unwrap();
        (agents[0].agent, agents[0].name) = ("claude-code".into(), "Claude Code".into());
    });
    cx.simulate_resize(size(px(1400.), px(850.)));
    fake.show(cx);
    piece(&fake, 1, "\x1b[?2004h");
    fake.show(cx);
    fake.typed(1);
    fake.typed(2);
    (fake, shell, cx)
}

fn paste(shell: &Entity<Shell>, at: u8, item: ClipboardItem, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.choose(&id(at), window, cx));
    cx.write_to_clipboard(item);
    press(cx, "ctrl-shift-v");
    cx.run_until_parked();
}

fn words(text: &str) -> ClipboardItem {
    ClipboardItem::new_string(text.into())
}

fn sees(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn given(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    let settings = shell.read_with(cx, |s, _| s.settings_file.clone());
    let folder = settings.with_file_name(format!("{}-given", settings.file_stem().unwrap().to_string_lossy()));
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect()
}

#[gpui::test]
fn a_key_for_an_agent_goes_into_a_file_or_stays_as_its_person_says(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(cx);
    let text = format!("Şununla bağlan: {}", key());
    paste(&shell, 1, words(&text), cx);
    assert!(sees(cx, "words This text has a key or a password"));
    assert_eq!(fake.typed(1), "", "nothing before its person chose");
    assert!(click_seen(cx, "Give it as a file"));
    let sent = fake.typed(1);
    assert!(sent.contains("Şununla bağlan: (in the file ") && !sent.contains(&key()), "{sent}");
    let files = given(&shell, cx);
    assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), key());

    paste(&shell, 1, words(&text), cx);
    assert!(click_seen(cx, "Paste as it is"));
    assert!(fake.typed(1).contains(&key()));
    assert_eq!(given(&shell, cx).len(), 1);

    paste(&shell, 1, words(&text), cx);
    read_it(cx);
    press(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()) && fake.typed(1).is_empty(), "cancel has the keyboard");
}

#[gpui::test]
fn a_shell_gets_a_key_without_a_question_and_no_picture(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(cx);
    paste(&shell, 2, words(&key()), cx);
    assert_eq!(fake.typed(2), key());
    paste(&shell, 2, ClipboardItem::new_image(&picture()), cx);
    assert_eq!(fake.typed(2), "");
    assert!(sees(cx, "words The clipboard has a picture. Only an agent can take it, and none runs in this terminal."));
    assert!(given(&shell, cx).is_empty());
}

#[gpui::test]
fn an_agent_gets_a_picture_as_a_file_and_its_terminal_shows_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(cx);
    assert!(!sees(cx, &format!("pictures {}", id(1))));
    paste(&shell, 1, ClipboardItem::new_image(&picture()), cx);
    let files = given(&shell, cx);
    assert_eq!(std::fs::read(&files[0]).unwrap(), picture().bytes);
    assert_eq!(fake.typed(1), format!("\x1b[200~{}\x1b[201~", files[0].display()));
    let sign = cx.debug_bounds(format!("pictures {}", id(1)).leak()).expect("in the head");
    cx.simulate_click(sign.center(), Modifiers::default());
    let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(sees(cx, &format!("picture {name}")));
}

fn settle(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        fake.run(cx);
        cx.executor().advance_clock(std::time::Duration::from_millis(100));
    }
    fake.run(cx);
}

#[gpui::test]
fn a_chat_shows_a_picture_before_and_after_it_was_sent(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(cx);
    fake.chats.insert("next".into(), said(5, &[]));
    shell.update_in(cx, |s, window, cx| s.turn_view(&id(1), true, window, cx));
    settle(&mut fake, cx);
    let now = shell.read_with(cx, |s, _| s.current().unwrap());
    let field = shell.read_with(cx, |s, _| s.chat_field(&now)).unwrap();
    let focus = field.read_with(cx, |field, _| field.focus.clone());
    shell.update_in(cx, |_, window, cx| window.focus(&focus, cx));
    for _ in 0..2 {
        cx.write_to_clipboard(ClipboardItem::new_image(&picture()));
        press(cx, "ctrl-v");
    }
    assert!(sees(cx, "waits 0") && sees(cx, "waits 1"));
    shell.update(cx, |s, _| s.pictures.get_mut(&now).unwrap().truncate(1));
    press(cx, "enter");
    settle(&mut fake, cx);
    let text = fake.asked.iter().find_map(|r| match r {
        Request::ChatSay { text, .. } => Some(text.clone()),
        _ => None,
    });
    let text = text.expect("a picture alone is a message");
    assert!(given(&shell, cx).iter().any(|file| file.display().to_string() == text), "{text}");
    assert!(!sees(cx, "waits 0"));
    let view = fake.chats.get_mut(&now).unwrap();
    view.revision += 1;
    view.items = said(1, &[ChatPiece::Said { text: format!("Bu ne?\n{text}") }]).items;
    settle(&mut fake, cx);
    let name = PathBuf::from(&text).file_name().unwrap().to_string_lossy().into_owned();
    assert!(sees(cx, "words Bu ne?") && sees(cx, &format!("said picture {name}")));

    // A key is asked about here, too.
    shell.update_in(cx, |_, window, cx| window.focus(&focus, cx));
    cx.write_to_clipboard(words(&key()));
    press(cx, "ctrl-v");
    assert!(sees(cx, "words This text has a key or a password"));
    assert!(click_seen(cx, "Give it as a file"));
    assert!(field.read_with(cx, |field, _| field.text().starts_with("(in the file ")));
}

#[gpui::test]
fn people_get_no_key_without_a_second_look_and_no_picture(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", false, "Selam")]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.go_to_field(window, cx));
    cx.write_to_clipboard(words(&key()));
    press(cx, "ctrl-v");
    assert!(sees(cx, "words This text has a key or a password"));
    assert!(!sees(cx, "cut Give it as a file"), "people cannot read a file here");
    assert!(click_seen(cx, "Paste as it is"));
    let field = shell.update_in(cx, |s, window, cx| s.message_field("team_1", window, cx));
    assert_eq!(field.read_with(cx, |field, _| field.text().to_owned()), key());
}

/// K-4: also while the app stays open.
#[gpui::test]
fn a_key_goes_after_a_day_while_the_app_is_open(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = with(cx);
    paste(&shell, 1, words(&key()), cx);
    assert!(click_seen(cx, "Give it as a file"));
    let hours = |count: u32, cx: &mut VisualTestContext| {
        for _ in 0..count {
            cx.executor().advance_clock(std::time::Duration::from_secs(60 * 60));
            cx.run_until_parked();
        }
    };
    hours(23, cx);
    assert_eq!(given(&shell, cx).len(), 1);
    hours(3, cx);
    assert!(given(&shell, cx).is_empty());
}
