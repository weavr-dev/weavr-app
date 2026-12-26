//! Mods and designs in the window (`mods-1`), with a made-up service and mods written here.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::mods::Manifest;
use weavr_app_model::theme::DARK;
use weavr_app_mods::Why;

/// A folder of Weavr's own that goes when the test ends.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let folder = std::env::temp_dir().join(format!("weavr-mods-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Home(folder)
    }

    fn write(&self, kind: &str, id: &str, more: Value, files: &[(&str, &str)]) {
        let folder = self.0.join(kind).join(id);
        std::fs::create_dir_all(&folder).unwrap();
        let mut all = json!({"format": 1, "id": id, "name": format!("The {id}")});
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        for (name, text) in files {
            std::fs::write(folder.join(name), text).unwrap();
        }
        let file = if kind == "mods" { "mod.json" } else { "design.json" };
        std::fs::write(folder.join(file), all.to_string()).unwrap();
    }

    fn a_mod(&self, id: &str, more: Value, script: &str) {
        self.write("mods", id, more, &[("main.js", script)]);
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Mods run on threads of their own: waits until it is so, for a while.
fn until(
    fake: &mut Fake,
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    what: &str,
    mut so: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let begun = Instant::now();
    loop {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        fake.run(cx);
        if so(cx) {
            return;
        }
        let trouble = || shell.read_with(cx, |s, _| s.mods.all.iter().map(|m| (m.trouble(), m.view.clone())).collect::<Vec<_>>());
        assert!(begun.elapsed() < Duration::from_secs(10), "it never came: {what}: {:?}", trouble());
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn open(shell: &Entity<Shell>, home: &Path, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_mods(home, window, cx));
    cx.run_until_parked();
}

fn seen(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.debug_bounds(format!("words {words}").leak()).is_some()
}

fn turn_on(shell: &Entity<Shell>, id: &str, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.turn_mod(id, true, window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::Permit(of)) if of == id)));
    assert!(shell.read_with(cx, |s, _| !s.mods.get(id).unwrap().runs()), "it runs before anybody agreed");
    assert!(click_seen(cx, "Turn on"));
    // Back to where the switch is; the panels are behind it.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
}

const PANEL: &str = r#"weavr.view(() => ui.column(
    ui.text(`state ${weavr.terminals().map((t) => t.state).join(" ")}`),
    ui.button("Go there", () => weavr.go(weavr.terminals()[1])),
));"#;

#[gpui::test]
fn a_mod_is_asked_about_drawn_told_and_taken_away(cx: &mut TestAppContext) {
    let home = Home::new("life");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("board", json!({"panel": {"side": "right", "size": 300}, "permissions": {"terminals": true}}), PANEL);
    open(&shell, &home.0, cx);
    let before = shell.update_in(cx, |s, window, _| s.panes_area(window));
    turn_on(&shell, "board", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "state quiet quiet quiet"));
    // The terminals got smaller by just that.
    let after = shell.update_in(cx, |s, window, _| s.panes_area(window));
    assert_eq!((before.width - after.width, before.height), (300, after.height));
    fake.stage(&[(1, "waiting")]);
    fake.show(cx);
    until(&mut fake, &shell, cx, "the new state", |cx| seen(cx, "state waiting quiet quiet"));
    assert!(click(cx, "Go there"));
    until(&mut fake, &shell, cx, "the other terminal", |cx| shell.read_with(cx, |s, _| s.current() == Some(id(2))));
    // What was agreed to is written down, and it runs at the next start.
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(home.0.join("mods.json")).unwrap()).unwrap();
    assert_eq!(kept["mods"]["board"]["agreed"]["terminals"], json!(true));
    shell.update_in(cx, |s, window, cx| s.remove_mod("board", window, cx));
    fake.run(cx);
    assert!(!home.0.join("mods/board").exists() && !seen(cx, "state waiting quiet quiet"));
    assert_eq!(shell.update_in(cx, |s, window, _| s.panes_area(window)), before);
}

#[gpui::test]
fn a_broken_save_keeps_the_picture_and_a_new_wish_stops_it(cx: &mut TestAppContext) {
    let home = Home::new("save");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let panel = json!({"panel": {"side": "right"}});
    home.a_mod("note", panel.clone(), r#"weavr.view(() => ui.text("the first"));"#);
    open(&shell, &home.0, cx);
    turn_on(&shell, "note", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "the first"));
    home.a_mod("note", panel, "\n\nweavr.view(() => ui.text(;");
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    let trouble = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.get("note").unwrap().trouble());
    until(&mut fake, &shell, cx, "the error", |cx| trouble(cx).is_some());
    assert!(trouble(cx).unwrap().starts_with("main.js:3"), "{:?}", trouble(cx));
    assert!(seen(cx, "the first"));
    let more = json!({"panel": {"side": "right"}, "permissions": {"notify": true}});
    home.a_mod("note", more, r#"weavr.view(() => ui.text("the second"));"#);
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| !s.mods.get("note").unwrap().runs()));
    turn_on_again(&shell, cx);
    until(&mut fake, &shell, cx, "the new one", |cx| seen(cx, "the second"));
    assert_eq!(trouble(cx), None);
}

fn turn_on_again(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.turn_mod("note", true, window, cx));
    cx.run_until_parked();
    assert!(click_seen(cx, "Turn on"));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
}

#[gpui::test]
fn one_that_never_comes_back_is_stopped_and_says_so(cx: &mut TestAppContext) {
    let home = Home::new("slow");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"let on = false; weavr.view(() => { while (on) {} return ui.button("Press", () => { on = true; }); });"#;
    home.a_mod("slow", json!({"panel": {"side": "right"}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "slow", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| cx.debug_bounds("button Press").is_some());
    click(cx, "Press");
    let stopped = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.get("slow").unwrap().stopped);
    until(&mut fake, &shell, cx, "the end of it", |cx| stopped(cx) == Some(Why::Slow));
    assert!(seen(cx, "This mod did not answer in time and was stopped."));
    assert!(click(cx, "Start again"));
    until(&mut fake, &shell, cx, "the next start", |cx| stopped(cx).is_none() && cx.debug_bounds("button Press").is_some());
}

const SENDER: &str = r#"let said = "nothing";
weavr.view(() => ui.column(ui.text(`said ${said}`), ui.button("Tell", async () => {
    try { await weavr.send(weavr.terminals()[0], "look at the tests\u0003\nnow"); said = "yes"; } catch (e) { said = e.message; }
})));"#;

#[gpui::test]
fn a_line_for_an_agent_is_seen_first_and_waits_until_it_is_free(cx: &mut TestAppContext) {
    let home = Home::new("line");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    let wants = json!({"panel": {"side": "right"}, "permissions": {"terminals": true, "send": true}});
    home.a_mod("teller", wants, SENDER);
    open(&shell, &home.0, cx);
    turn_on(&shell, "teller", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "said nothing"));
    fake.typed(1);
    // No.
    click(cx, "Tell");
    until(&mut fake, &shell, cx, "the question", |cx| cx.debug_bounds("button Not now").is_some());
    assert!(seen(cx, "look at the tests now"));
    assert!(click_seen(cx, "Not now"));
    until(&mut fake, &shell, cx, "the answer", |cx| seen(cx, "said the person said no"));
    // Yes, but the agent works.
    click(cx, "Tell");
    until(&mut fake, &shell, cx, "the question again", |cx| cx.debug_bounds("button Send").is_some());
    assert!(click_seen(cx, "Send"));
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(fake.typed(1), "");
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    fake.run(cx);
    assert_eq!(fake.typed(1), "look at the tests now\r");
    until(&mut fake, &shell, cx, "that it was sent", |cx| seen(cx, "said yes"));
}

#[gpui::test]
fn nothing_happens_without_a_press_or_a_permission(cx: &mut TestAppContext) {
    let home = Home::new("no");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"let said = [];
        const no = (what) => what.catch((e) => { said.push(e.message); });
        no(weavr.run("settings")); no(weavr.copy("x")); no(weavr.open("https://example.com"));
        no(weavr.notify("x")); no(weavr.exec("cmd", [])); no(weavr.fetch("https://example.com"));
        weavr.view(() => ui.text(`refused ${said.length}`));"#;
    home.a_mod("eager", json!({"panel": {"side": "right"}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "eager", cx);
    until(&mut fake, &shell, cx, "six refusals", |cx| seen(cx, "refused 6"));
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none() && s.messages.is_empty()));
}

#[gpui::test]
fn what_is_typed_in_a_panel_stays_there_while_things_change(cx: &mut TestAppContext) {
    let home = Home::new("typing");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"let all = []; let n = 0;
        weavr.view(() => ui.column(ui.text(`now ${weavr.terminals()[0].state}`),
            ui.field(`f${n}`, {label: "New", enter: (text) => { all.push(text); n += 1; }}), ui.text(`list ${all.join("+")}`)));"#;
    home.a_mod("list", json!({"panel": {"side": "right"}, "permissions": {"terminals": true}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "list", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "now quiet"));
    fake.typed(1);
    let field = |cx: &mut VisualTestContext, n: u8| {
        shell.read_with(cx, |s, _| s.mods.get("list").unwrap().field(&format!("f{n}")).cloned())
    };
    let first = field(cx, 0).unwrap();
    cx.update(|window, cx| window.focus(&first.read(cx).focus.clone(), cx));
    cx.simulate_input("mil");
    fake.stage(&[(1, "waiting")]);
    fake.show(cx);
    until(&mut fake, &shell, cx, "the change", |cx| seen(cx, "now waiting"));
    cx.simulate_input("k");
    press(cx, "enter");
    until(&mut fake, &shell, cx, "the entry", |cx| seen(cx, "list milk"));
    assert!(field(cx, 0).is_none() && field(cx, 1).is_some());
    assert_eq!(fake.typed(1), "", "it went into the terminal");
}

#[gpui::test]
fn a_panel_is_pulled_wider_and_the_terminals_keep_what_they_need(cx: &mut TestAppContext) {
    let home = Home::new("pull");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("wide", json!({"panel": {"side": "right", "size": 300}}), r#"weavr.view(() => ui.text("here"));"#);
    open(&shell, &home.0, cx);
    turn_on(&shell, "wide", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "here"));
    let edge = cx.debug_bounds("edge of wide").unwrap().center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(point(edge.x - px(100.), edge.y), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(point(edge.x - px(100.), edge.y), MouseButton::Left, Modifiers::default());
    let width = cx.debug_bounds("panel wide").unwrap().size.width;
    assert!((width - px(400.)).abs() < px(4.), "{width:?}");
    assert!(std::fs::read_to_string(home.0.join("mods.json")).unwrap().contains("\"size\""));
    // In a small window it gives way, and can still be opened over the terminals.
    cx.simulate_resize(size(px(630.), px(500.)));
    fake.run(cx);
    assert!(cx.debug_bounds("panel wide").is_none());
    shell.update_in(cx, |s, window, cx| s.show_panel("wide", true, window, cx));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Mod(_)))) && seen(cx, "here"));
}

#[gpui::test]
fn a_design_changes_the_window_at_once_and_back(cx: &mut TestAppContext) {
    let home = Home::new("design");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let look = json!({"look": "dark", "colours": {"dark": {"accent": "#a4dc6c", "text": "#1c1f1c"}}, "panes": {"gap": 10}});
    home.write("designs", "calm", look, &[]);
    open(&shell, &home.0, cx);
    shell.update_in(cx, |s, window, cx| s.choose_design(Some("calm"), window, cx));
    fake.run(cx);
    let theme = cx.update(|_, cx| weavr_app::ui::style::theme(cx));
    assert_eq!((theme.accent, theme.text), (0xa4dc6c, DARK.text), "what nobody could read is not used");
    assert_eq!(shell.read_with(cx, |s, _| s.gap()), 10.);
    shell.update_in(cx, |s, window, cx| s.choose_design(None, window, cx));
    assert_eq!(cx.update(|_, cx| weavr_app::ui::style::theme(cx)), DARK);
    assert_eq!(shell.read_with(cx, |s, _| s.gap()), 0.);
}

#[gpui::test]
fn each_one_that_comes_with_the_app_works(cx: &mut TestAppContext) {
    let home = Home::new("ours");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1900.), px(1000.)));
    fake.stage(&[(1, "waiting"), (2, "working")]);
    fake.show(cx);
    open(&shell, &home.0, cx);
    for one in weavr_app::mods::ours::OURS {
        shell.update_in(cx, |s, window, cx| s.bring_ours(one, window, cx));
        cx.run_until_parked();
        if one.is_design {
            let (design, found) = shell.read_with(cx, |s, _| (s.mods.design().cloned(), format!("{:?}", s.mods.designs)));
            let design = design.unwrap_or_else(|| panic!("{}: {found}", one.id));
            assert_eq!((design.id.as_str(), design.not_used), (one.id, Vec::new()));
            continue;
        }
        // One that starts a program asks GitHub or git: its script is tried in `tests/gallery.rs`.
        if !Manifest::read(one.manifest()).unwrap().permissions.run.is_empty() {
            shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
            continue;
        }
        assert!(click_seen(cx, "Turn on"), "{}", one.id);
        let m = |cx: &mut VisualTestContext| {
            shell.read_with(cx, |s, _| s.mods.get(one.id).map(|m| (m.view.is_some(), m.trouble(), m.stopped)))
        };
        until(&mut fake, &shell, cx, one.id, |cx| m(cx) == Some((true, None, None)));
    }
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Mods, window, cx));
    fake.run(cx);
    assert!(seen(cx, "Agent board") && seen(cx, "Control room"));
}
