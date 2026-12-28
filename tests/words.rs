//! The command list knows the words people use, as the terminal interface does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::TestAppContext;
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::palette::Act;
use weavr_app_model::keymap::Command;
use weavr_app_model::text::Lang;

fn everyday() -> Vec<(Lang, &'static str, Act)> {
    let run = Act::Run;
    let mut out = Vec::new();
    let en = [
        ("zoom", run(Command::Alone)),
        ("update", Act::Page(Page::Updates)),
        ("colour", Act::Page(Page::Look)),
        ("theme", Act::Page(Page::Mods)),
        ("language", Act::Page(Page::Look)),
        ("font", run(Command::LargerText)),
        ("help", Act::Page(Page::Keyboard)),
        ("history", run(Command::Find)),
        ("quit", Act::Leave),
        ("kill", run(Command::EndProgram)),
        ("invite", Act::Page(Page::Team)),
        ("phone", Act::Page(Page::Remote)),
        ("phone notifications", Act::Page(Page::Remote)),
        ("tell my phones", Act::Page(Page::Remote)),
        ("push", Act::Page(Page::Remote)),
        ("notifications", Act::Page(Page::Alerts)),
        ("folder", run(Command::OpenProject)),
        ("open a workspace", run(Command::OpenProject)),
        ("project", run(Command::OpenProject)),
    ];
    let tr = [
        ("tema", Act::Page(Page::Mods)),
        ("güncelle", Act::Page(Page::Updates)),
        ("yardim", Act::Page(Page::Keyboard)),
        ("büyüt", run(Command::LargerText)),
        ("öldür", run(Command::EndProgram)),
        ("çıkış", Act::Leave),
        ("çalışma alanı", run(Command::OpenProject)),
        ("calisma alani ac", run(Command::OpenProject)),
        ("workspace", run(Command::OpenProject)),
        ("proje", run(Command::OpenProject)),
        ("telefona bildirim", Act::Page(Page::Remote)),
        ("telefonlarıma haber", Act::Page(Page::Remote)),
        ("bildirim", Act::Page(Page::Alerts)),
        ("quit", Act::Leave),
    ];
    out.extend(en.into_iter().map(|(word, act)| (Lang::En, word, act)));
    out.extend(tr.into_iter().map(|(word, act)| (Lang::Tr, word, act)));
    out
}

/// Themes have a page of their own; whoever only wants it dark still finds that.
#[gpui::test]
fn light_and_dark_are_found_as_a_theme_too(cx: &mut TestAppContext) {
    for (lang, word) in [(Lang::En, "theme"), (Lang::Tr, "tema")] {
        let (_, shell, cx) = at_work_in(lang, cx);
        let items = shell.read_with(cx, |s, cx| s.palette_items(word, cx).iter().map(|i| i.act.clone()).collect::<Vec<_>>());
        assert!(items.iter().take(3).any(|act| *act == Act::Page(Page::Look)), "{items:?}");
    }
}

#[gpui::test]
fn everyday_words_are_known(cx: &mut TestAppContext) {
    let mut wrong = Vec::new();
    for lang in [Lang::En, Lang::Tr] {
        let (_, shell, cx) = at_work_in(lang, cx);
        for (_, word, act) in everyday().into_iter().filter(|(of, _, _)| *of == lang) {
            let first = shell.read_with(cx, |s, cx| s.palette_items(word, cx).first().map(|i| i.act.clone()));
            if first.as_ref() != Some(&act) {
                wrong.push(format!("{lang:?} {word}: {first:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[gpui::test]
fn a_page_of_the_settings_opens_from_the_list(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("help");
    press(cx, "enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Keyboard)))));
}

/// Its words are kept, and the terminals are the service's: only the window goes.
#[gpui::test]
fn the_window_can_be_left_from_the_list(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("quit");
    let handle = cx.windows()[0];
    cx.cx.dispatch_keystroke(handle, gpui::Keystroke::parse("enter").unwrap());
    cx.cx.run_until_parked();
    assert!(cx.cx.windows().is_empty());
    assert_eq!(fake.count(|r| matches!(r, weavr_client::Request::Terminate { .. })), 0);
}
