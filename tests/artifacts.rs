//! `session-19`: what the agents published, and what its person decides about the copies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::settings::Settings;
use weavr_client::{ArtifactSettings, ArtifactView, Request};

fn item(id: &str, title: &str, file: Option<PathBuf>, page: Option<PathBuf>) -> ArtifactView {
    ArtifactView {
        id: id.into(),
        title: title.into(),
        tool: "claude-code".into(),
        name: "Claude Code".into(),
        alias: "satış".into(),
        at_ms: now_ms(),
        url: Some("https://example.test/a".into()),
        file,
        page,
        bytes: 2_000,
        pinned: false,
    }
}

fn with(on: Option<bool>, items: Vec<ArtifactView>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.artifacts = (ArtifactSettings { on, ..ArtifactSettings::default() }, items);
    });
    cx.simulate_resize(size(px(1400.), px(1100.)));
    fake.show(cx);
    (fake, shell, cx)
}

fn open(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Artifacts, window, cx));
    fake.run(cx);
    read_it(cx);
}

fn sees(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn press(what: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    read_it(cx);
}

fn kept(fake: &Fake) -> ArtifactSettings {
    fake.artifacts.0.clone()
}

/// S-1: nobody is asked before there is something, and then once.
#[gpui::test]
fn it_asks_once_when_the_first_one_is_there(cx: &mut TestAppContext) {
    let (fake, _, _) = with(None, vec![], &mut cx.clone());
    assert!(!fake.kept().artifacts_told);
    let (mut fake, shell, cx) = with(None, vec![item("a", "Satış raporu", None, None)], cx);
    assert!(fake.kept().artifacts_told);
    press("button Show", &mut fake, cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Artifacts)))));
    assert!(sees(cx, "artifact Satış raporu"));
    press("button Keep copies", &mut fake, cx);
    assert_eq!(kept(&fake).on, Some(true));
    assert!(!sees(cx, "button Keep copies"), "it was answered");
}

/// D-1, D-3: pins, one, all, and the question when it is turned off.
#[gpui::test]
fn its_person_pins_deletes_and_turns_it_off(cx: &mut TestAppContext) {
    let file = Some(PathBuf::from("/copies/a/a.bin"));
    let items = vec![item("a", "Bir", file.clone(), None), item("b", "İki", file, None)];
    let (mut fake, shell, cx) = with(Some(true), items, cx);
    open(&mut fake, &shell, cx);
    press("button Pin", &mut fake, cx);
    assert_eq!(fake.artifacts.1.iter().filter(|i| i.pinned).count(), 1);
    press("button Unpin", &mut fake, cx);
    assert_eq!(fake.artifacts.1.iter().filter(|i| i.pinned).count(), 0);

    press("switch Keep copies of artifacts", &mut fake, cx);
    assert_eq!((kept(&fake).on, fake.artifacts.1.len()), (Some(false), 2), "nothing is deleted");
    press("button Leave them", &mut fake, cx);
    assert!(!sees(cx, "button Leave them"));
    assert_eq!(fake.artifacts.1.len(), 2);

    press("button Delete all", &mut fake, cx);
    assert_eq!(fake.artifacts.1.len(), 2, "first it asks");
    press("button Cancel", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ArtifactDelete { .. })), 0);
}

#[gpui::test]
fn how_long_how_much_and_from_whom_are_decided(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some(true), vec![], cx);
    open(&mut fake, &shell, cx);
    press("choice 90 days", &mut fake, cx);
    press("choice No limit", &mut fake, cx);
    press("switch From Claude Code", &mut fake, cx);
    let wanted = ArtifactSettings { on: Some(true), days: Some(90), most_mb: None, off: vec!["claude-code".into()] };
    assert_eq!(kept(&fake), wanted);
    press("switch From Claude Code", &mut fake, cx);
    assert!(kept(&fake).off.is_empty());
}

/// L-1: text is read here; what could be started is not offered.
#[gpui::test]
fn a_document_is_read_in_the_window(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("weavr-app-artifacts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str| {
        let file = dir.join(name);
        std::fs::write(&file, "# Özet\n\nSatış **arttı**.").unwrap();
        Some(file)
    };
    let (mut fake, shell, cx) = with(Some(true), vec![item("a", "Özet", write("özet.md"), None)], cx);
    open(&mut fake, &shell, cx);
    press("button Show", &mut fake, cx);
    assert!(sees(cx, "button Back to the list") && !sees(cx, "artifact Özet"));
    press("button Back to the list", &mut fake, cx);
    assert!(sees(cx, "artifact Özet"));
    fake.artifacts.1 = vec![item("b", "Araç", write("araç.exe"), None), item("c", "Sayfa", write("s.html"), write("v.html"))];
    open(&mut fake, &shell, cx);
    assert!(!sees(cx, "button Show") && sees(cx, "button Open copy"));
    std::fs::remove_dir_all(dir).unwrap();
}
