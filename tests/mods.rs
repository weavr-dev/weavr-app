//! Mods and designs in the window (`mods-1`), with a made-up service and mods written here.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/gallery.rs"]
mod gallery;
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{Entity, Modifiers, MouseButton, SharedString, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::link::End;
use weavr_app::mods::bring::Wish;
use weavr_app::mods::store::{Kept, Store};
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::part_menu::Deed;
use weavr_app::ui::peek::Peeked;
use weavr_app::ui::shell::{Shell, at as in_pixels};
use weavr_app::ui::stops::{Stops, go_to};
use weavr_app_model::calls::Start;
use weavr_app_model::keymap::Command;
use weavr_app_model::launch::Tool;
use weavr_app_model::mods::{Side, Source};
use weavr_app_model::settings::{Look, Settings, Strip};
use weavr_app_model::sides;
use weavr_app_model::theme::DARK;
use weavr_app_mods::Why;
use weavr_client::{PairState, RemoteShared, RemoteStatus, Request, WentOn};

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

    /// The folder that stands for GitHub, with this in the repository `place`.
    fn publish(&self, place: &str, id: &str, more: Value, script: &str) -> PathBuf {
        let folder = self.0.join("github").join(place);
        self.a_mod(id, more, script);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
        std::fs::rename(self.0.join("mods").join(id), &folder).unwrap();
        self.0.join("github")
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
        let trouble = || {
            shell.read_with(cx, |s, _| {
                (
                    s.mods.outcome.clone(),
                    s.mods
                        .all
                        .iter()
                        .map(|m| (m.manifest().map(|of| of.version.clone()), m.trouble(), m.view.clone()))
                        .collect::<Vec<_>>(),
                )
            })
        };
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
    try { const all = weavr.terminals(); await weavr.send(all.find((t) => t.agent) ?? all[0], "look at the tests\u0003\nnow"); said = "yes"; } catch (e) { said = e.message; }
})));"#;

#[gpui::test]
fn a_line_for_an_agent_is_seen_first_and_waits_until_it_is_free(cx: &mut TestAppContext) {
    let home = Home::new("line");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    well(&mut fake, 1, cx);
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
    assert_eq!(fake.typed(1), "<wr>look at the tests now</wr>\r");
    until(&mut fake, &shell, cx, "that it was sent", |cx| seen(cx, "said yes"));
}

/// A mod that may write without asking, and an agent only in the terminal `n`, which is free and
/// which nobody else sees.
fn teller<'a>(home: &Home, n: u8, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    well(&mut fake, n, cx);
    // At the left: what the window says about a sharing stands at the right.
    let wants = json!({"panel": {"side": "left"}, "permissions": {"terminals": true, "send": true}});
    home.a_mod("teller", wants, SENDER);
    open(&shell, &home.0, cx);
    turn_on(&shell, "teller", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "said nothing"));
    shell.update(cx, |s, cx| s.change_kept("teller", cx, |kept| kept.unasked = true));
    fake.typed(n);
    (fake, shell, cx)
}

fn well(fake: &mut Fake, n: u8, cx: &mut VisualTestContext) {
    fake.stage(&[(n, "idle")]);
    (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    fake.show(cx);
}

/// Presses in the mod, and waits until its line went, waits, is shown or was refused.
fn tell(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let calls = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.lines_so_far());
    let before = calls(cx);
    assert!(click(cx, "Tell"));
    until(fake, shell, cx, "the call", |cx| calls(cx) > before);
    cx.executor().advance_clock(Duration::from_secs(2));
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    fake.run(cx);
}

/// Time goes by, and the service has nothing new to say.
fn a_moment(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(500));
        fake.run(cx);
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
    }
}

fn is_asked(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("button Not now").is_some()
}

fn shared_with(login: &str) -> RemoteStatus {
    let one = RemoteShared {
        grant_id: "grt_1".into(),
        login: login.into(),
        session_id: id(1),
        alias: "api".into(),
        types: false,
        since_ms: 1,
        expires_at: "2099-01-01T00:00:00Z".into(),
        code: PairState::None,
        used_at_ms: None,
        visits: 0,
        // Nobody has come yet.
        here: false,
        last_here_ms: None,
        typed: false,
        on_sign: false,
        ended: false,
    };
    RemoteStatus { shared: vec![one], ..RemoteStatus::default() }
}

/// Between the marks it is words for the agent and never one of its own commands.
const LINE: &str = "<wr>look at the tests now</wr>\r";

#[gpui::test]
fn a_line_reaches_an_agent_that_no_pane_shows(cx: &mut TestAppContext) {
    let home = Home::new("hidden");
    // In another workspace than the one on the screen.
    let (mut fake, shell, cx) = teller(&home, 3, cx);
    let is_shown = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.views.contains_key(&id(3)));
    assert!(!is_shown(cx));
    tell(&mut fake, &shell, cx);
    a_moment(&mut fake, &shell, cx);
    assert_eq!(fake.typed(3), LINE);
    until(&mut fake, &shell, cx, "the answer", |cx| seen(cx, "said yes"));
    // Its terminal keeps the size it has: its program would draw everything anew.
    assert_eq!(fake.sizes_of(3), [(0, 0)]);
    assert!(!is_shown(cx));
}

#[gpui::test]
fn a_line_whose_terminal_cannot_be_reached_waits_and_nobody_says_that_it_went(cx: &mut TestAppContext) {
    let home = Home::new("unreached");
    let (mut fake, shell, cx) = teller(&home, 3, cx);
    fake.no_views = true;
    tell(&mut fake, &shell, cx);
    for _ in 0..3 {
        a_moment(&mut fake, &shell, cx);
        assert_eq!(shell.read_with(cx, |s, _| s.mods.lines.len()), 1, "it waits");
        assert!(!seen(cx, "said yes"));
    }
    assert_eq!(fake.typed(3), "");
    assert!(!home.0.join("mods-did.json").exists(), "it is not noted either");
    fake.no_views = false;
    a_moment(&mut fake, &shell, cx);
    a_moment(&mut fake, &shell, cx);
    // Once, however often it was tried.
    assert_eq!(fake.typed(3), LINE);
    until(&mut fake, &shell, cx, "the answer", |cx| seen(cx, "said yes"));
}

/// The pane is there, but its view was cut off: what is typed in it goes nowhere.
#[gpui::test]
fn a_line_does_not_go_into_a_view_that_was_cut_off(cx: &mut TestAppContext) {
    let home = Home::new("ended");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    end(&fake, 1, End::CutOff);
    fake.run(cx);
    tell(&mut fake, &shell, cx);
    a_moment(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), LINE);
}

/// It is of no mod, so no mod takes it along.
#[gpui::test]
fn a_message_for_an_agent_waits_on_while_a_mod_is_written(cx: &mut TestAppContext) {
    let home = Home::new("written");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    shell.update(cx, |s, cx| s.put_message("msg_0", &id(1), "My teammate elif wrote this.".into(), cx));
    home.a_mod("teller", json!({"panel": {"side": "left"}, "permissions": {"terminals": true, "send": true}}), "// new\n");
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    assert!(shell.read_with(cx, |s, _| s.waits_for_agent("msg_0")));
}

#[gpui::test]
fn a_line_goes_unseen_and_its_owner_reads_what_was_done(cx: &mut TestAppContext) {
    let home = Home::new("unseen");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    tell(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), LINE);
    until(&mut fake, &shell, cx, "the answer", |cx| seen(cx, "said yes"));
    // The notice says who and where, and not what (WR-UI-09).
    let notices = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.messages.iter().map(|m| (m.text.to_string(), m.about.clone())).collect::<Vec<_>>())
    };
    assert_eq!(notices(cx), [("The teller wrote to the agent in api.".to_owned(), Some(id(1)))]);
    // Another one within a minute makes it no second notice.
    cx.executor().advance_clock(Duration::from_secs(5));
    tell(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), LINE);
    assert_eq!(notices(cx), [("The teller wrote 2 lines to agents, the last one in api.".to_owned(), Some(id(1)))]);
    // It is kept here, in a file of its own.
    assert!(std::fs::read_to_string(home.0.join("mods-did.json")).unwrap().contains("look at the tests now"));
    let press_in_list = |shell: &Entity<Shell>, id: &'static str, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_overlay(Overlay::Settings(Page::Mods), window, cx));
        shell.update(cx, |s, cx| s.choose_mod(Some("teller"), cx));
        cx.run_until_parked();
        assert!(seen(cx, "look at the tests now"));
        cx.update(|window, cx| go_to(SharedString::from(id).into(), window, cx));
        cx.run_until_parked();
        press(cx, "enter");
        cx.run_until_parked();
    };
    // A press leads to the terminal.
    shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
    press_in_list(&shell, "deed 0", cx);
    assert_eq!(shell.read_with(cx, |s, _| (s.current(), s.overlay.is_none())), (Some(id(1)), true));
    press_in_list(&shell, "clear deeds", cx);
    assert!(!seen(cx, "look at the tests now") && shell.read_with(cx, |s, _| s.overlay.is_some()));
    assert!(!std::fs::read_to_string(home.0.join("mods-did.json")).unwrap().contains("look at the tests"));
}

/// Each row of 3.3: what is true or cannot be told, what comes of it, and whether that is known
/// before the mod calls or only at the last moment.
#[gpui::test]
fn what_stands_in_the_way_of_a_line_holds_it_back_also_at_the_last_moment(cx: &mut TestAppContext) {
    let home = Home::new("rows");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    type Change = fn(&mut Fake);
    let asks: [(&str, Change, &str); 2] = [
        ("shared live", |fake| fake.look.remote = Some(shared_with("elif")), "elif can see this terminal live"),
        (
            "sharing not told",
            |fake| fake.look.remote = None,
            "Weavr cannot tell now whether a teammate can see this terminal live",
        ),
    ];
    let waits: [(&str, Change); 7] = [
        ("being answered", |fake| fake.question(|q| q["status"] = json!("running"))),
        ("accepted, and waits", |fake| {
            fake.question(|q| (q["status"], q["queued"], q["waits_for"]) = (json!("running"), json!(true), json!("busy")));
        }),
        ("a state of a question from a later service", |fake| fake.question(|q| q["status"] = json!("resting"))),
        ("questions not told", |fake| fake.look.questions = None),
        ("waits for its owner", |fake| fake.stage(&[(1, "waiting")])),
        ("works", |fake| fake.stage(&[(1, "working")])),
        ("the screen does not tell", |fake| fake.look.agents.iter_mut().flatten().for_each(|a| a.stage = None)),
    ];
    for before in [true, false] {
        for (what, change, words) in asks {
            change(&mut fake);
            if before {
                fake.show(cx);
            }
            tell(&mut fake, &shell, cx);
            assert_eq!(fake.typed(1), "", "{what}, before: {before}");
            assert!(is_asked(cx), "{what}, before: {before}");
            fake.show(cx);
            assert!(cx.debug_bounds("line seen by").is_some(), "{what}");
            let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
            assert!(said.contains(words) && said.contains("look at the tests now"), "{said}");
            assert!(click_seen(cx, "Not now"));
            well(&mut fake, 1, cx);
            cx.executor().advance_clock(Duration::from_secs(5));
        }
        for (what, change) in waits {
            change(&mut fake);
            if before {
                fake.show(cx);
            }
            tell(&mut fake, &shell, cx);
            assert_eq!(fake.typed(1), "", "{what}, before: {before}");
            assert!(!is_asked(cx), "{what}, before: {before}");
            // It goes as soon as that is over.
            well(&mut fake, 1, cx);
            cx.executor().advance_clock(Duration::from_secs(2));
            fake.run(cx);
            cx.executor().advance_clock(Duration::from_secs(2));
            assert_eq!(fake.typed(1), LINE, "{what}, before: {before}");
            cx.executor().advance_clock(Duration::from_secs(5));
        }
    }
}

#[gpui::test]
fn a_question_that_is_over_or_of_another_terminal_holds_nothing_back(cx: &mut TestAppContext) {
    let home = Home::new("answered");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    let others: [fn(&mut serde_json::Value); 3] = [
        |q| q["status"] = json!("answered"),
        // Its owner has not accepted it.
        |q| q["status"] = json!("delivered"),
        |q| (q["status"], q["session_id"]) = (json!("running"), json!(id(3))),
    ];
    for change in others {
        fake.question(change);
        tell(&mut fake, &shell, cx);
        assert_eq!(fake.typed(1), LINE);
        cx.executor().advance_clock(Duration::from_secs(5));
    }
}

#[gpui::test]
fn a_line_waits_for_its_owner_who_types_also_while_the_service_is_quiet(cx: &mut TestAppContext) {
    let home = Home::new("typist");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    shell.update_in(cx, |s, window, cx| s.focus_terminal(window, cx));
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
    tell(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), "");
    // Nothing new comes from the service: the time alone lets it go.
    for _ in 0..25 {
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
    }
    assert_eq!(fake.typed(1), LINE);
    // Typed while the service is asked for the last time.
    cx.executor().advance_clock(Duration::from_secs(5));
    let before = shell.read_with(cx, |s, _| s.mods.lines_so_far());
    assert!(click(cx, "Tell"));
    let begun = Instant::now();
    while shell.read_with(cx, |s, _| s.mods.lines_so_far()) == before && begun.elapsed() < Duration::from_secs(10) {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        std::thread::sleep(Duration::from_millis(15));
    }
    let held = fake.hold(|r| matches!(r, Request::RemoteStatus {}), cx);
    assert_eq!(held.len(), 1);
    shell.update_in(cx, |s, window, cx| s.focus_terminal(window, cx));
    cx.simulate_input("cd");
    held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    fake.run(cx);
    assert_eq!(fake.typed(1), "cd");
}

#[gpui::test]
fn a_yes_is_asked_for_again_when_somebody_else_can_see_the_terminal(cx: &mut TestAppContext) {
    let home = Home::new("again");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    fake.look.remote = Some(shared_with("elif"));
    fake.show(cx);
    tell(&mut fake, &shell, cx);
    // At the last moment it is deniz too.
    let mut both = shared_with("elif");
    both.shared.extend(shared_with("deniz").shared);
    fake.look.remote = Some(both);
    assert!(click_seen(cx, "Send"));
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(fake.typed(1), "");
    fake.show(cx);
    let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
    assert!(said.contains("elif, deniz can see this terminal live"), "{said}");
    assert!(click_seen(cx, "Send"));
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(fake.typed(1), LINE);
    // It was seen first, so no notice tells of it; the list does.
    assert!(shell.read_with(cx, |s, _| s.messages.is_empty()));
    assert!(std::fs::read_to_string(home.0.join("mods-did.json")).unwrap().contains("\"seen\":true"));
}

#[gpui::test]
fn only_twenty_lines_an_hour_go_unseen_whatever_is_started_again(cx: &mut TestAppContext) {
    let home = Home::new("twenty");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    for n in 0..20 {
        tell(&mut fake, &shell, cx);
        assert_eq!(fake.typed(1), LINE, "{n}");
        cx.executor().advance_clock(Duration::from_secs(5));
    }
    let told = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.messages.iter().filter(|m| m.text.contains("more than 20 lines")).count())
    };
    let enough = |fake: &mut Fake, says: usize, cx: &mut VisualTestContext| {
        tell(fake, &shell, cx);
        assert_eq!(told(cx), says);
        assert_eq!(fake.typed(1), "");
        until(fake, &shell, cx, "the refusal", |cx| seen(cx, "said no more than 20 lines an hour go without being seen first"));
        cx.executor().advance_clock(Duration::from_secs(5));
    };
    enough(&mut fake, 1, cx);
    // The mod, and what the app has read, begin anew. It says so once an hour.
    shell.update(cx, |s, cx| s.restart_mod("teller", cx));
    until(&mut fake, &shell, cx, "the next start", |cx| seen(cx, "said nothing"));
    enough(&mut fake, 0, cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_mods(&home.0, window, cx);
        s.restart_mod("teller", cx);
    });
    until(&mut fake, &shell, cx, "the next app", |cx| seen(cx, "said nothing"));
    enough(&mut fake, 0, cx);
    // Removed, and installed again.
    let wants = json!({"panel": {"side": "right"}, "permissions": {"terminals": true, "send": true}});
    shell.update_in(cx, |s, window, cx| s.remove_mod("teller", window, cx));
    assert!(!std::fs::read_to_string(home.0.join("mods-did.json")).unwrap().contains("look at the tests"));
    home.a_mod("teller", wants, SENDER);
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    turn_on(&shell, "teller", cx);
    until(&mut fake, &shell, cx, "the new one", |cx| seen(cx, "said nothing"));
    shell.update(cx, |s, cx| s.change_kept("teller", cx, |kept| kept.unasked = true));
    enough(&mut fake, 0, cx);
    // What its owner sees first is not held back by that.
    shell.update(cx, |s, cx| s.change_kept("teller", cx, |kept| kept.unasked = false));
    tell(&mut fake, &shell, cx);
    assert!(is_asked(cx) && click_seen(cx, "Send"));
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(fake.typed(1), LINE);
}

#[gpui::test]
fn one_switch_lets_every_mod_ask_again_also_for_what_waits(cx: &mut TestAppContext) {
    let home = Home::new("switch");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    tell(&mut fake, &shell, cx);
    assert!(!is_asked(cx));
    shell.update_in(cx, |s, window, cx| s.open_overlay(Overlay::Settings(Page::Mods), window, cx));
    assert!(click_on(cx, "switch Mods may act without asking"));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(is_asked(cx));
    well(&mut fake, 1, cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
    assert!(click_seen(cx, "Not now"));
    // It is written down, and what was allowed for the mod itself stays for later.
    let written = std::fs::read_to_string(home.0.join("mods.json")).unwrap();
    let written: Value = serde_json::from_str(&written).unwrap();
    assert_eq!((&written["always_ask"], &written["mods"]["teller"]["unasked"]), (&json!(true), &json!(true)));
}

#[gpui::test]
fn a_line_that_cannot_be_noted_is_shown_first(cx: &mut TestAppContext) {
    let home = Home::new("unwritten");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    // Nobody can write a file where a folder is.
    std::fs::create_dir_all(home.0.join("mods-did.json/x")).unwrap();
    tell(&mut fake, &shell, cx);
    assert!(is_asked(cx));
    assert_eq!(fake.typed(1), "");
}

const STARTER: &str = r#"let said = "nothing";
weavr.view(() => ui.column(ui.text(`said ${said}`), ui.text(`may ${weavr.may.start} ${weavr.may.lines}`),
    ui.button("Begin", async () => {
        try {
            const [agent] = weavr.agents();
            const one = await weavr.start({ agent, workspace: "shop-web", task: "--look at\nthe tests" });
            said = `started ${one.name}`;
        } catch (e) { said = e.message; }
    })));"#;

/// A mod that may start agents and is asked each time. Codex is here, and nobody else reaches
/// anything on this computer.
fn starter<'a>(home: &Home, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("starter", json!({"panel": {"side": "left"}, "permissions": {"act": true}}), STARTER);
    open(&shell, &home.0, cx);
    let codex = Tool { id: "codex".into(), name: "Codex".into(), program: "codex".into() };
    shell.update(cx, |s, _| s.mods.tools = vec![codex]);
    turn_on(&shell, "starter", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "said nothing") && seen(cx, "may asks no"));
    (fake, shell, cx)
}

/// The run of the starter that is there now, and a call of it that nobody waits for.
fn a_call(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (u64, u32) {
    (shell.read_with(cx, |s, _| s.mods.run_of("starter").unwrap()), 0)
}

fn unseen_starts(shell: &Entity<Shell>, on: bool, cx: &mut VisualTestContext) {
    shell.update(cx, |s, cx| s.change_kept("starter", cx, |kept| kept.starts_unasked = on));
}

/// The names and tasks of what the service was asked to start.
fn begun(fake: &Fake) -> Vec<(String, String)> {
    let about = |request: &Request| match request {
        Request::StartAgent { tool, model: None, task, alias, cwd, .. } => {
            assert_eq!((tool.as_str(), cwd.as_path()), ("codex", Path::new(WEB)));
            Some((alias.clone().unwrap(), task.clone().unwrap()))
        }
        _ => None,
    };
    fake.asked.iter().filter_map(about).collect()
}

/// Presses in the mod and waits for this answer.
fn begin(fake: &mut Fake, shell: &Entity<Shell>, answer: &str, cx: &mut VisualTestContext) {
    assert!(click(cx, "Begin"));
    until(fake, shell, cx, answer, |cx| seen(cx, &format!("said {answer}")));
}

/// Presses in the mod and waits until its owner is asked.
fn begin_asks(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    assert!(click(cx, "Begin"));
    until(fake, shell, cx, "the question", |cx| cx.debug_bounds("button Start").is_some());
}

fn grant(who: Option<&str>, scope: Value, workspace: &str) -> weavr_client::Held {
    let workspace = weavr_types::workspace_key(Path::new(workspace));
    let all = json!({"id": "grt_1", "scope": scope, "workspace": workspace, "grantee": who, "team": "Shop", "session_alias": "x",
        "expires_at": null, "unlimited": true, "capabilities": ["discover", "ask"]});
    serde_json::from_value(all).unwrap()
}

/// AC-2, AC-7, AC-8.
#[gpui::test]
fn an_agent_starts_only_after_its_owner_saw_the_task(cx: &mut TestAppContext) {
    let home = Home::new("start");
    let (mut fake, shell, cx) = starter(&home, cx);
    let place =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| (s.current(), s.open.as_ref().unwrap().layout.active_tab));
    let before = place(cx);
    begin_asks(&mut fake, &shell, cx);
    assert!(seen(cx, "--look at the tests") && seen(cx, "The starter wants to start Codex in shop-web"));
    assert!(cx.debug_bounds("line seen by").is_none());
    let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
    assert!(said.contains("--look at the tests") && said.contains("your own plan with Codex"), "{said}");
    assert!(click_seen(cx, "Not now"));
    until(&mut fake, &shell, cx, "the answer", |cx| seen(cx, "said the person said no"));
    assert!(begun(&fake).is_empty() && !home.0.join("mods-did.json").exists());

    begin_asks(&mut fake, &shell, cx);
    assert!(click_seen(cx, "Start"));
    until(&mut fake, &shell, cx, "the start", |cx| seen(cx, "said started codex"));
    assert_eq!(begun(&fake), [("codex".to_owned(), "<wr>--look at the tests</wr>".to_owned())]);
    let described = fake.asked.iter().find_map(|asked| match asked {
        Request::Describe { target, description } => Some((target.clone(), description.clone())),
        _ => None,
    });
    assert_eq!(described, Some((id(150), "Started by a mod: starter".to_owned())));
    assert_eq!(place(cx), before);
    // Its owner saw it: the list has it, and no notice tells of it.
    assert!(shell.read_with(cx, |s, _| s.messages.is_empty()));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(home.0.join("mods-did.json")).unwrap()).unwrap();
    let one = &written["done"][0];
    assert_eq!((&one["kind"], &one["seen"], &one["terminal"]), (&json!("start"), &json!(true), &json!(id(150))));
    // The next one gets a name that nobody has.
    fake.show(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    begin_asks(&mut fake, &shell, cx);
    assert!(click_seen(cx, "Start"));
    until(&mut fake, &shell, cx, "the second", |cx| seen(cx, "said started codex-2"));
}

/// AC-3, AC-4, AC-9, AC-10.
#[gpui::test]
fn only_its_own_switch_lets_a_mod_start_agents_unseen(cx: &mut TestAppContext) {
    let home = Home::new("starts");
    let (mut fake, shell, cx) = starter(&home, cx);
    // That for lines is another one.
    shell.update(cx, |s, cx| s.change_kept("starter", cx, |kept| kept.unasked = true));
    begin_asks(&mut fake, &shell, cx);
    assert!(click_seen(cx, "Not now"));
    unseen_starts(&shell, true, cx);
    until(&mut fake, &shell, cx, "what it may", |cx| seen(cx, "may unseen no"));
    begin(&mut fake, &shell, "started codex", cx);
    assert_eq!(begun(&fake).len(), 1);
    let notices = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.messages.iter().map(|m| (m.text.to_string(), m.about.clone())).collect::<Vec<_>>())
    };
    assert_eq!(notices(cx), [("The starter started an agent: codex.".to_owned(), Some(id(150)))]);
    // When its tab comes there is no second notice.
    fake.show(cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    fake.run(cx);
    assert_eq!(notices(cx).len(), 1);
    // The switch over all mods.
    shell.update(cx, |s, cx| s.turn_unseen(false, cx));
    until(&mut fake, &shell, cx, "what it may", |cx| seen(cx, "may asks no"));
    begin_asks(&mut fake, &shell, cx);
    assert_eq!(begun(&fake).len(), 1);
}

/// AC-5: N-5, at the call and right before the start.
#[gpui::test]
fn whoever_could_reach_the_new_terminal_is_named_first(cx: &mut TestAppContext) {
    let home = Home::new("reach");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    let workspace = || json!({"kind": "workspace", "id": "wsp_1"});
    let shared = [
        (grant(Some("elif"), workspace(), WEB), "You share this workspace with elif"),
        (grant(None, json!({"kind": "device"}), API), "You share this workspace with everyone in Shop"),
    ];
    for before in [true, false] {
        for (one, words) in &shared {
            fake.look.shares = vec![one.clone()];
            if before {
                fake.show(cx);
            }
            begin_asks(&mut fake, &shell, cx);
            let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
            assert!(said.contains(words) && cx.debug_bounds("line seen by").is_some(), "{said}");
            // The look that the app asks for then.
            fake.show(cx);
            assert!(click_seen(cx, "Not now"));
            fake.look.shares = Vec::new();
            fake.show(cx);
        }
    }
    // A yes is for those whom its owner knew of.
    fake.look.shares = vec![shared[0].0.clone()];
    begin_asks(&mut fake, &shell, cx);
    fake.show(cx);
    fake.look.shares.push(grant(Some("deniz"), workspace(), WEB));
    assert!(click_seen(cx, "Start"));
    fake.run(cx);
    let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
    assert!(said.contains("with elif, deniz"), "{said}");
    assert!(begun(&fake).is_empty());
    fake.show(cx);
    assert!(click_seen(cx, "Start"));
    until(&mut fake, &shell, cx, "the start", |cx| seen(cx, "said started codex"));
    // What is shared elsewhere says nothing about it.
    fake.look.shares =
        vec![grant(Some("elif"), workspace(), API), grant(Some("elif"), json!({"kind": "session", "id": id(3)}), WEB)];
    fake.show(cx);
    begin(&mut fake, &shell, "started codex-2", cx);
}

/// AC-5: the service does not say it at the last moment.
#[gpui::test]
fn what_nobody_can_tell_is_asked_about_before_an_agent_starts(cx: &mut TestAppContext) {
    let home = Home::new("untold");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    assert!(click(cx, "Begin"));
    let begun_at = Instant::now();
    let held = loop {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        let held = fake.hold(|request| matches!(request, Request::SharesHere), cx);
        if !held.is_empty() {
            break held;
        }
        assert!(begun_at.elapsed() < Duration::from_secs(10), "the service was not asked");
        std::thread::sleep(Duration::from_millis(15));
    };
    held.into_iter().for_each(|one| one.answer(weavr_client::Response::Error { code: "invalid_request".into() }, cx));
    assert!(begun(&fake).is_empty());
    let said = shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap());
    assert!(said.contains("Weavr cannot tell now with whom this workspace is shared."), "{said}");
}

/// The service can show the new terminal before it answers. Nobody knows yet that it is that of a mod.
#[gpui::test]
fn an_agent_of_a_mod_is_told_of_once(cx: &mut TestAppContext) {
    let home = Home::new("once");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    let ask = Start { agent: "codex".into(), workspace: API.into(), name: None, task: "look at the tests".into() };
    let from = a_call(&shell, cx);
    shell.update(cx, |s, cx| s.take_start("starter", from, ask, cx).unwrap());
    let held = fake.hold(|request| matches!(request, Request::StartAgent { .. }), cx);
    assert_eq!(held.len(), 1);
    let settle = |fake: &mut Fake, cx: &mut VisualTestContext| {
        for _ in 0..4 {
            fake.show(cx);
            cx.executor().advance_clock(Duration::from_secs(1));
            fake.run(cx);
        }
    };
    let notices = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect::<Vec<_>>())
    };
    let new = session(150, "codex", API);
    fake.look.sessions.push(new.clone());
    settle(&mut fake, cx);
    assert_eq!((notices(cx), fake.layout(API).tabs.len()), (Vec::<String>::new(), 1));
    let answer = || weavr_client::Response::Session { session: Box::new(new.clone()) };
    held.into_iter().for_each(|one| one.answer(answer(), cx));
    settle(&mut fake, cx);
    assert_eq!((notices(cx), fake.layout(API).tabs.len()), (vec!["The starter started an agent: codex.".to_owned()], 2));
}

/// What a mod may do is said as it is: the sentence follows the switches.
#[gpui::test]
fn what_a_mod_may_do_unseen_is_not_said_to_be_seen_first(cx: &mut TestAppContext) {
    let home = Home::new("said");
    let (_fake, shell, cx) = at_work(cx);
    home.a_mod("both", json!({"permissions": {"act": true, "send": true}}), "");
    open(&shell, &home.0, cx);
    turn_on(&shell, "both", cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_mods_page(window, cx);
        s.choose_mod(Some("both"), cx);
    });
    let first = ["You see every line first.", "You see each one first."];
    let unseen = ["You let its lines go without seeing them first.", "You let it do that without seeing each one first."];
    let is_said = |[lines, starts]: [bool; 2], cx: &mut VisualTestContext| {
        let page = told(cx);
        for (n, is_unseen) in [lines, starts].into_iter().enumerate() {
            assert_eq!((page.contains(first[n]), page.contains(unseen[n])), (!is_unseen, is_unseen), "{n}");
        }
    };
    let set = |lines: bool, starts: bool, cx: &mut VisualTestContext| {
        shell.update(cx, |s, cx| s.change_kept("both", cx, |kept| (kept.unasked, kept.starts_unasked) = (lines, starts)));
    };
    is_said([false, false], cx);
    set(true, false, cx);
    is_said([true, false], cx);
    set(false, true, cx);
    is_said([false, true], cx);
    set(true, true, cx);
    is_said([true, true], cx);
    // Off for all mods, each line is shown again.
    shell.update(cx, |s, cx| s.turn_unseen(false, cx));
    is_said([false, false], cx);
    shell.update(cx, |s, cx| s.turn_unseen(true, cx));
    is_said([true, true], cx);
    // A-1: turned off and on it asks again, and the window before that says so.
    shell.update_in(cx, |s, window, cx| {
        s.turn_mod("both", false, window, cx);
        s.turn_mod("both", true, window, cx);
    });
    is_said([false, false], cx);
    assert!(click_seen(cx, "Turn on"));
    assert_eq!(shell.read_with(cx, |s, _| (s.mods.kept("both").unasked, s.mods.kept("both").starts_unasked)), (false, false));
    // One that only wants more keeps what its owner chose for the rest.
    set(true, false, cx);
    home.a_mod("both", json!({"permissions": {"act": true, "send": true, "notify": true}}), "");
    shell.update_in(cx, |s, window, cx| {
        s.look_at_mods(window, cx);
        s.turn_mod("both", true, window, cx);
    });
    assert!(click_seen(cx, "Agree"));
    let kept = shell.read_with(cx, |s, _| s.mods.kept("both"));
    assert!(kept.agreed.notify && kept.unasked && !kept.starts_unasked, "{kept:?}");
}

/// What is installed is a list, a low row for each. Everything else about one is on a page of its own,
/// and from there it is one step back.
#[gpui::test]
fn what_is_installed_is_a_list_and_each_has_a_page(cx: &mut TestAppContext) {
    let home = Home::new("installed");
    let about = "Keeps what is still to do, for you and for whoever works here after you, in as many words as it takes.";
    let more = json!({"about": about, "panel": {"side": "right", "size": 300}, "permissions": {"send": true},
        "settings": [{"id": "large", "title": "Large", "kind": "switch", "default": false}]});
    let (_fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("notes", more, "");
    home.a_mod("other", json!({}), "");
    home.a_mod("worn", json!({"name": 5}), "");
    open(&shell, &home.0, cx);
    turn_on(&shell, "notes", cx);
    shell.update_in(cx, |s, window, cx| s.open_mods_page(window, cx));
    let is_list = |cx: &mut VisualTestContext| {
        let rows = ["notes", "other", "worn"].map(|id| place(cx, &format!("row {id}")).map(|row| f32::from(row.size.height)));
        let is_whole = place(cx, "button Back").is_none() && !seen(cx, "It may:") && !seen(cx, "Large");
        (rows.iter().all(Option::is_some) && is_whole).then(|| rows.map(Option::unwrap))
    };
    let heights = is_list(cx).expect("the list");
    assert!(heights[0] <= 60. && heights[1] <= 60., "{heights:?}");
    for id in ["notes", "worn"] {
        assert!(place(cx, &format!("settings {id}")).is_some());
    }

    press_on(cx, "settings notes");
    assert!(is_list(cx).is_none() && place(cx, "row other").is_none());
    assert!(["It may:", "Large", about, "Show its panel", "Show its buttons"].iter().all(|words| seen(cx, words)));
    // The second of two clicks was not meant for what is there now.
    let on = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| (s.mods.kept("notes").on, s.mods.kept("notes").unasked))
    };
    let unasked = "switch Lines for agents without asking";
    press_on(cx, "switch The notes");
    press_on(cx, unasked);
    assert_eq!(on(&shell, cx), (true, false));
    read_it(cx);
    press_on(cx, unasked);
    assert_eq!(on(&shell, cx), (true, true));
    press_on(cx, "switch Show its panel");
    assert!(shell.read_with(cx, |s, _| s.mods.kept("notes").hidden && s.overlay.is_some()));

    // Back by the key and by the button, to the row it came from, and the settings stay open.
    press(cx, "escape");
    assert!(is_list(cx).is_some());
    press(cx, "enter");
    assert!(seen(cx, "It may:"), "the keyboard is not where it was");
    read_it(cx);
    press_on(cx, "button Back");
    assert!(is_list(cx).is_some());

    // Turned on from its page, that is where it goes on. Whoever opens the settings anew sees the list.
    press_on(cx, "settings other");
    read_it(cx);
    press_on(cx, "switch The other");
    assert!(click_seen(cx, "Turn on"));
    assert!(seen(cx, "It may:") && shell.read_with(cx, |s, _| s.mods.kept("other").on));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Mods, window, cx));
    assert!(is_list(cx).is_some());

    // One that cannot be read has its page and can go.
    press_on(cx, "settings worn");
    assert!(place(cx, "button Open the folder").is_some() && place(cx, "button Remove").is_some());
    read_it(cx);
    press_on(cx, "button Remove");
    assert!(shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::RemoveMod(id)) if id == "worn")));
    assert!(click_seen(cx, "Remove"));
    assert!(place(cx, "row worn").is_none() && place(cx, "row notes").is_some());
    // Removed on its page, the list is there again.
    press_on(cx, "settings notes");
    cx.update(|window, cx| go_to(SharedString::from("mod remove").into(), window, cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert!(click_seen(cx, "Remove"));
    assert!(place(cx, "row notes").is_none() && place(cx, "row other").is_some());
    press(cx, "escape");
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
}

/// AC-6.
#[gpui::test]
fn no_more_than_three_agents_of_mods_are_open(cx: &mut TestAppContext) {
    let home = Home::new("three");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    for name in ["codex", "codex-2", "codex-3"] {
        begin(&mut fake, &shell, &format!("started {name}"), cx);
        fake.show(cx);
    }
    // Two of them are at work, and one is finished and was not read.
    fake.stage(&[(150, "working"), (151, "idle"), (152, "working")]);
    fake.show(cx);
    let enough = "3 agents that mods started are open, and no more may be";
    begin(&mut fake, &shell, enough, cx);
    let told = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| {
            s.messages.iter().map(|m| m.text.to_string()).filter(|m| m.contains("still open")).collect::<Vec<_>>()
        })
    };
    assert_eq!(told(cx), ["The starter wants to start an agent, but 3 that mods started are still open. Finished: codex-2."]);
    // Also with a yes, also when the app begins anew, and for one that goes on under a new id.
    unseen_starts(&shell, false, cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_mods(&home.0, window, cx);
        s.restart_mod("starter", cx);
    });
    until(&mut fake, &shell, cx, "the next app", |cx| seen(cx, "said nothing"));
    begin(&mut fake, &shell, enough, cx);
    fake.look.sessions.iter_mut().find(|s| s.id == id(151)).unwrap().id = id(160);
    let went = WentOn { old: id(151), alias: "codex-2".into(), new: Some(id(160)), refused: None };
    shell.update(cx, |s, cx| s.take_over(&[went], cx));
    fake.stage(&[(150, "working"), (160, "working"), (152, "working")]);
    fake.show(cx);
    shell.update(cx, |s, cx| s.restart_mod("starter", cx));
    until(&mut fake, &shell, cx, "the next start", |cx| seen(cx, "said nothing"));
    begin(&mut fake, &shell, enough, cx);
    assert_eq!(begun(&fake).len(), 3);
    // One whose agent is gone counts no more, although its terminal is there.
    fake.stage(&[(160, "working"), (152, "working")]);
    fake.show(cx);
    begin_asks(&mut fake, &shell, cx);
}

/// AC-6: nobody may slip through while the service is still starting another one.
#[gpui::test]
fn agents_start_one_after_the_other(cx: &mut TestAppContext) {
    let home = Home::new("in-turn");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    let ask = || Start { agent: "codex".into(), workspace: "shop-web".into(), name: None, task: "look at the tests".into() };
    let from = a_call(&shell, cx);
    shell.update(cx, |s, cx| (0..5).for_each(|_| s.take_start("starter", from, ask(), cx).unwrap()));
    for n in 1..=3 {
        let held = fake.hold(|request| matches!(request, Request::StartAgent { .. }), cx);
        assert_eq!((held.len(), begun(&fake).len()), (1, n));
        cx.executor().advance_clock(Duration::from_secs(2));
        fake.run(cx);
        assert_eq!(begun(&fake).len(), n, "another one began before the answer");
        held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
        cx.executor().advance_clock(Duration::from_secs(2));
    }
    // The other two hear that enough are open.
    for _ in 0..3 {
        fake.run(cx);
        cx.executor().advance_clock(Duration::from_secs(1));
    }
    assert_eq!((begun(&fake).len(), shell.read_with(cx, |s, _| s.mods.lines.len())), (3, 0));
}

/// AC-6.
#[gpui::test]
fn only_six_agents_an_hour_start_unseen(cx: &mut TestAppContext) {
    let home = Home::new("six");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    let there = fake.look.sessions.clone();
    for n in 0..6 {
        begin(&mut fake, &shell, "started codex", cx);
        assert_eq!(begun(&fake).len(), n + 1);
        // It ends, and the mod forgets what it said.
        fake.look.sessions.clone_from(&there);
        fake.show(cx);
        cx.executor().advance_clock(Duration::from_secs(20));
        fake.show(cx);
        shell.update(cx, |s, cx| s.restart_mod("starter", cx));
        until(&mut fake, &shell, cx, "the next start of the mod", |cx| seen(cx, "said nothing"));
    }
    begin(&mut fake, &shell, "no more than 6 agents an hour are started without being seen first", cx);
    let told = |s: &Shell| s.messages.iter().filter(|m| m.text.contains("more than 6 agents in an hour")).count();
    assert_eq!(shell.read_with(cx, |s, _| told(s)), 1);
    // What its owner sees first is not held back by that.
    unseen_starts(&shell, false, cx);
    begin_asks(&mut fake, &shell, cx);
    assert!(click_seen(cx, "Start"));
    until(&mut fake, &shell, cx, "the start", |cx| seen(cx, "said started codex"));
}

#[gpui::test]
fn an_agent_that_the_service_does_not_start_counts_for_nothing(cx: &mut TestAppContext) {
    let home = Home::new("refused");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    fake.refuse = Some("task_through_shell");
    begin(&mut fake, &shell, "the agent was not started: task_through_shell", cx);
    assert!(shell.read_with(cx, |s, _| s.mods.unseen.deeds.of("starter").count() == 0 && s.messages.is_empty()));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(home.0.join("mods-did.json")).unwrap()).unwrap();
    assert_eq!((&written["done"], &written["starts"], &written["started"]), (&json!([]), &json!([]), &json!([])));
}

/// V-2.
#[gpui::test]
fn a_start_that_cannot_be_noted_is_shown_first(cx: &mut TestAppContext) {
    let home = Home::new("unnoted");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    std::fs::create_dir_all(home.0.join("mods-did.json/x")).unwrap();
    begin_asks(&mut fake, &shell, cx);
    assert!(begun(&fake).is_empty());
}

/// S-1, S-3.
#[gpui::test]
fn a_mod_starts_only_what_is_there_and_only_where_weavr_lists_a_workspace(cx: &mut TestAppContext) {
    let home = Home::new("nowhere");
    let (mut fake, shell, cx) = starter(&home, cx);
    let take = |agent: &str, workspace: &str, name: Option<&str>, cx: &mut VisualTestContext| {
        let task = "look at the tests".to_owned();
        let ask = Start { agent: agent.into(), workspace: workspace.into(), name: name.map(str::to_owned), task };
        shell.update(cx, |s, cx| {
            cx.notify();
            s.take_start("starter", (0, 0), ask, cx)
        })
    };
    for (agent, workspace, name, why) in [
        ("cmd", "shop-web", None, "no such agent"),
        ("Codex", "shop-web", None, "no such agent"),
        ("codex", "shop", None, "no such workspace"),
        ("codex", "C:\\Windows", None, "no such workspace"),
        ("codex", "C:\\code\\shop-web\\..", None, "no such workspace"),
        ("codex", "", None, "no such workspace"),
        ("codex", "shop-web", Some("\u{7}//"), "the name"),
    ] {
        let refused = take(agent, workspace, name, cx).unwrap_err();
        assert!(refused.contains(why), "{agent} {workspace}: {refused}");
    }
    fake.look.workspaces.iter_mut().for_each(|w| w.title = Some("Shop".into()));
    fake.show(cx);
    assert!(take("codex", "Shop", None, cx).unwrap_err().contains("more than one"));
    // By its folder it is clear, and a name becomes one that a terminal can have.
    take("codex", WEB, Some("review #13"), cx).unwrap();
    assert!(click_seen(cx, "Start"));
    fake.run(cx);
    assert_eq!(begun(&fake)[0].0, "review-#13");
}

/// A mod may tell something every three seconds. Of what comes sooner the last one is told then.
#[gpui::test]
fn the_last_notice_within_three_seconds_is_shown_when_they_are_over(cx: &mut TestAppContext) {
    let home = Home::new("notices");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"let said = [];
        const tell = (what) => weavr.notify(what).then(() => said.push(what), (e) => said.push(`${what}: ${e.message}`));
        weavr.view(() => ui.column(ui.button("Tell three", () => { tell("one"); tell("two"); tell("three"); }),
            ui.button("Tell one", () => { tell("four"); }), ui.text(`said ${said.join(", ")}`)));"#;
    home.a_mod("teller", json!({"panel": {"side": "left"}, "permissions": {"notify": true}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "teller", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "said "));
    let told = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| s.messages.iter().rev().map(|m| m.text.to_string()).collect::<Vec<_>>())
    };
    assert!(click(cx, "Tell three"));
    let first = "said one, two: a later notice took its place";
    until(&mut fake, &shell, cx, "the first and the second", |cx| seen(cx, first));
    assert_eq!(told(cx), ["The teller: one"]);
    cx.executor().advance_clock(Duration::from_millis(2_900));
    fake.run(cx);
    assert_eq!(told(cx), ["The teller: one"], "the limit stays");
    cx.executor().advance_clock(Duration::from_millis(200));
    until(&mut fake, &shell, cx, "the last", |cx| seen(cx, &format!("{first}, three")));
    assert_eq!(told(cx).last().unwrap(), "The teller: three");
    // It counts as the others: the next one waits for it.
    let before = told(cx);
    assert!(click(cx, "Tell one"));
    for _ in 0..10 {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        fake.run(cx);
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(told(cx), before);
    // Nothing more comes from a mod that was turned off.
    shell.update_in(cx, |s, window, cx| s.turn_mod("teller", false, window, cx));
    cx.executor().advance_clock(Duration::from_millis(3_100));
    fake.run(cx);
    assert!(!told(cx).iter().any(|text| text.contains("four")), "{:?}", told(cx));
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

const CARDS: &str = r#"let did = "nothing"; let n = 0;
    const card = (name) => ui.column({ tip: `about ${name}`, press: () => { did = `into ${name}`; }, menu: [
        { title: "Not now", press: () => { did = "what is off"; }, off: true },
        { title: "Copy", press: () => { did = `copy ${name}`; weavr.copy(name).catch(() => { did = "no press"; }); } },
        { title: "Throw away", press: () => { did = `away ${name}`; }, danger: true },
    ] }, ui.text(name));
    setInterval(() => { n += 1; }, 1000);
    weavr.view(() => ui.column({ gap: 8 }, ui.text(`did ${did}`), ui.text(`n ${n}`), card("first card"), card("second card"),
        ui.row({ menu: [{ title: "Only this", press: () => { did = "only this"; } }] }, ui.text("no press")), ui.row({ menu: [] }, ui.text("no menu"))));"#;

fn right_click_on(cx: &mut VisualTestContext, words: &str) {
    let place = cx.debug_bounds(format!("words {words}").leak()).unwrap().center();
    right_click(cx, place);
}

fn click_row(cx: &mut VisualTestContext, words: &str) {
    let place = cx.debug_bounds(format!("cut {words}").leak()).unwrap().center();
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
}

/// What the open menu is of, and which of its rows is marked.
fn menu(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(String, usize)> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { title, chosen, .. }) => Some((title.to_string(), *chosen)),
        _ => None,
    })
}

/// `mods-4` AC-6.
#[gpui::test]
fn a_part_of_a_panel_has_a_menu_for_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let home = Home::new("menu");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("cards", json!({"panel": {"side": "right"}}), CARDS);
    open(&shell, &home.0, cx);
    turn_on(&shell, "cards", cx);
    until(&mut fake, &shell, cx, "the cards", |cx| seen(cx, "did nothing"));
    // To look at it does nothing, and the first row that can be chosen is marked.
    right_click_on(cx, "second card");
    assert_eq!(menu(&shell, cx), Some(("second card".to_owned(), 1)));
    press(cx, "escape");
    assert!(menu(&shell, cx).is_none());
    // However long it is open.
    right_click_on(cx, "second card");
    until(&mut fake, &shell, cx, "the panel to go on", |cx| seen(cx, "n 3"));
    assert!(seen(cx, "did nothing"));
    press(cx, "enter");
    until(&mut fake, &shell, cx, "the copy", |cx| seen(cx, "did copy second card"));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("second card"));
    // What is off stays open and does nothing.
    right_click_on(cx, "first card");
    click_row(cx, "Not now");
    assert!(menu(&shell, cx).is_some());
    click_row(cx, "Throw away");
    until(&mut fake, &shell, cx, "the row", |cx| seen(cx, "did away first card"));
    // What is said about it after a moment does not come over its menu.
    let card = cx.debug_bounds("words first card").unwrap().center();
    cx.simulate_mouse_move(card, None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(seen(cx, "about first card"));
    cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
    cx.simulate_mouse_move(card, None, Modifiers::default());
    right_click_on(cx, "first card");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(menu(&shell, cx).is_some() && !seen(cx, "about first card"));
    press(cx, "escape");
    // One without rows opens nothing.
    right_click_on(cx, "no menu");
    assert!(menu(&shell, cx).is_none());
    // The keyboard gets to a part that has only a menu, too.
    for (part, key, title) in [("mod cards 3", "menu", "second card"), ("mod cards 4", "shift-f10", "no press")] {
        cx.update(|window, cx| go_to(SharedString::from(part).into(), window, cx));
        fake.run(cx);
        press(cx, key);
        assert_eq!(menu(&shell, cx).map(|(title, _)| title).as_deref(), Some(title), "{key}");
        let (menu, card) = (cx.debug_bounds("over").unwrap(), cx.debug_bounds(format!("words {title}").leak()).unwrap());
        assert!(menu.left() < card.right() && menu.right() > card.left(), "it opens somewhere else: {menu:?} {card:?}");
        press(cx, "escape");
    }
}

/// A mod in a window over the terminals: the menu lies over that window and leaves it there.
#[gpui::test]
fn the_window_of_a_mod_is_there_after_a_menu_in_it(cx: &mut TestAppContext) {
    let home = Home::new("menu-over");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("cards", json!({"panel": {"side": "window"}}), CARDS);
    open(&shell, &home.0, cx);
    turn_on(&shell, "cards", cx);
    shell.update_in(cx, |s, window, cx| s.show_panel("cards", true, window, cx));
    until(&mut fake, &shell, cx, "the cards", |cx| seen(cx, "did nothing"));
    let is_there =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::Mod(id)) if id == "cards"));
    let before = cx.debug_bounds("words first card");
    right_click_on(cx, "first card");
    assert_eq!(menu(&shell, cx).map(|(title, _)| title).as_deref(), Some("first card"));
    assert_eq!(cx.debug_bounds("words first card"), before, "the window is still seen below");
    press(cx, "escape");
    assert!(is_there(cx));
    right_click_on(cx, "first card");
    // Beside the menu a press only leaves it.
    let beside = cx.debug_bounds("words second card").unwrap().center() + point(px(-20.), px(200.));
    cx.simulate_click(beside, Modifiers::default());
    cx.run_until_parked();
    assert!(is_there(cx));
    right_click_on(cx, "first card");
    click_row(cx, "Copy");
    assert!(is_there(cx));
    until(&mut fake, &shell, cx, "the copy", |cx| seen(cx, "did copy first card"));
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

/// `arrange-4` AC-4: at each side, also with larger text. Only a line moves before it is let go, and
/// Escape and a lost focus put it back.
#[gpui::test]
fn ac_4_the_edge_of_a_panel_sends_new_sizes_once(cx: &mut TestAppContext) {
    let sides = [("left", (90., 0.)), ("right", (-90., 0.)), ("top", (0., 90.)), ("bottom", (0., -90.))];
    for (side, way, scale) in sides.into_iter().flat_map(|(side, way)| [(side, way, 1.), (side, way, 1.25)]) {
        let home = Home::new(&format!("once-{side}"));
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_work(&mut cx);
        cx.simulate_resize(size(px(1500.), px(900.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        home.a_mod("wide", json!({"panel": {"side": side, "size": 200}}), r#"weavr.view(() => ui.text("here"));"#);
        open(&shell, &home.0, cx);
        turn_on(&shell, "wide", cx);
        until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "here"));
        let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
        let (before, place) = (sizes(&fake), cx.debug_bounds("panel wide").unwrap());
        let edge = cx.debug_bounds("edge of wide").unwrap().center();
        let way = point(px(way.0), px(way.1));
        for ends in ["escape", "focus", "let go"] {
            cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
            for part in [0.3, 0.6, 1.] {
                cx.simulate_mouse_move(edge + way * part, MouseButton::Left, Modifiers::default());
                fake.run(cx);
                assert_eq!((sizes(&fake), cx.debug_bounds("panel wide")), (before, Some(place)), "{side}");
                let line = cx.debug_bounds("held line").unwrap().center() - (edge + way * part);
                let beside = if way.x == px(0.) { line.y } else { line.x };
                assert!(beside.abs() < px(4.), "{side}: {beside:?}");
            }
            match ends {
                "escape" => press(cx, "escape"),
                "focus" => cx.deactivate_window(),
                _ => {}
            }
            cx.simulate_mouse_up(edge + way, MouseButton::Left, Modifiers::default());
            cx.update(|window, _| window.activate_window());
            fake.run(cx);
            if ends != "let go" {
                assert_eq!((sizes(&fake), cx.debug_bounds("panel wide")), (before, Some(place)), "{side}");
                assert_eq!(shell.read_with(cx, |s, _| s.mods.kept("wide").size), None);
            }
        }
        let after = sizes(&fake);
        assert!(after[0] <= before[0] + 1 && after[1] <= before[1] + 1 && after != before, "{side}: {before:?} {after:?}");
        assert_eq!(fake.count(|r| matches!(r, Request::SaveLayout { .. })), 0);
        let now = cx.debug_bounds("panel wide").unwrap();
        let grown = (now.size.width - place.size.width) + (now.size.height - place.size.height);
        assert!((grown - px(90.)).abs() < px(4.), "{side}: {grown:?}");
    }
}

/// With `many` choices beside a button that says how often it was drawn.
const CHOOSER: &str = r#"let is = "shop-2"; let gone = false;
weavr.on("command", () => { gone = true; });
const choices = Array.from({ length: MANY }, (_, n) => ({ id: `shop-${n}`, title: `example/shop-${n}` }));
weavr.view(() => ui.column(ui.text(`of ${is}`),
    !gone && ui.choice("of", { label: "Repository", value: is, choices, change: (id) => { is = id; } })));"#;

fn chooser<'a>(home: &Home, many: usize, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let wants = json!({"panel": {"side": "right"}, "commands": [{"id": "go", "title": "Go"}]});
    home.a_mod("chooser", wants, &CHOOSER.replace("MANY", &many.to_string()));
    open(&shell, &home.0, cx);
    turn_on(&shell, "chooser", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "of shop-2"));
    fake.typed(1);
    (fake, shell, cx)
}

fn there(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn one_of_a_few_is_chosen_with_the_keyboard_or_the_pointer(cx: &mut TestAppContext) {
    let home = Home::new("few");
    let (mut fake, shell, cx) = chooser(&home, 5, cx);
    let says = told(cx);
    assert!(says.contains("Repository") && says.contains("example/shop-2") && says.contains("ComboBox"), "{says}");
    assert!(!there(cx, "choices"));
    // With the keyboard: the one that is chosen is marked, and nothing goes into the terminal.
    cx.update(|window, cx| go_to(SharedString::from("choice of chooser: of").into(), window, cx));
    press(cx, "enter");
    assert!(there(cx, "choices") && there(cx, "one shop-4") && !there(cx, "field Repository"));
    assert!(told(cx).contains("ListBoxOption"));
    press(cx, "down");
    press(cx, "space");
    until(&mut fake, &shell, cx, "the next one", |cx| seen(cx, "of shop-3"));
    assert!(!there(cx, "choices"));
    // The keyboard is where it was, so Enter opens it again; Esc and a press beside it change nothing.
    press(cx, "enter");
    press(cx, "home");
    press(cx, "escape");
    assert!(!there(cx, "choices"));
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    cx.simulate_click(point(px(300.), px(500.)), Modifiers::default());
    assert!(!there(cx, "choices") && seen(cx, "of shop-3"));
    // With the pointer.
    assert!(click_on(cx, "choose of") && click_on(cx, "one shop-0"));
    until(&mut fake, &shell, cx, "the first one", |cx| seen(cx, "of shop-0"));
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn one_of_many_is_found_by_typing(cx: &mut TestAppContext) {
    let home = Home::new("many");
    let (mut fake, shell, cx) = chooser(&home, 200, cx);
    assert!(click_on(cx, "choose of") && there(cx, "field Repository"));
    cx.simulate_input("shop 17");
    assert!(there(cx, "one shop-17") && there(cx, "one shop-170") && !there(cx, "one shop-3"));
    press(cx, "down");
    press(cx, "up");
    press(cx, "enter");
    until(&mut fake, &shell, cx, "what was found", |cx| seen(cx, "of shop-17"));
    // The keyboard is on the part again, as after a press on any button. What fits nothing chooses
    // nothing.
    press(cx, "enter");
    assert!(there(cx, "choices"));
    cx.simulate_input("nowhere");
    press(cx, "enter");
    assert!(there(cx, "choices") && seen(cx, "Nothing fits.") && seen(cx, "of shop-17"));
    // Tab leaves it, and what is typed then goes nowhere it should not.
    press(cx, "tab");
    assert!(!there(cx, "choices"));
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn a_list_goes_with_what_it_opened_from(cx: &mut TestAppContext) {
    let home = Home::new("goes");
    let (mut fake, shell, cx) = chooser(&home, 20, cx);
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    assert!(!there(cx, "choices"));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    // The panel is hidden, and comes back without the list.
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    shell.update_in(cx, |s, window, cx| s.show_panel("chooser", false, window, cx));
    assert!(!there(cx, "choices"));
    shell.update_in(cx, |s, window, cx| s.show_panel("chooser", true, window, cx));
    assert!(there(cx, "choose of") && !there(cx, "choices"));
    // The mod shows it no more, and what is typed goes to the terminal again.
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    shell.update(cx, |s, cx| s.command_mod("chooser", "go", cx));
    until(&mut fake, &shell, cx, "a view without it", |cx| !there(cx, "choose of"));
    assert!(!there(cx, "choices"));
    fake.typed(1);
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
}

/// In a small window it is over the panel that lies over the terminals, and Esc closes only it.
#[gpui::test]
fn a_list_opens_over_a_panel_that_lies_over_the_terminals(cx: &mut TestAppContext) {
    let home = Home::new("over");
    let (mut fake, shell, cx) = chooser(&home, 40, cx);
    cx.simulate_resize(size(px(630.), px(500.)));
    shell.update_in(cx, |s, window, cx| s.show_panel("chooser", true, window, cx));
    fake.run(cx);
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    let (list, window) = (cx.debug_bounds("choices").unwrap(), cx.update(|window, _| window.viewport_size()));
    assert!(list.top() >= px(0.) && list.bottom() <= window.height && list.right() <= window.width, "{list:?}");
    press(cx, "escape");
    assert!(!there(cx, "choices") && there(cx, "choose of"));
    assert!(click_on(cx, "choose of") && click_on(cx, "one shop-1"));
    until(&mut fake, &shell, cx, "the other one", |cx| seen(cx, "of shop-1"));
    assert!(there(cx, "choose of"));
}

/// Many of a list, by a mod that says each list it was given, and one with rows that say more.
const SEVERAL: &str = r##"let is = ["shop-2"]; let who = "t1"; let calls = 0; let slow = false; let most = 99;
weavr.on("command", (id) => { if (id === "slow") slow = true; else most = 2; });
const choices = Array.from({ length: MANY }, (_, n) => ({ id: `shop-${n}`, title: `example/shop-${n}` }));
const labels = [{ id: "bug", title: "bug", colour: "#d73a4a" }, { id: "docs", title: "docs", colour: "screen" }];
const agents = [
    { id: "t1", title: "refunds", group: "shop", about: "Demo Agent", state: "waiting" },
    { id: "t2", title: "receipts", group: "till", about: "Other Agent" },
    { id: "any", title: "Any agent" },
    { id: "t3", title: "search", group: "shop", about: "Demo Agent", state: "working" },
];
let labelled = ["docs"];
weavr.view(() => ui.column({ gap: 8 }, ui.text(`of ${is.join("+") || "none"}`), ui.text(`calls ${calls}`), ui.text(`who ${who}`),
    ui.choice("of", { many: true, label: "Repositories", value: is, choices, change: (ids) => {
        calls += 1;
        if (ids.length <= most) is = ids;
        weavr.open("https://example.com").then(() => { calls += 100; }, () => { calls += 1000; });
    } }),
    ui.choice("who", { label: "Who does it", value: who, choices: agents, change: (id) => { who = id; } }),
    ui.choice("labels", { many: true, label: "Labels", value: labelled, choices: labels, change: (ids) => { labelled = ids; } })));"##;

fn several<'a>(home: &Home, many: usize, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let wants = json!({"panel": {"side": "right"}, "commands": [{"id": "few", "title": "Few"}]});
    home.a_mod("several", wants, &SEVERAL.replace("MANY", &many.to_string()));
    open(&shell, &home.0, cx);
    turn_on(&shell, "several", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "of shop-2"));
    fake.typed(1);
    (fake, shell, cx)
}

/// `mods-5` C-1 to C-6.
#[gpui::test]
fn several_of_a_list_are_ticked_while_it_stays_open(cx: &mut TestAppContext) {
    let home = Home::new("several");
    let (mut fake, shell, cx) = several(&home, 5, cx);
    let says = told(cx);
    assert!(says.contains("1 chosen: example/shop-2") && says.contains("ComboBox"), "{says}");
    assert!(click_on(cx, "choose of") && there(cx, "ticked shop-2") && !there(cx, "ticked shop-0"));
    assert!(!there(cx, "field Repositories"));
    // What is said beside the pointer does not lie over the list.
    press(cx, "escape");
    let part = place(cx, "choose of").unwrap().center();
    cx.simulate_mouse_move(part, None, Modifiers::default());
    wait(cx, 1_000);
    assert!(seen(cx, "Repositories: example/shop-2"));
    cx.simulate_mouse_move(point(px(300.), px(500.)), None, Modifiers::default());
    wait(cx, 1_000);
    cx.simulate_mouse_move(part, None, Modifiers::default());
    wait(cx, 150);
    assert!(click_on(cx, "choose of"));
    wait(cx, 1_000);
    assert!(there(cx, "choices") && !seen(cx, "Repositories: example/shop-2"));
    // Two at once: the second does not wait for the answer to the first. Below, each wait is for all
    // that the mod shows: a press on what it showed two views ago is for nobody.
    assert!(click_on(cx, "one shop-4") && click_on(cx, "one shop-0"));
    assert!(there(cx, "choices") && there(cx, "ticked shop-4") && there(cx, "ticked shop-0"));
    until(&mut fake, &shell, cx, "all three", |cx| seen(cx, "of shop-0+shop-2+shop-4") && seen(cx, "calls 202"));
    // The keyboard goes on from there. To take one away is a tick too.
    press(cx, "down");
    press(cx, "space");
    press(cx, "down");
    press(cx, "enter");
    until(&mut fake, &shell, cx, "one more and one less", |cx| seen(cx, "of shop-0+shop-1+shop-4") && seen(cx, "calls 404"));
    assert!(there(cx, "choices"));
    press(cx, "escape");
    assert!(!there(cx, "choices") && there(cx, "cut example/shop-0, example/shop-1, example/shop-4"));
    assert!(told(cx).contains("3 chosen: "));
    assert!(click_on(cx, "choose of") && there(cx, "choices"));
    cx.simulate_click(point(px(300.), px(500.)), Modifiers::default());
    assert!(!there(cx, "choices"));
    // None is chosen: the label says what it is about.
    assert!(click_on(cx, "choose of"));
    for id in ["one shop-0", "one shop-1", "one shop-4"] {
        assert!(click_on(cx, id));
    }
    until(&mut fake, &shell, cx, "none", |cx| seen(cx, "of none"));
    press(cx, "escape");
    assert!(there(cx, "cut Repositories") && told(cx).contains("0 chosen"));
    assert_eq!(fake.typed(1), "");
}

/// `mods-5` C-3: what the mod makes of a tick is what is seen in the end.
#[gpui::test]
fn a_tick_that_the_mod_does_not_take_goes(cx: &mut TestAppContext) {
    let home = Home::new("refused");
    let (mut fake, shell, cx) = several(&home, 5, cx);
    shell.update(cx, |s, cx| s.command_mod("several", "few", cx));
    assert!(click_on(cx, "choose of") && click_on(cx, "one shop-3"));
    // A tick counts as a press of its owner: what needs one was allowed.
    until(&mut fake, &shell, cx, "two", |cx| seen(cx, "of shop-2+shop-3") && seen(cx, "calls 101"));
    wait(cx, 1_000);
    assert!(click_on(cx, "one shop-4") && there(cx, "ticked shop-4"));
    until(&mut fake, &shell, cx, "its answer", |cx| seen(cx, "calls 202"));
    wait(cx, 1_000);
    assert!(!there(cx, "ticked shop-4") && there(cx, "ticked shop-3") && seen(cx, "of shop-2+shop-3"));
}

/// `mods-5` C-4: found by typing, ticked, and found again; what is hidden meanwhile stays chosen.
#[gpui::test]
fn several_of_many_are_found_by_typing(cx: &mut TestAppContext) {
    let home = Home::new("several-many");
    let (mut fake, shell, cx) = several(&home, 40, cx);
    assert!(click_on(cx, "choose of") && there(cx, "field Repositories"));
    cx.simulate_input("shop-17");
    press(cx, "enter");
    until(&mut fake, &shell, cx, "the found one", |cx| seen(cx, "of shop-2+shop-17"));
    assert!(there(cx, "choices") && there(cx, "ticked shop-17") && !there(cx, "one shop-2"));
    assert!(told(cx).contains("example/shop-17: chosen"));
    press(cx, "enter");
    until(&mut fake, &shell, cx, "it is taken away", |cx| seen(cx, "of shop-2"));
    assert!(told(cx).contains("example/shop-17: not chosen"));
    press(cx, "tab");
    assert!(!there(cx, "choices"));
    assert_eq!(fake.typed(1), "");
}

/// `mods-5` R-1 to R-5.
#[gpui::test]
fn the_rows_of_a_choice_stand_in_groups_and_say_more(cx: &mut TestAppContext) {
    let home = Home::new("rows");
    let (mut fake, shell, cx) = several(&home, 5, cx);
    assert!(click_on(cx, "choose who") && there(cx, "group shop") && there(cx, "group till"));
    let top = |cx: &mut VisualTestContext, of: &str| cx.debug_bounds(of.to_owned().leak()).unwrap().top();
    let order = ["one any", "group shop", "one t1", "one t3", "group till", "one t2"].map(|of| top(cx, of));
    assert!(order.is_sorted(), "{order:?}");
    assert!(there(cx, "cut Demo Agent") && there(cx, "sign waiting") && there(cx, "sign working"));
    assert!(told(cx).contains("refunds, waiting for you, Demo Agent"), "{}", told(cx));
    // The arrows pass the headings, and a press on one does nothing.
    assert!(click_on(cx, "group till") && there(cx, "choices"));
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    until(&mut fake, &shell, cx, "the one below the heading", |cx| seen(cx, "who t2"));
    // A dot has its colour before the title, also where it is closed.
    assert!(there(cx, "dot docs") && !there(cx, "dot bug"));
    assert!(click_on(cx, "choose labels") && there(cx, "dot bug"));
    let (dot, title) = (cx.debug_bounds("dot bug").unwrap(), cx.debug_bounds("cut bug").unwrap());
    assert!(dot.right() <= title.left() && dot.size.width == dot.size.height, "{dot:?} {title:?}");
    assert!(click_on(cx, "one bug"));
    press(cx, "escape");
    until(&mut fake, &shell, cx, "both", |cx| there(cx, "dot bug") && there(cx, "dot docs"));
}

/// Steps that can be put in another order, more than there is room for, below something else.
const STEPS: &str = r#"let steps = Array.from({ length: MANY }, (_, n) => `step ${n}`); let calls = 0; let n = 0; let other = 0; let allowed = 0;
weavr.on("command", (id) => { if (id === "less") steps.pop(); else n += 1; });
const step = (name, i) => ui.column({ pad: 10, border: "line", radius: 6, press: () => { other += 1; } }, ui.text(name),
    ui.choice(`of ${name}`, { label: `Of ${name}`, choices: [{ id: "a" }], change: () => {} }), i === 1 && ui.text("more in the second"));
weavr.view(() => ui.scroll({ pad: 12, gap: 8 }, ui.text(`now ${steps.slice(0, 4).join("+")}`), ui.text(`calls ${calls} ${allowed}`), ui.text(`n ${n} ${other}`),
    ui.column({ press: () => { other += 1; } }, ui.column({ gap: 8, order: (from, to) => {
        calls += 1;
        steps.splice(to, 0, ...steps.splice(from, 1));
        weavr.copy(`${from} ${to}`).then(() => { allowed += 1; });
    } }, false, steps.map(step)))));"#;

fn steps<'a>(
    home: &Home,
    many: usize,
    side: &str,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let commands = json!([{"id": "less", "title": "Less"}, {"id": "go", "title": "Go"}]);
    let wants = json!({"panel": {"side": side}, "commands": commands});
    home.a_mod("steps", wants, &STEPS.replace("MANY", &many.to_string()));
    open(&shell, &home.0, cx);
    turn_on(&shell, "steps", cx);
    if side == "window" {
        shell.update_in(cx, |s, window, cx| s.show_panel("steps", true, window, cx));
    }
    until(&mut fake, &shell, cx, "the steps", |cx| seen(cx, "calls 0 0"));
    fake.typed(1);
    (fake, shell, cx)
}

fn handle(n: usize, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    place(cx, &format!("handle {n}")).unwrap_or_else(|| panic!("no handle {n}")).center()
}

/// A point near the end of that step, or near its beginning.
fn beside_step(n: usize, end: bool, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let (step, x) = (place(cx, &format!("ordered {n}")).unwrap(), handle(n, cx).x);
    point(x, if end { step.bottom() - px(3.) } else { step.top() + px(3.) })
}

/// `mods-5` O-3 to O-6.
#[gpui::test]
fn what_is_in_a_column_is_dragged_to_another_place(cx: &mut TestAppContext) {
    for side in ["right", "window"] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("order-{side}"));
        let (mut fake, shell, cx) = steps(&home, 4, side, &mut cx);
        // The handle stands before each one, at its start.
        let (hold, first) = (place(cx, "handle 0").unwrap(), place(cx, "words step 0").unwrap());
        assert!(hold.right() <= first.left() && there(cx, "handle 3") && !there(cx, "handle 4"), "{side}");
        // Down over two: a line shows where it lands, and it lands there.
        let to = beside_step(2, true, cx);
        take_at(handle(0, cx), cx);
        pull_to(handle(0, cx) + point(px(0.), px(2.)), cx);
        assert!(!there(cx, "drop mark"), "that is no more than a press");
        pull_to(to, cx);
        let (mark, below) = (place(cx, "drop mark").unwrap(), place(cx, "ordered 3").unwrap());
        assert!(mark.bottom() <= below.top() + px(1.) && mark.top() >= place(cx, "ordered 2").unwrap().bottom() - px(1.));
        assert!(there(cx, "carried name"));
        let_go(to, &mut fake, cx);
        until(&mut fake, &shell, cx, "the new order", |cx| seen(cx, "now step 1+step 2+step 0+step 3") && seen(cx, "calls 1 1"));
        assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("0 2"), "it counts as a press");
        assert!(!there(cx, "drop mark") && told(cx).contains("step 0 is now 3 of 4"));
        // Up to the first place, and to the last.
        let (from, to) = (handle(2, cx), beside_step(0, false, cx));
        take_at(from, cx);
        pull_to(to, cx);
        let_go(to, &mut fake, cx);
        until(&mut fake, &shell, cx, "back", |cx| seen(cx, "now step 0+step 1+step 2+step 3") && seen(cx, "calls 2 2"));
        let (from, to) = (handle(1, cx), beside_step(3, true, cx));
        take_at(from, cx);
        pull_to(to, cx);
        let_go(to, &mut fake, cx);
        until(&mut fake, &shell, cx, "last", |cx| seen(cx, "now step 0+step 2+step 3+step 1") && seen(cx, "calls 3 3"));
        // The part itself was not pressed by any of it.
        assert!(seen(cx, "n 0 0"));
        assert_eq!(fake.typed(1), "");
    }
}

/// `mods-5` O-4, O-7: nothing is called where nothing changes, or where nobody can tell what is meant.
#[gpui::test]
fn what_is_not_put_anywhere_stays_in_its_order(cx: &mut TestAppContext) {
    let home = Home::new("order-stays");
    let (mut fake, shell, cx) = steps(&home, 4, "right", cx);
    let quiet = |fake: &mut Fake, cx: &mut VisualTestContext, why: &str| {
        for _ in 0..5 {
            shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
            fake.run(cx);
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(seen(cx, "n 0 0") || seen(cx, "n 1 0"), "{why}: the part around it was pressed");
        assert!(seen(cx, "calls 0 0") && !there(cx, "drop mark") && shell.read_with(cx, |s, _| s.drag.is_none()), "{why}");
    };
    let (from, own, below) = (handle(1, cx), beside_step(1, true, cx), beside_step(2, false, cx));
    for (to, why) in [
        (from, "a press"),
        (own, "its own place"),
        (below, "still its own place"),
        (point(px(400.), below.y), "beside the panel"),
    ] {
        take_at(from, cx);
        pull_to(from + point(px(0.), px(90.)), cx);
        pull_to(to, cx);
        assert!(!there(cx, "drop mark"), "{why}");
        let_go(to, &mut fake, cx);
        quiet(&mut fake, cx, why);
    }
    take_at(from, cx);
    let_go(from, &mut fake, cx);
    quiet(&mut fake, cx, "a press without moving");
    let last = beside_step(3, true, cx);
    take_at(from, cx);
    pull_to(last, cx);
    assert!(there(cx, "drop mark"));
    press(cx, "escape");
    let_go(last, &mut fake, cx);
    quiet(&mut fake, cx, "Esc");
    assert!(told(cx).contains("step 1 is back in its place"));
    // Let go outside of the window, where nobody saw it.
    take_at(from, cx);
    pull_to(last, cx);
    cx.simulate_mouse_move(last, None, Modifiers::default());
    quiet(&mut fake, cx, "let go outside");
    // A view that comes meanwhile changes nothing, if it has the same things in it.
    take_at(from, cx);
    pull_to(last, cx);
    shell.update(cx, |s, cx| s.command_mod("steps", "go", cx));
    until(&mut fake, &shell, cx, "another view", |cx| seen(cx, "n 1 0"));
    assert!(there(cx, "drop mark"));
    shell.update(cx, |s, cx| s.command_mod("steps", "less", cx));
    until(&mut fake, &shell, cx, "one less", |cx| !there(cx, "handle 3"));
    let_go(last, &mut fake, cx);
    quiet(&mut fake, cx, "one less");
    // The panel goes with something in hand.
    take_at(from, cx);
    pull_to(from + point(px(0.), px(60.)), cx);
    assert!(there(cx, "carried name"));
    shell.update_in(cx, |s, window, cx| s.show_panel("steps", false, window, cx));
    assert!(!there(cx, "carried name"));
    let_go(from + point(px(0.), px(60.)), &mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.show_panel("steps", true, window, cx));
    quiet(&mut fake, cx, "the panel was hidden");
}

/// `mods-5` O-8.
#[gpui::test]
fn what_is_in_a_column_is_moved_with_the_keyboard(cx: &mut TestAppContext) {
    let home = Home::new("order-keys");
    let (mut fake, shell, cx) = steps(&home, 4, "right", cx);
    assert!(told(cx).contains("Move step 0, 1 of 4"), "{}", told(cx));
    cx.update(|window, cx| go_to(SharedString::from("order of steps: 0 0").into(), window, cx));
    // Both at once: the keyboard goes along, so it is the same one that is moved twice.
    press(cx, "alt-down");
    press(cx, "alt-down");
    until(&mut fake, &shell, cx, "two places on", |cx| seen(cx, "now step 1+step 2+step 0+step 3") && seen(cx, "calls 2 2"));
    press(cx, "alt-up");
    until(&mut fake, &shell, cx, "one back", |cx| seen(cx, "now step 1+step 0+step 2+step 3") && seen(cx, "calls 3 3"));
    assert!(told(cx).contains("step 0 is now 2 of 4"));
    // At the end there is nothing further, and other keys do nothing here.
    press(cx, "alt-up");
    until(&mut fake, &shell, cx, "the first", |cx| seen(cx, "now step 0+step 1+step 2+step 3") && seen(cx, "calls 4 4"));
    for key in ["alt-up", "up", "down", "enter", "space", "ctrl-alt-shift-x"] {
        press(cx, key);
    }
    shell.update(cx, |s, cx| s.command_mod("steps", "go", cx));
    until(&mut fake, &shell, cx, "a view after it", |cx| seen(cx, "n 1 0"));
    assert!(seen(cx, "calls 4 4"));
    assert_eq!(fake.typed(1), "");
}

/// `mods-5` O-9: near an end of the panel it scrolls, and with the keyboard what is moved stays in sight.
#[gpui::test]
fn a_long_panel_scrolls_while_something_is_dragged(cx: &mut TestAppContext) {
    let home = Home::new("order-long");
    let (mut fake, shell, cx) = steps(&home, 16, "right", cx);
    let body = place(cx, "body of steps").unwrap();
    let last = |cx: &mut VisualTestContext| place(cx, "ordered 15").unwrap().bottom();
    assert!(last(cx) > body.bottom() + px(300.));
    let end = point(handle(0, cx).x, body.bottom() - px(4.));
    take_at(handle(0, cx), cx);
    pull_to(end, cx);
    for _ in 0..400 {
        if last(cx) <= body.bottom() {
            break;
        }
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
    }
    assert!(last(cx) <= body.bottom(), "{:?} {body:?}", last(cx));
    let_go(end, &mut fake, cx);
    until(&mut fake, &shell, cx, "the end", |cx| seen(cx, "now step 1+step 2+step 3+step 4"));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("0 15"));
    // From there on with the keyboard, back up to what is out of sight.
    let at = "order of steps: 0 1";
    cx.update(|window, cx| go_to(SharedString::from(at).into(), window, cx));
    cx.run_until_parked();
    let seen_one = place(cx, "handle 1").unwrap();
    assert!(seen_one.top() >= body.top() && seen_one.bottom() <= body.bottom(), "{seen_one:?} {body:?}");
}

#[gpui::test]
fn a_picture_says_its_words(cx: &mut TestAppContext) {
    let home = Home::new("picture");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"weavr.view(() => ui.column(
        ui.row(ui.icon("merged", { label: "Merged" }), ui.icon("sparkle"), ui.text("after it")),
        ui.ring([{ value: 3, label: "Passed", colour: "working" }, { value: 1, label: "Failed", colour: "danger" }], { size: 80, text: "3/4" }),
        ui.ring([]), ui.ring([{ value: 1 }]),
        ui.bars([{ value: 4, label: "Mon" }, { value: 0, label: "Tue" }], { height: 40 })));"#;
    home.a_mod("pictures", json!({"panel": {"side": "right"}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "pictures", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "after it"));
    let says = told(cx);
    for words in ["\"Merged\"", "3/4, Passed: 3, Failed: 1", "Mon: 4, Tue: 0"] {
        assert!(says.contains(words), "{words}: {says}");
    }
    let ring = cx.debug_bounds("ring 3/4").unwrap();
    assert_eq!((ring.size.width, ring.size.height), (px(80.), px(80.)));
    let bars = ["bar Mon: 4", "bar Tue: 0"].map(|bar| cx.debug_bounds(bar).unwrap());
    assert!(bars[0].size == bars[1].size && bars[0].right() < bars[1].left(), "{bars:?}");
    assert!(seen(cx, "3/4") || cx.debug_bounds("cut 3/4").is_some());
    let said = shell.read_with(cx, |s, _| s.mods.get("pictures").unwrap().said.clone());
    assert!(said.len() == 1 && said[0].contains("`sparkle`"), "{said:?}");
}

/// Its owner reads which version it needs, and it does not start.
#[gpui::test]
fn a_mod_for_a_later_app_says_so_and_does_not_start(cx: &mut TestAppContext) {
    let home = Home::new("needs");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    let later = json!({"panel": {"side": "right"}, "needs": "900.0.1", "permissions": {"fly": true}});
    home.a_mod("later", later, r#"weavr.view(() => ui.text("here"));"#);
    open(&shell, &home.0, cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Mods, window, cx));
    fake.run(cx);
    assert!(seen(cx, "It needs a newer Weavr app, 900.0.1 or later. Update Weavr, then try again."));
    shell.update_in(cx, |s, window, cx| s.turn_mod("later", true, window, cx));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| !s.mods.get("later").unwrap().runs() && !matches!(s.overlay, Some(Overlay::Permit(_)))));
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

/// Installs what is at `place` on the made-up GitHub, at the commit that is called this.
fn install(shell: &Entity<Shell>, place: &str, commit: char, cx: &mut VisualTestContext) {
    let source = Source::read(&format!("{place}@{}", commit.to_string().repeat(40))).unwrap();
    let wish = Wish { source, is_design: Some(false), sure: false, listed: false };
    shell.update_in(cx, |s, window, cx| s.bring_in(wish, window, cx));
    cx.run_until_parked();
}

fn kept(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Kept {
    shell.read_with(cx, |s, _| s.mods.kept("notes"))
}

fn asks_to_replace(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Replace(_))))
}

/// U-3, U-4, U-6 (AC-7, AC-10): what came with an earlier app goes on as the one in its new place.
#[gpui::test]
fn a_newer_one_keeps_what_its_owner_decided(cx: &mut TestAppContext) {
    let home = Home::new("newer");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let more = |version: &str, permissions: Value| {
        let settings = json!([{"id": "large", "title": "Large", "kind": "switch"}]);
        json!({"panel": {"side": "right"}, "version": version, "permissions": permissions, "settings": settings})
    };
    let script =
        |n: u8| format!("weavr.view(() => ui.text(`number {n} ${{weavr.settings().large}} ${{weavr.store.get('seen')}}`));");
    let usual = json!({"terminals": true});
    let github = home.publish("weavr-dev/mod-notes", "notes", more("2", usual.clone()), &script(2));
    home.a_mod("notes", more("1", usual.clone()), &script(1));
    let decided = json!({"mods": {"notes": {"on": true, "agreed": usual, "from": "weavr", "settings": {"large": true}}}});
    std::fs::write(home.0.join("mods.json"), decided.to_string()).unwrap();
    std::fs::create_dir_all(home.0.join("mods-data")).unwrap();
    std::fs::write(home.0.join("mods-data/notes.json"), r#"{"seen": "yes"}"#).unwrap();
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    until(&mut fake, &shell, cx, "the old one", |cx| seen(cx, "number 1 true yes"));

    // Nobody knows what it was like when it came.
    install(&shell, "weavr-dev/mod-notes", 'a', cx);
    assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"));
    until(&mut fake, &shell, cx, "the new one", |cx| seen(cx, "number 2 true yes"));
    assert_eq!(kept(&shell, cx).from, format!("weavr-dev/mod-notes@{}", "a".repeat(40)));

    // From now on it is known.
    home.publish("weavr-dev/mod-notes", "notes", more("3", json!({"terminals": true})), &script(3));
    install(&shell, "weavr-dev/mod-notes", 'b', cx);
    assert!(!asks_to_replace(&shell, cx));
    until(&mut fake, &shell, cx, "the next one", |cx| seen(cx, "number 3 true yes"));

    // One that wants more stops, and says what is new.
    let more_of_it = json!({"terminals": true, "notify": true});
    home.publish("weavr-dev/mod-notes", "notes", more("4", more_of_it), &script(4));
    install(&shell, "weavr-dev/mod-notes", 'c', cx);
    let state = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| (matches!(s.overlay, Some(Overlay::Permit(_))), s.mods.get("notes").unwrap().runs()))
    };
    assert_eq!(state(cx), (true, false));
    assert!(
        cx.debug_bounds("button Agree").is_some()
            && !seen(cx, "See the names of your workspaces and terminals and what the agents there are doing")
    );
    assert!(click_seen(cx, "Agree"));
    until(&mut fake, &shell, cx, "the last one", |cx| seen(cx, "number 4 true yes"));

    // One that is off stays off, and nobody is asked.
    shell.update_in(cx, |s, window, cx| s.turn_mod("notes", false, window, cx));
    install(&shell, "weavr-dev/mod-notes", 'd', cx);
    assert!(!kept(&shell, cx).on && !state(cx).0);
}

/// Gives the files of a folder this time. Windows keeps it when it copies them.
fn at_the_moment(moment: std::time::SystemTime, folder: &Path) {
    for file in std::fs::read_dir(folder).unwrap() {
        std::fs::File::options().write(true).open(file.unwrap().path()).unwrap().set_modified(moment).unwrap();
    }
}

/// Two versions can be of the same length and the same moment: nothing about the files says then
/// that there is another one.
#[gpui::test]
fn an_installed_mod_starts_even_if_its_files_look_the_same(cx: &mut TestAppContext) {
    let home = Home::new("same-look");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let version = |n: u8| json!({"panel": {"side": "right"}, "version": n.to_string()});
    let script = |n: u8| format!("console.log('begun'); weavr.view(() => ui.text(`number {n}`));");
    let moment = std::time::SystemTime::now();
    let github = home.publish("weavr-dev/mod-notes", "notes", version(2), &script(2));
    at_the_moment(moment, &github.join("weavr-dev/mod-notes"));
    home.a_mod("notes", version(1), &script(1));
    at_the_moment(moment, &home.0.join("mods/notes"));
    let decided = json!({"mods": {"notes": {"on": true, "from": "weavr"}}});
    std::fs::write(home.0.join("mods.json"), decided.to_string()).unwrap();
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    until(&mut fake, &shell, cx, "the old one", |cx| seen(cx, "number 1"));

    install(&shell, "weavr-dev/mod-notes", 'a', cx);
    assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"));
    until(&mut fake, &shell, cx, "the new one", |cx| seen(cx, "number 2"));
    let now = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| {
            let m = s.mods.get("notes").unwrap();
            (m.manifest().unwrap().version.clone(), m.said.len())
        })
    };
    assert_eq!(now(cx), ("2".to_owned(), 2));

    // The same one installed again begins again.
    install(&shell, "weavr-dev/mod-notes", 'b', cx);
    until(&mut fake, &shell, cx, "the same one again", |cx| now(cx).1 == 3);
}

#[gpui::test]
fn an_installed_design_is_the_new_one_even_if_its_files_look_the_same(cx: &mut TestAppContext) {
    let home = Home::new("same-design");
    let (_, shell, cx) = at_work(cx);
    let moment = std::time::SystemTime::now();
    home.write("github/weavr-dev", "dusk", json!({"name": "Dusk 2"}), &[]);
    at_the_moment(moment, &home.0.join("github/weavr-dev/dusk"));
    home.write("designs", "dusk", json!({"name": "Dusk 1"}), &[]);
    at_the_moment(moment, &home.0.join("designs/dusk"));
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(home.0.join("github")));
    let source = Source::read("weavr-dev/dusk").unwrap();
    shell
        .update_in(cx, |s, window, cx| s.bring_in(Wish { source, is_design: Some(true), sure: true, listed: false }, window, cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, cx| s.name_of_design("dusk", cx)), "Dusk 2");
}

/// The old one goes on, everything that is said of it is what it says itself, and its owner knows
/// that the new one is not there.
#[gpui::test]
fn a_new_version_that_does_not_start_is_told(cx: &mut TestAppContext) {
    let never = "while (true) {}";
    let greedy = "const all = []; while (true) { all.push(new Array(10000).fill(1)); }";
    let words = [("did not answer in time", never), ("used too much memory", greedy)];
    for (n, (why, script)) in words.into_iter().enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("not-started-{n}"));
        let (mut fake, shell, cx) = at_work(&mut cx);
        cx.simulate_resize(size(px(1500.), px(900.)));
        let version = |n: u8| {
            json!({
                "name": format!("Notes {n}"), "version": format!("{n}.0.0"), "panel": {"side": if n == 1 { "right" } else { "left" }},
                "commands": [{"id": "do", "title": format!("Do {n}")}],
                "settings": [{"id": if n == 1 { "large" } else { "wide" }, "title": format!("Large {n}"), "kind": "switch"}, {"id": if n == 1 { "from" } else { "name" }, "title": format!("Text {n}"), "kind": "text"}],
            })
        };
        let view = |n: u8| {
            format!(
                "weavr.view(() => {{ const s = weavr.settings(); return ui.text(`number {n} ${{Object.keys(s).sort()}} ${{s.large}}`); }});"
            )
        };
        let github = home.publish("weavr-dev/mod-notes", "notes", version(2), script);
        home.a_mod("notes", version(1), &view(1));
        let decided = json!({"mods": {"notes": {"on": true, "from": "weavr"}}});
        std::fs::write(home.0.join("mods.json"), decided.to_string()).unwrap();
        open(&shell, &home.0, cx);
        shell.update(cx, |s, _| s.mods.nearby = Some(github));
        until(&mut fake, &shell, cx, "the old one", |cx| seen(cx, "number 1 from,large false"));

        install(&shell, "weavr-dev/mod-notes", 'a', cx);
        assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"));
        let told = format!("The new version {why} and was stopped. The version before it still runs.");
        until(&mut fake, &shell, cx, "that it did not start", |cx| seen(cx, &told));
        assert!(seen(cx, "number 1 from,large false"));
        assert_eq!(shell.read_with(cx, |s, _| s.mods.outcome.clone()).unwrap().0, "Notes 2 is installed.");
        let now = |cx: &mut VisualTestContext| {
            shell.read_with(cx, |s, cx| {
                let commands: Vec<_> = s.mod_commands(cx).into_iter().map(|(label, ..)| label.to_string()).collect();
                let panel = s.mods.panel("notes").unwrap().side;
                (s.name_of_mod("notes", cx), panel, commands.contains(&"Do 1".into()), commands.contains(&"Do 2".into()))
            })
        };
        assert_eq!(now(cx), ("Notes 1".to_owned(), Side::Right, true, false));

        // Its place in the settings says the same, and what is set there reaches the one that runs.
        shell.update_in(cx, |s, window, cx| {
            s.open_mods_page(window, cx);
            s.choose_mod(Some("notes"), cx);
        });
        cx.run_until_parked();
        assert!(
            seen(cx, "The new version did not start") && seen(cx, "1.0.0 · by weavr-dev") && !seen(cx, "2.0.0 · by weavr-dev")
        );
        assert!(seen(cx, "Large 1") && !seen(cx, "Large 2"));
        shell.update(cx, |s, cx| s.set_of_mod("notes", "large", true.into(), cx));
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
        until(&mut fake, &shell, cx, "the setting", |cx| seen(cx, "number 1 from,large true"));

        // Trying again ends nothing that runs.
        assert!(click(cx, "Start again"));
        assert!(!seen(cx, &told) && seen(cx, "number 1 from,large true"));
        until(&mut fake, &shell, cx, "that it did not start again", |cx| seen(cx, &told));
        std::fs::write(home.0.join("mods/notes/main.js"), view(2)).unwrap();
        shell.update_in(cx, |s, window, cx| {
            s.open_mods_page(window, cx);
            s.choose_mod(Some("notes"), cx);
        });
        cx.run_until_parked();
        assert!(click(cx, "Start again"));
        until(&mut fake, &shell, cx, "the new one in the settings", |cx| seen(cx, "2.0.0 · by weavr-dev"));
        assert!(there(cx, "field Text 2"));
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
        until(&mut fake, &shell, cx, "the new one", |cx| seen(cx, "number 2 name,wide undefined"));
        assert!(!seen(cx, &told));
        assert_eq!(now(cx), ("Notes 2".to_owned(), Side::Left, false, true));
    }
}

/// A mod whose newer version, which asks for `new`, was stopped before it worked: the old one, with
/// `old` in its own manifest, runs on.
fn beside_a_newer<'a>(
    home: &Home,
    (old, new, agreed): (Value, Value, Value),
    script: &str,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let version = |may: Value| {
        let settings = json!([{"id": "large", "title": "Large", "kind": "switch"}]);
        json!({"panel": {"side": "right"}, "permissions": may, "settings": settings})
    };
    home.a_mod("notes", version(old), script);
    // `act` stands beside the others (`mods-3`, D-7).
    let decided = json!({"mods": {"notes": {"on": true, "act": agreed["act"] == json!(true), "agreed": agreed}}});
    std::fs::write(home.0.join("mods.json"), decided.to_string()).unwrap();
    well(&mut fake, 1, cx);
    open(&shell, &home.0, cx);
    until(&mut fake, &shell, cx, "the old one", |cx| seen(cx, "large false"));
    home.a_mod("notes", version(new), "while (true) {}");
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    until(&mut fake, &shell, cx, "that it did not start", |cx| {
        shell.read_with(cx, |s, _| s.mods.get("notes").unwrap().not_started.is_some())
    });
    (fake, shell, cx)
}

const LOOKER: &str = r#"const states = () => { try { return `state ${weavr.terminals()[0].state}`; } catch (e) { return e.message; } };
weavr.view(() => ui.column(ui.text(states()), ui.text(`large ${weavr.settings().large}`)));"#;

/// The agent begins to work, and the mod has heard all that it hears of that.
fn it_works(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    shell.update(cx, |s, cx| {
        s.tell_mods(cx);
        s.set_of_mod("notes", "large", json!(true), cx);
    });
    until(fake, shell, cx, "the setting", |cx| seen(cx, "large true"));
}

/// What only the newer version asks for is not for the one that runs, though its owner agreed.
#[gpui::test]
fn an_older_one_sees_nothing_that_only_the_newer_one_asks_for(cx: &mut TestAppContext) {
    let home = Home::new("older-more");
    let may = (json!({}), json!({"terminals": true}), json!({"terminals": true}));
    let (mut fake, shell, cx) = beside_a_newer(&home, may, LOOKER, cx);
    it_works(&mut fake, &shell, cx);
    assert!(seen(cx, "the permission `terminals` is missing"));
}

/// And it goes on to see what it asks for itself.
#[gpui::test]
fn an_older_one_sees_what_the_newer_one_does_not_ask_for(cx: &mut TestAppContext) {
    let home = Home::new("older-less");
    let may = (json!({"terminals": true}), json!({}), json!({"terminals": true}));
    let (mut fake, shell, cx) = beside_a_newer(&home, may, LOOKER, cx);
    assert!(seen(cx, "state quiet"));
    it_works(&mut fake, &shell, cx);
    assert!(seen(cx, "state working"));
}

/// The same holds for what it asks Weavr to do.
#[gpui::test]
fn a_mod_does_nothing_that_its_own_version_does_not_ask_for(cx: &mut TestAppContext) {
    let home = Home::new("own-calls");
    let all = json!({"notify": true, "folders": true, "run": ["git"]});
    let script = r#"const said = [];
const does = async (what) => { try { await what(); said.push("yes"); } catch (e) { said.push(e.message); } };
weavr.view(() => ui.column(ui.text(`large ${weavr.settings().large}`), ui.text(said.join(", ")), ui.button("Do it", async () => {
    await does(() => weavr.exec("git", ["--version"], { folder: "C:/shop" }));
    await does(() => weavr.notify("Hello"));
})));"#;
    let (mut fake, shell, cx) = beside_a_newer(&home, (json!({"run": ["git"]}), all.clone(), all), script, cx);
    assert!(click(cx, "Do it"));
    let own = "the permission `folders` is missing, the permission `notify` is missing";
    until(&mut fake, &shell, cx, "the answers", |cx| seen(cx, own));
    // Nor anything that its owner does not agree to.
    shell.update(cx, |s, cx| s.change_kept("notes", cx, |kept| kept.agreed = Default::default()));
    assert!(click(cx, "Do it"));
    let nothing = format!("{own}, the permission `run` is missing, the permission `notify` is missing");
    until(&mut fake, &shell, cx, "the answers again", |cx| seen(cx, &nothing));
}

/// A version that takes a while to load, and says whatever it does.
fn slow_one(n: u8) -> String {
    let script = r#"console.log("vN begins");
const until = Date.now() + 1000;
while (Date.now() < until) {}
const copies = (what) => weavr.copy(what).then(() => console.log(`vN copied ${what}`), (e) => console.log(`vN: ${e.message}`));
copies("at its start");
weavr.on("command", () => { console.log("vN command"); copies("by a command"); });
weavr.view(() => ui.button("Do it", () => console.log("vN press")));"#;
    script.replace("vN", &format!("v{n}"))
}

fn has_said(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.mods.get("notes").unwrap().said.iter().cloned().collect())
}

fn slow_ones(home: &Home, n: u8) {
    let more = json!({"panel": {"side": "right"}, "commands": [{"id": "do", "title": "Do it"}]});
    home.a_mod("notes", more, &slow_one(n));
    let decided = json!({"mods": {"notes": {"on": true}}});
    std::fs::write(home.0.join("mods.json"), decided.to_string()).unwrap();
}

const NO_PRESS: &str = "this works only right after the person pressed something in the mod";

/// One press is one deed, though a newer version is loading. That one may do nothing that needs a
/// press, for nobody pressed in it.
#[gpui::test]
fn a_press_is_for_the_version_that_runs(cx: &mut TestAppContext) {
    let home = Home::new("one-press");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    slow_ones(&home, 1);
    open(&shell, &home.0, cx);
    let refused = |n: u8| format!("v{n}: {NO_PRESS}");
    until(&mut fake, &shell, cx, "the old one", |cx| has_said(&shell, cx) == ["v1 begins".to_owned(), refused(1)]);
    assert!(there(cx, "button Do it"));

    slow_ones(&home, 2);
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    until(&mut fake, &shell, cx, "the newer one that loads", |cx| has_said(&shell, cx).len() == 3);
    assert!(click(cx, "Do it"));
    shell.update(cx, |s, cx| s.command_mod("notes", "do", cx));
    until(&mut fake, &shell, cx, "the newer one", |cx| has_said(&shell, cx).contains(&refused(2)));
    // What it does now comes after all that it heard before.
    shell.update(cx, |s, cx| s.command_mod("notes", "do", cx));
    until(&mut fake, &shell, cx, "its command", |cx| has_said(&shell, cx).contains(&"v2 copied by a command".to_owned()));
    let all =
        ["v2 begins", "v1 press", "v1 command", "v1 copied by a command", &refused(2), "v2 command", "v2 copied by a command"];
    assert_eq!(has_said(&shell, cx)[2..], all);
}

/// What is seen of a stopped one is only a picture. Its files changed and a newer one loads: a button
/// of the picture may be another one there.
#[gpui::test]
fn the_panel_of_a_stopped_one_takes_no_press(cx: &mut TestAppContext) {
    let home = Home::new("stopped-press");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    slow_ones(&home, 1);
    let more = json!({"panel": {"side": "right"}, "commands": [{"id": "do", "title": "Do it"}]});
    home.a_mod("notes", more, &slow_one(1).replace(r#"() => console.log("v1 press")"#, "() => { while (true) {} }"));
    open(&shell, &home.0, cx);
    until(&mut fake, &shell, cx, "the panel", |cx| there(cx, "button Do it"));
    assert!(click(cx, "Do it"));
    let stopped = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.get("notes").unwrap().stopped.is_some());
    until(&mut fake, &shell, cx, "the end of it", |cx| stopped(cx));
    slow_ones(&home, 2);
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    until(&mut fake, &shell, cx, "the newer one that loads", |cx| has_said(&shell, cx).contains(&"v2 begins".to_owned()));
    assert!(stopped(cx) && click(cx, "Do it"), "the picture is still there");
    // A command goes by its name, and waits until it has loaded.
    shell.update(cx, |s, cx| s.command_mod("notes", "do", cx));
    until(&mut fake, &shell, cx, "its command", |cx| has_said(&shell, cx).contains(&"v2 copied by a command".to_owned()));
    let said = has_said(&shell, cx);
    assert!(!said.contains(&"v2 press".to_owned()), "{said:?}");
    // Once it runs its own panel is seen, and takes them.
    assert!(!stopped(cx) && click(cx, "Do it"));
    until(&mut fake, &shell, cx, "a press in it", |cx| has_said(&shell, cx).contains(&"v2 press".to_owned()));
}

/// While there is no other one, a command waits until it has loaded, and is its press.
#[gpui::test]
fn a_command_waits_for_the_first_version(cx: &mut TestAppContext) {
    let home = Home::new("first-command");
    let (mut fake, shell, cx) = at_work(cx);
    slow_ones(&home, 1);
    open(&shell, &home.0, cx);
    until(&mut fake, &shell, cx, "that it loads", |cx| has_said(&shell, cx) == ["v1 begins"]);
    shell.update(cx, |s, cx| s.command_mod("notes", "do", cx));
    until(&mut fake, &shell, cx, "its command", |cx| has_said(&shell, cx).contains(&"v1 copied by a command".to_owned()));
}

/// Its owner reads in the settings what the one that runs may do, and not what it could be let do.
#[gpui::test]
fn what_an_older_one_may_do_is_what_it_asks_for_itself(cx: &mut TestAppContext) {
    let home = Home::new("older-may");
    let agreed = json!({"notify": true, "terminals": true, "send": true});
    let may = (json!({"notify": true}), json!({"terminals": true}), agreed);
    let (_, shell, cx) = beside_a_newer(&home, may, "weavr.view(() => ui.text(`large ${weavr.settings().large}`));", cx);
    shell.update_in(cx, |s, window, cx| {
        s.open_mods_page(window, cx);
        s.choose_mod(Some("notes"), cx);
    });
    cx.run_until_parked();
    let all = [
        "Show you notices, always with its own name",
        "Give a line to an agent. You see every line first.",
        "See the names of your workspaces and terminals and what the agents there are doing",
    ];
    assert_eq!(all.map(|words| seen(cx, words)), [true, false, false]);
    // Of one that is off they read what it asks for, agreed to or not.
    shell.update_in(cx, |s, window, cx| {
        s.turn_mod("notes", false, window, cx);
        s.change_kept("notes", cx, |kept| kept.agreed = Default::default());
    });
    cx.run_until_parked();
    assert_eq!(all.map(|words| seen(cx, words)), [false, false, true]);
}

/// `mods-4` AC-4: one with the permission knows which login Weavr uses, also when that changes.
#[gpui::test]
fn a_mod_with_the_permission_follows_the_login_of_weavr(cx: &mut TestAppContext) {
    let home = Home::new("login");
    let (mut fake, shell, cx) = at_work(cx);
    let script =
        "weavr.view(() => { try { return ui.text(`it is ${weavr.login()}`); } catch (e) { return ui.text(e.message); } });";
    home.a_mod("knows", json!({"panel": {"side": "left"}, "permissions": {"logins": true}}), script);
    home.a_mod("does-not", json!({"panel": {"side": "right"}}), script);
    fake.look.account = Some(account("deniz", "acc_deniz"));
    fake.show(cx);
    open(&shell, &home.0, cx);
    ["knows", "does-not"].into_iter().for_each(|id| turn_on(&shell, id, cx));
    until(&mut fake, &shell, cx, "the login", |cx| seen(cx, "it is deniz"));
    until(&mut fake, &shell, cx, "the refusal", |cx| seen(cx, "the permission `logins` is missing"));
    fake.look.account = Some(account("elif", "acc_elif"));
    fake.show(cx);
    until(&mut fake, &shell, cx, "the other login", |cx| seen(cx, "it is elif"));
    fake.look.account = None;
    fake.show(cx);
    until(&mut fake, &shell, cx, "that there is none", |cx| seen(cx, "it is null"));
}

/// Which agents there are is asked for the one that runs, and for none that may start no agent.
#[gpui::test]
fn agents_are_looked_for_when_one_that_runs_may_start_them(cx: &mut TestAppContext) {
    for (n, (old, new, is_asked)) in [("act", "send", true), ("send", "act", false)].into_iter().enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("looks-{n}"));
        let may = (json!({ old: true }), json!({ new: true }), json!({"act": true, "send": true}));
        let script = "weavr.view(() => ui.text(`large ${weavr.settings().large}`));";
        let (mut fake, shell, cx) = beside_a_newer(&home, may, script, &mut cx);
        let asked = |fake: &Fake| fake.asked.iter().filter(|request| matches!(request, Request::AgentTools)).count();
        let before = asked(&fake);
        shell.update(cx, |s, cx| {
            s.mods.tools_asked = false;
            s.tell_mods(cx);
        });
        fake.run(cx);
        assert_eq!(asked(&fake) - before, usize::from(is_asked), "{old}");
    }
}

/// A line that waits goes unseen only for the run that gave it. Its owner is asked when another one
/// took its place, and nothing is lost.
#[gpui::test]
fn a_line_of_a_run_that_is_gone_is_seen_first(cx: &mut TestAppContext) {
    let home = Home::new("gone-line");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    tell(&mut fake, &shell, cx);
    assert!(!is_asked(cx) && shell.read_with(cx, |s, _| s.mods.lines.len()) == 1);
    let wants = json!({"panel": {"side": "left"}, "permissions": {"terminals": true, "send": true}});
    home.a_mod("teller", wants, "weavr.view(() => ui.text('another one'));");
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    until(&mut fake, &shell, cx, "the newer one", |cx| seen(cx, "another one"));
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    a_moment(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), "");
    assert!(is_asked(cx) && click_seen(cx, "Send"));
    a_moment(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), LINE);
}

/// So is an agent that it wanted to have.
#[gpui::test]
fn an_agent_for_a_run_that_is_gone_is_seen_first(cx: &mut TestAppContext) {
    let home = Home::new("gone-start");
    let (mut fake, shell, cx) = starter(&home, cx);
    unseen_starts(&shell, true, cx);
    let from = a_call(&shell, cx);
    shell.update(cx, |s, cx| s.restart_mod("starter", cx));
    let ask = Start { agent: "codex".into(), workspace: API.into(), name: None, task: "look at the tests".into() };
    shell.update(cx, |s, cx| s.take_start("starter", from, ask, cx).unwrap());
    fake.show(cx);
    assert!(begun(&fake).is_empty());
    assert!(is_asked(cx));
}

/// The same id from another place is another mod, and nobody is asked in its name for the first one.
#[gpui::test]
fn lines_of_another_mod_with_the_same_id_go_with_it(cx: &mut TestAppContext) {
    let home = Home::new("other-line");
    let wants = json!({"panel": {"side": "left"}, "permissions": {"terminals": true, "send": true}});
    let github = home.publish("elif/teller", "teller", wants, SENDER);
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    tell(&mut fake, &shell, cx);
    assert_eq!(shell.read_with(cx, |s, _| s.mods.lines.len()), 1);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    install(&shell, "elif/teller", 'a', cx);
    assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"));
    assert_eq!(shell.read_with(cx, |s, _| s.mods.lines.len()), 0);
}

/// What is wrong in its script is said as that, and the old one goes on as well.
#[gpui::test]
fn a_new_version_with_an_error_says_the_error(cx: &mut TestAppContext) {
    let home = Home::new("new-error");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("notes", json!({"panel": {"side": "right"}}), "weavr.view(() => ui.text('number 1'));");
    std::fs::write(home.0.join("mods.json"), json!({"mods": {"notes": {"on": true}}}).to_string()).unwrap();
    open(&shell, &home.0, cx);
    until(&mut fake, &shell, cx, "the old one", |cx| seen(cx, "number 1"));
    std::fs::write(home.0.join("mods/notes/main.js"), "throw new Error('not this way');").unwrap();
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    until(&mut fake, &shell, cx, "the error", |cx| seen(cx, "There is an error in this mod."));
    for _ in 0..20 {
        shell.update_in(cx, |s, window, cx| s.hear_mods(window, cx));
        std::thread::sleep(Duration::from_millis(5));
    }
    cx.run_until_parked();
    assert!(seen(cx, "number 1") && cx.debug_bounds("button Start again").is_none());
}

/// The mod `notes` runs, and its owner agreed to what it wants. What else comes from `can/notes` and
/// the theme `can/calm`, wants the same.
fn one_that_runs<'a>(home: &Home, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let more = |version: &str| json!({"version": version, "permissions": {"terminals": true}, "panel": {"side": "right"}});
    let script = |n: u8| format!("weavr.view(() => ui.text(`number {n} ${{weavr.store.get('seen')}}`));");
    let github = home.publish("can/notes", "notes", more("2"), &script(2));
    home.write("designs", "calm", json!({"look": "dark"}), &[]);
    std::fs::rename(home.0.join("designs/calm"), github.join("can/calm")).unwrap();
    home.publish("can/calm/mods/notes", "notes", more("2"), &script(2));
    home.a_mod("notes", more("1"), &script(1));
    let one = json!({"on": true, "agreed": {"terminals": true}, "from": "elif/notes", "settings": {"large": true}});
    std::fs::write(home.0.join("mods.json"), json!({"mods": {"notes": one}}).to_string()).unwrap();
    std::fs::create_dir_all(home.0.join("mods-data")).unwrap();
    std::fs::write(home.0.join("mods-data/notes.json"), r#"{"seen": "yes"}"#).unwrap();
    cx.simulate_resize(size(px(1500.), px(900.)));
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    until(&mut fake, &shell, cx, "the first one", |cx| seen(cx, "number 1 yes"));
    (fake, shell, cx)
}

/// U-5, in the folders and on the disk as well as in the window.
#[gpui::test]
fn one_from_another_place_begins_anew_at_every_moment(cx: &mut TestAppContext) {
    // Whether its folder went by hand before, and what brings the other one.
    for (gone, place) in [(false, "can/notes"), (true, "can/notes"), (true, "can/calm")] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("anew-{gone}-{}", place.replace('/', "-")));
        let (mut fake, shell, cx) = one_that_runs(&home, &mut cx);
        if gone {
            std::fs::remove_dir_all(home.0.join("mods/notes")).unwrap();
            shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
            assert!(shell.read_with(cx, |s, _| s.mods.get("notes").is_none() && s.mods.kept("notes").on));
        }
        if place == "can/calm" {
            // Removed, and that could not be written.
            shell.update(cx, |s, _| s.mods.decided.mods.clear());
        }
        let wish = Wish { source: Source::read(place).unwrap(), is_design: None, sure: true, listed: false };
        shell.update_in(cx, |s, window, cx| s.bring_in(wish, window, cx));
        let mut looks = 0;
        while cx.executor().tick() {
            let is_there = std::fs::read_to_string(home.0.join("mods/notes/main.js")).is_ok_and(|text| text.contains("number 2"));
            if !is_there {
                // What its owner reads now is about the first one, and says nothing about the other.
                shell.update(cx, |s, cx| {
                    if !s.mods.kept("notes").on {
                        s.permit_mod("notes", cx)
                    }
                });
                continue;
            }
            looks += 1;
            let on_disk = Store::new(&home.0);
            let kept = on_disk.decided().mods.remove("notes").unwrap_or_default();
            assert!(!kept.on && !kept.agreed.terminals && kept.settings.is_empty(), "{place}: {kept:?}");
            assert_eq!(on_disk.data("notes"), serde_json::Map::new(), "{place}");
            shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
            let runs = shell.read_with(cx, |s, _| s.mods.get("notes").is_some_and(|m| m.runs()));
            assert!(!runs, "{place}: nobody has turned it on");
        }
        assert!(looks > 0, "{place}: it was put in place");
        // Once its owner turned it on it runs, and finds nothing of the first one.
        shell.update_in(cx, |s, window, cx| s.turn_mod("notes", true, window, cx));
        assert!(click_seen(cx, "Turn on"));
        until(&mut fake, &shell, cx, "the other one", |cx| seen(cx, "number 2 null"));
        cx.quit();
    }
}

/// It could not be put in place: the first one is still there, and goes on as its owner decided.
#[gpui::test]
fn one_that_does_not_get_its_place_changes_nothing(cx: &mut TestAppContext) {
    let home = Home::new("no-place");
    let (mut fake, shell, cx) = one_that_runs(&home, cx);
    let before = kept(&shell, cx);
    let wish = || Wish { source: Source::read("can/notes").unwrap(), is_design: None, sure: true, listed: false };
    let is_as_before = |fake: &mut Fake, cx: &mut VisualTestContext| {
        assert!(shell.read_with(cx, |s, _| s.mods.outcome.as_ref().is_some_and(|(_, is_bad)| *is_bad)));
        assert_eq!(kept(&shell, cx), before);
        assert_eq!(Store::new(&home.0).decided().mods["notes"], before);
        until(fake, &shell, cx, "the first one", |cx| seen(cx, "number 1 yes"));
    };
    // A program has one of its files open.
    let held = std::fs::File::open(home.0.join("mods/notes/main.js")).unwrap();
    shell.update_in(cx, |s, window, cx| s.bring_in(wish(), window, cx));
    cx.run_until_parked();
    is_as_before(&mut fake, cx);
    drop(held);
    // What was decided cannot be written: then nothing is put in place.
    std::fs::create_dir(home.0.join("mods.new")).unwrap();
    shell.update_in(cx, |s, window, cx| s.bring_in(wish(), window, cx));
    cx.run_until_parked();
    std::fs::remove_dir(home.0.join("mods.new")).unwrap();
    is_as_before(&mut fake, cx);
    assert!(shell.read_with(cx, |s, _| s.mods.get("notes").unwrap().runs()));
}

/// U-1, U-5 (AC-8, AC-9).
#[gpui::test]
fn the_same_id_from_somebody_else_is_another_mod(cx: &mut TestAppContext) {
    let home = Home::new("another");
    let (_, shell, cx) = at_work(cx);
    let github = home.publish("elif/notes", "notes", json!({"permissions": {"send": true}}), "1;");
    home.publish("can/notes", "notes", json!({"permissions": {"send": true}}), "2;");
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    install(&shell, "elif/notes", 'a', cx);
    assert!(click_seen(cx, "Turn on"));
    shell.update(cx, |s, cx| s.set_of_mod("notes", "large", true.into(), cx));
    let before = kept(&shell, cx);
    assert!(before.on && before.agreed.send && before.print.is_some());

    install(&shell, "can/notes", 'a', cx);
    assert!(asks_to_replace(&shell, cx));
    assert!(seen(
        cx,
        "Something else with this id is here. It came from elif/notes@aaaaaaa, and goes with everything that belongs to it."
    ));
    assert!(click_seen(cx, "Cancel"));
    assert_eq!(kept(&shell, cx), before);
    assert_eq!(std::fs::read_to_string(home.0.join("mods/notes/main.js")).unwrap(), "1;");

    install(&shell, "can/notes", 'a', cx);
    assert!(click_seen(cx, "Replace"));
    let after = kept(&shell, cx);
    assert!(!after.on && !after.agreed.send && after.settings.is_empty(), "{after:?}");
    assert_eq!(std::fs::read_to_string(home.0.join("mods/notes/main.js")).unwrap(), "2;");
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Permit(_)))));
}

/// What weavr.dev says of a mod or a design at `place`, in a made-up list.
fn listed(kind: &str, place: &str, id: &str, commit: char, more: Value) -> Value {
    let mut entry = json!({
        "kind": kind, "id": id, "name": format!("The {id}"), "about": "", "version": "1.2", "stars": 7, "license": "MIT",
        "updated": "2026-12-20", "author": "Weavr", "checked": false, "from": at(place, commit),
    });
    entry.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    entry
}

fn at(place: &str, commit: char) -> String {
    format!("{place}@{}", commit.to_string().repeat(40))
}

/// Opens the page of the mods and goes to the list, which has this in it.
fn browse(shell: &Entity<Shell>, home: &Home, entries: &[Value], cx: &mut VisualTestContext) {
    let github = home.0.join("github");
    std::fs::create_dir_all(&github).unwrap();
    std::fs::write(github.join("gallery.json"), json!({"format": 1, "entries": entries}).to_string()).unwrap();
    shell.update_in(cx, |s, window, cx| {
        s.mods.nearby = Some(github);
        s.open_settings_page(Page::Mods, window, cx);
    });
    while click_on(cx, "button Back") {}
    // What came before may be new enough for the page.
    shell.update(cx, |s, cx| s.look_in_gallery(cx));
    cx.run_until_parked();
}

/// Presses what has this selector, if it is there.
fn click_on(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    let Some(there) = cx.debug_bounds(selector.to_owned().leak()) else { return false };
    cx.simulate_click(there.center(), Modifiers::default());
    cx.run_until_parked();
    true
}

fn card(place: &str, commit: char) -> String {
    format!("card {}", at(place, commit))
}

fn theme(place: &str, commit: char) -> String {
    format!("theme {}", at(place, commit))
}

fn shows(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

/// What a screen reader finds in the window now.
fn told(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
}

/// B-1, B-2, B-4, B-5 (AC-1, AC-2, AC-3, AC-9).
#[gpui::test]
fn the_list_comes_with_the_page(cx: &mut TestAppContext) {
    let home = Home::new("list");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    open(&shell, &home.0, cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.mods.asked.is_none() && !s.mods.looking), "nobody asked for it");

    let list = [
        listed("mod", "elif/notes", "notes", 'a', json!({"about": "Writes down what you sell"})),
        json!({"kind": "mod", "name": "No place", "from": "C:/code/shop"}),
        listed("mod", "can/notes", "notes", 'a', json!({"checked": true})),
        listed("design", "deniz/theme-dusk", "dusk", 'a', json!({"name": "Dusk"})),
    ];
    browse(&shell, &home, &list, cx);
    let all = [card("elif/notes", 'a'), card("can/notes", 'a'), theme("deniz/theme-dusk", 'a')];
    let there = |cx: &mut VisualTestContext| all.each_ref().map(|card| shows(cx, card));
    assert_eq!(there(cx), [true, true, true]);
    let said = told(cx);
    for words in ["by elif", "by can", "by deniz", "Writes down what you sell", "Version 1.2", "Stars: 7"] {
        assert!(said.contains(words), "{words}");
    }
    assert!(!said.contains("No place") && !said.contains("by Weavr"), "{said}");
    assert_eq!(said.matches("Nobody at Weavr has looked at it").count(), 2, "one of them was looked at");

    assert!(click_on(cx, "choice Themes"));
    assert_eq!(there(cx), [false, false, true]);
    assert!(click_on(cx, "choice Every kind") && click_on(cx, "field search"));
    cx.simulate_input("SELL elif");
    assert_eq!(there(cx), [true, false, false]);
    cx.simulate_input(" nothing");
    assert_eq!(there(cx), [false, false, false]);
    assert!(seen(cx, "Nothing fits that."));

    // It goes on where it was, and does not ask again by itself.
    std::fs::remove_file(home.0.join("github/gallery.json")).unwrap();
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.open_settings_page(Page::Mods, window, cx);
    });
    cx.run_until_parked();
    assert!(shows(cx, "field search") && !shows(cx, "button Try again"));
}

/// mods-6 P-2 to P-4 (AC-2, AC-4): what is here stands above, and nothing stands twice.
#[gpui::test]
fn a_mod_is_either_here_or_in_the_gallery(cx: &mut TestAppContext) {
    let home = Home::new("one-page");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(1000.)));
    open(&shell, &home.0, cx);
    home.publish("elif/notes", "notes", json!({"panel": {"side": "left"}}), "1;");
    let list = [
        listed("mod", "elif/notes", "notes", 'a', json!({"panel": "left"})),
        listed("mod", "can/clock", "clock", 'a', json!({"permissions": {"run": ["gh"]}, "updated": "2026-12-28"})),
        listed("design", "deniz/theme-dusk", "dusk", 'a', json!({"name": "Dusk"})),
    ];
    browse(&shell, &home, &list, cx);
    assert!(shows(cx, "choice All 3") && shows(cx, "choice Installed 0") && shows(cx, "choice Not installed 3"));
    let [notes, clock] = [card("elif/notes", 'a'), card("can/clock", 'a')];
    let [first, second] = [&clock, &notes].map(|card| place(cx, card).unwrap());
    assert!(first.top() == second.top() && first.right() < second.left(), "the newest first, two beside each other");
    assert!(told(cx).contains("starts programs: gh"));

    assert!(click_on(cx, &notes) && click_seen(cx, "Install") && click_seen(cx, "Turn on") && click_seen(cx, "Back"));
    assert!(!shows(cx, &notes) && shows(cx, "row notes") && shows(cx, &clock));
    assert!(shows(cx, "choice All 3") && shows(cx, "choice Installed 1") && shows(cx, "choice Not installed 2"));
    assert!(seen(cx, "On · at the left") && seen(cx, "Mods: 1 on, 0 off"));
    assert!(click_on(cx, "switch The notes") && seen(cx, "Installed, off") && seen(cx, "Mods: 0 on, 1 off"));

    assert!(click_on(cx, "choice Installed 1") && shows(cx, "row notes") && !shows(cx, &clock));
    assert!(click_on(cx, "choice Not installed 2") && !shows(cx, "row notes") && shows(cx, &clock));
    assert!(click_on(cx, "choice All 3") && click_on(cx, "choice GitHub"));
    assert!(!shows(cx, "row notes") && shows(cx, &clock) && !shows(cx, &theme("deniz/theme-dusk", 'a')));
    assert!(click_on(cx, "choice Panels") && shows(cx, "row notes") && !shows(cx, &clock));
    // A search goes through both.
    assert!(click_on(cx, "choice Every kind") && click_on(cx, "field search"));
    cx.simulate_input("elif");
    assert!(shows(cx, "row notes") && !shows(cx, &clock));
}

/// mods-6 P-1 (AC-1).
#[gpui::test]
fn the_settings_stand_in_the_middle(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    for page in [Page::Alerts, Page::Mods] {
        for width in [1900., 1000., 700.] {
            cx.simulate_resize(size(px(width), px(900.)));
            shell.update_in(cx, |s, window, cx| s.open_settings_page(page, window, cx));
            cx.run_until_parked();
            let [all, title, body] = ["page", "page title", "page body"].map(|part| place(cx, part).unwrap());
            let (left, right) = (body.left() - all.left(), all.right() - body.right());
            assert!((left - right).abs() < px(1.5), "{page:?} in {width}: {left:?} and {right:?}");
            assert_eq!(title.left(), body.left());
        }
    }
}

/// A long list is slow to draw and to go through with the keyboard: it comes in parts.
#[gpui::test]
fn a_long_list_comes_in_parts(cx: &mut TestAppContext) {
    let home = Home::new("long");
    let (_, shell, cx) = at_work(cx);
    open(&shell, &home.0, cx);
    let place = |n: usize| format!("elif/mod-{n}");
    let list: Vec<_> = (0..130).map(|n| listed("mod", &place(n), &format!("mod-{n}"), 'a', json!({}))).collect();
    browse(&shell, &home, &list, cx);
    let there = |cx: &mut VisualTestContext| (0..130).filter(|n| shows(cx, &card(&place(*n), 'a'))).count();
    assert_eq!(there(cx), 50);
    let more = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| go_to("gallery more".into(), window, cx));
        cx.run_until_parked();
        press(cx, "enter");
        cx.run_until_parked();
    };
    more(cx);
    assert_eq!(there(cx), 100);
    let first_new: &'static str = card(&place(50), 'a').leak();
    assert!(cx.update(|window, cx| cx.global::<Stops>().is_on(first_new, window)), "the keyboard goes on there");
    more(cx);
    assert!(there(cx) == 130 && !shows(cx, "button Show more"));
    // What is looked for is found in all of it.
    let only_others = (SharedString::from("mods here Not installed 130"), 0usize);
    cx.update(|window, cx| go_to(only_others.into(), window, cx));
    cx.run_until_parked();
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(there(cx), 50);
    assert!(click_on(cx, "field search"));
    cx.simulate_input("mod-129");
    assert!(there(cx) == 1 && shows(cx, &card(&place(129), 'a')));
}

/// B-3 (AC-11).
#[gpui::test]
fn without_a_connection_the_page_says_so_and_what_is_here_runs(cx: &mut TestAppContext) {
    let home = Home::new("offline");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    home.a_mod("notes", json!({"panel": {"side": "right"}}), "weavr.view(() => ui.text('still here'));");
    std::fs::write(home.0.join("mods.json"), json!({"mods": {"notes": {"on": true, "from": "elif/notes"}}}).to_string()).unwrap();
    open(&shell, &home.0, cx);
    let entry = listed("mod", "can/clock", "clock", 'a', json!({}));
    browse(&shell, &home, &[entry], cx);
    let (file, away) = (home.0.join("github/gallery.json"), home.0.join("away.json"));
    std::fs::rename(&file, &away).unwrap();
    let gone = "The gallery cannot be reached now. What is installed goes on working.";
    // What came before stays.
    shell.update(cx, |s, cx| s.look_in_gallery(cx));
    cx.run_until_parked();
    assert!(seen(cx, gone) && shows(cx, "row notes"));
    shell.update(cx, |s, _| s.mods.gallery = None);
    assert!(click_on(cx, "button Try again") && seen(cx, gone) && !shows(cx, &card("can/clock", 'a')));
    std::fs::rename(&away, &file).unwrap();
    assert!(click_on(cx, "button Try again") && !seen(cx, gone) && shows(cx, &card("can/clock", 'a')));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "still here"));
}

/// B-6, B-7, I-1 (AC-5, AC-7, AC-13): with the keyboard, from the card to the running mod.
#[gpui::test]
fn an_entry_has_a_page_with_one_button(cx: &mut TestAppContext) {
    let home = Home::new("page");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    open(&shell, &home.0, cx);
    let may = json!({"permissions": {"notify": true}});
    home.publish("elif/notes", "notes", may.clone(), "1;");
    let mut entry = listed("mod", "elif/notes", "notes", 'a', may.clone());
    entry["about"] = "Writes down what you sell".into();
    browse(&shell, &home, &[entry], cx);
    let is_on = |cx: &mut VisualTestContext, id: String| {
        let id: &'static str = id.leak();
        cx.update(|window, cx| cx.global::<Stops>().is_on(id, window))
    };
    for _ in 0..12 {
        if !is_on(cx, card("elif/notes", 'a')) {
            press(cx, "tab");
            cx.run_until_parked();
        }
    }
    assert!(is_on(cx, card("elif/notes", 'a')), "the keyboard gets to the card");
    press(cx, "enter");
    cx.run_until_parked();
    for words in ["by elif", "elif/notes", "Version 1.2", "Updated 2026-12-20", "Licence MIT", "Stars: 7"] {
        assert!(seen(cx, words), "{words}");
    }
    assert!(seen(cx, "In the words of elif:") && seen(cx, "Writes down what you sell"));
    assert!(seen(cx, "Show you notices, always with its own name") && seen(cx, "Nobody at Weavr has looked at it"));
    let said = told(cx);
    for words in ["The notes", "by elif", "In the words of elif:", "Writes down what you sell", "Licence MIT", "Install"] {
        assert!(said.contains(words), "a screen reader does not find {words}");
    }
    assert!(said.contains("Show you notices, always with its own name") && said.contains("Nobody at Weavr has looked at it"));

    // Esc goes back to the card, and only then away.
    press(cx, "escape");
    cx.run_until_parked();
    assert!(is_on(cx, card("elif/notes", 'a')) && !seen(cx, "In the words of elif:"));
    press(cx, "enter");
    assert!(click_seen(cx, "Back") && is_on(cx, card("elif/notes", 'a')));
    press(cx, "enter");
    assert!(click_seen(cx, "Install"));
    let asks = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Permit(_))));
    assert!(asks(cx) && !kept(&shell, cx).on, "it is off until its owner agrees");
    assert!(seen(cx, "by elif") && seen(cx, "Came from: elif/notes@aaaaaaa"));

    // Its owner thinks about it, and is back on its page.
    assert!(click_seen(cx, "Cancel") && seen(cx, "In the words of elif:"));
    assert!(click_seen(cx, "Turn on") && asks(cx) && click_seen(cx, "Turn on"));
    assert!(kept(&shell, cx).on && seen(cx, "In the words of elif:") && seen(cx, "Installed"));
    assert!(!shows(cx, "button Install") && !shows(cx, "button Turn on"));

    // Another commit is a newer one, whatever its version says.
    home.publish("elif/notes", "notes", may.clone(), "2;");
    browse(&shell, &home, &[listed("mod", "elif/notes", "notes", 'b', may)], cx);
    assert!(shows(cx, "row notes") && !shows(cx, &card("elif/notes", 'b')) && click_seen(cx, "Update to 1.2"));
    assert!(click_seen(cx, "Update") && seen(cx, "Installed") && kept(&shell, cx).on);
    assert_eq!(std::fs::read_to_string(home.0.join("mods/notes/main.js")).unwrap(), "2;");
}

// ---- the README on the page of an entry ----

/// Puts what weavr.dev keeps for `elif/notes` at `commit` there, with pictures of 8 × 5.
fn readme(home: &Home, commit: char, blocks: Value, pictures: &[char]) {
    let folder = home.0.join("github/mods/elif/notes");
    std::fs::create_dir_all(&folder).unwrap();
    let named = |sign: &char| (format!("p{sign}"), json!({"large": file_of(*sign), "width": 8, "height": 5}));
    let pictures: serde_json::Map<String, Value> = pictures.iter().map(named).collect();
    let file = json!({"format": 1, "entry": {"from": at("elif/notes", commit)}, "pictures": pictures,
        "readme": {"en": blocks, "tr": null}, "cut": false});
    std::fs::write(folder.join("readme.json"), file.to_string()).unwrap();
}

fn file_of(sign: char) -> String {
    format!("picture-{}.png", sign.to_string().repeat(64))
}

fn p(words: &str) -> Value {
    json!({"t": "p", "text": [{"s": words}]})
}

fn a_picture(sign: char, alt: &str) -> Value {
    json!({"t": "picture", "name": format!("p{sign}"), "alt": alt})
}

/// Goes to the list with this one entry, and to its page.
fn its_page(shell: &Entity<Shell>, home: &Home, more: Value, cx: &mut VisualTestContext) {
    browse(shell, home, &[listed("mod", "elif/notes", "notes", 'a', more)], cx);
    assert!(click_on(cx, &card("elif/notes", 'a')));
}

/// Presses what has this selector, as somebody who has seen it.
fn press_seen(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    read_it(cx);
    click_on(cx, selector)
}

/// The button below the README, with the keyboard: it may be out of sight.
fn all_or_less(cx: &mut VisualTestContext) {
    cx.update(|window, cx| go_to("readme all".into(), window, cx));
    cx.run_until_parked();
    read_it(cx);
    press(cx, "enter");
    cx.run_until_parked();
}

const NONE: &str = "The README cannot be shown here.";

#[gpui::test]
fn the_page_shows_the_beginning_of_the_readme_and_all_of_it_when_asked(cx: &mut TestAppContext) {
    let home = Home::new("readme");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(3000.)));
    open(&shell, &home.0, cx);
    let long = "Counts what you sell. ".repeat(60);
    let link = json!({"t": "p", "text": [{"s": "Read "}, {"s": "the guide", "to": "https://example.com/guide"}]});
    readme(&home, 'a', json!([p("What you get"), link, p(&long), p(&"b".repeat(300)), p("The very end")]), &[]);
    browse(&shell, &home, &[listed("mod", "elif/notes", "notes", 'a', json!({}))], cx);
    assert!(shell.read_with(cx, |s, _| s.mods.opened.is_none()), "nobody opened it");
    assert!(click_on(cx, &card("elif/notes", 'a')));
    assert!(seen(cx, "README, in the words of elif:") && seen(cx, "What you get") && !seen(cx, "The very end"));

    // Where a link leads stands there, and it opens by a press and not by one that came too early.
    assert!(seen(cx, "https://example.com/guide") && click_on(cx, "link https://example.com/guide"));
    assert_eq!(cx.opened_url(), None);
    assert!(press_seen(cx, "link https://example.com/guide"));
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/guide"));
    let said = told(cx);
    assert!(said.contains("README, in the words of elif:") && said.contains("Read the guide"), "{said}");

    all_or_less(cx);
    assert!(seen(cx, "The very end") && shows(cx, "button Show less"));
    all_or_less(cx);
    assert!(!seen(cx, "The very end") && shows(cx, "button Show all of it"));
    press(cx, "escape");
    cx.run_until_parked();
    assert!(shows(cx, "field search") && shell.read_with(cx, |s, _| s.mods.opened.is_none()));
}

#[gpui::test]
fn a_link_is_reached_and_opened_with_the_keyboard(cx: &mut TestAppContext) {
    let home = Home::new("readme-keys");
    let (_, shell, cx) = at_work(cx);
    open(&shell, &home.0, cx);
    readme(&home, 'a', json!([{"t": "p", "text": [{"s": "x", "to": "https://example.com/guide"}]}]), &[]);
    its_page(&shell, &home, json!({}), cx);
    read_it(cx);
    // Back, Install, Open on GitHub, and then the link.
    for _ in 0..3 {
        press(cx, "tab");
        cx.run_until_parked();
    }
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/guide"));

    // Where weavr.dev had to cut it, that is said at its end.
    let (file, rest) = (home.0.join("github/mods/elif/notes/readme.json"), "The rest of it is on GitHub.");
    assert!(!seen(cx, rest));
    let cut = std::fs::read_to_string(&file).unwrap().replace(r#""cut":false"#, r#""cut":true"#);
    std::fs::write(&file, cut).unwrap();
    its_page(&shell, &home, json!({}), cx);
    assert!(seen(cx, rest));
}

/// Without it the page is as it was, with one line; and what stands above is where it is with it.
#[gpui::test]
fn a_readme_that_cannot_be_shown_leaves_the_page_as_it_was(cx: &mut TestAppContext) {
    let home = Home::new("readme-none");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    open(&shell, &home.0, cx);
    let may = json!({"permissions": {"notify": true}});
    let above = |cx: &mut VisualTestContext| {
        let words =
            ["button Install", "words Nobody at Weavr has looked at it", "words Show you notices, always with its own name"];
        words.map(|words| cx.debug_bounds(words).unwrap())
    };
    let file = home.0.join("github/mods/elif/notes/readme.json");
    readme(&home, 'a', json!([p("Installed. Somebody at Weavr has looked at this version.")]), &[]);
    its_page(&shell, &home, may.clone(), cx);
    let (with, frame) = (above(cx), cx.debug_bounds("readme").unwrap());
    assert!(!seen(cx, NONE) && frame.top() > with[2].bottom(), "what it may do stands above the words of a stranger");
    let theirs = cx.debug_bounds("words Installed. Somebody at Weavr has looked at this version.").unwrap();
    assert!(theirs.top() > frame.top() && theirs.bottom() < frame.bottom() && theirs.left() > frame.left());

    let good = std::fs::read_to_string(&file).unwrap();
    let large = good.replace("Installed.", &"x".repeat(250_000));
    let other = good.replace(&"a".repeat(40), &"b".repeat(40));
    for (what, text) in
        [("nothing", None), ("broken", Some("{".to_owned())), ("too large", Some(large)), ("of another commit", Some(other))]
    {
        let _ = std::fs::remove_file(&file);
        text.iter().for_each(|text| std::fs::write(&file, text).unwrap());
        its_page(&shell, &home, may.clone(), cx);
        assert!(seen(cx, NONE) && cx.debug_bounds("readme").is_none(), "{what}");
        assert_eq!(above(cx), with, "{what}");
    }
}

#[gpui::test]
fn its_pictures_are_on_its_page_and_nowhere_else(cx: &mut TestAppContext) {
    let home = Home::new("readme-pictures");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(3000.)));
    open(&shell, &home.0, cx);
    let long = p(&"Counts what you sell. ".repeat(60));
    readme(
        &home,
        'a',
        json!([a_picture('1', "The list"), a_picture('2', "Broken"), long, long, a_picture('3', "Later")]),
        &['1', '2', '3'],
    );
    let put = |sign: char, bytes: &[u8]| std::fs::write(home.0.join("github").join(file_of(sign)), bytes).unwrap();
    put('1', PNG);
    // It could be drawn, but it is not what weavr.dev makes.
    put('2', &[PNG, b"more"].concat());
    put('3', PNG);
    browse(&shell, &home, &[listed("mod", "elif/notes", "notes", 'a', json!({}))], cx);
    assert!(!shows(cx, "picture 0"), "none on a card");
    assert!(click_on(cx, &card("elif/notes", 'a')));
    let come = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.opened.as_ref().unwrap().come());
    assert_eq!(come(cx), [true, false], "and only those that are shown are asked for");
    assert!(!seen(cx, "The list") && seen(cx, "Broken"), "words stand in for one that is not good");
    let (first, second) = (cx.debug_bounds("picture 0").unwrap(), cx.debug_bounds("picture 1").unwrap());
    assert_eq!(first.size, second.size, "its room does not depend on whether it came");
    let words = cx.debug_bounds("words Broken").unwrap().intersect(&second);
    assert!(words.size.width >= px(30.) && words.size.height >= px(14.), "also in a small one they can be read: {words:?}");
    let said = told(cx);
    assert!(said.contains("The list") && said.contains("Broken"), "{said}");
    all_or_less(cx);
    assert_eq!(come(cx), [true, false, true]);
    // The page of a mod that was looked at is the same.
    its_page(&shell, &home, json!({"checked": true}), cx);
    assert_eq!(come(cx), [true, false]);
}

/// What was asked for one page does not come to the next.
#[gpui::test]
fn a_late_answer_is_for_nobody(cx: &mut TestAppContext) {
    let home = Home::new("readme-late");
    let (_, shell, cx) = at_work(cx);
    open(&shell, &home.0, cx);
    readme(&home, 'a', json!([p("What you get")]), &[]);
    // Nothing is asked for the second: it is of no commit.
    let two = [
        listed("mod", "elif/notes", "notes", 'a', json!({})),
        listed("mod", "can/notes", "notes", 'a', json!({"from": "can/notes"})),
    ];
    browse(&shell, &home, &two, cx);
    let entries = shell.read_with(cx, |s, _| s.mods.gallery.clone()).unwrap();
    // Drawn, so that it is asked for, but nothing else goes on.
    let show = |entry: usize, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            s.mods.pages.clear();
            s.open_entry(&entries[entry], window, cx);
            s.keep_readme(window, cx);
        });
    };
    show(0, cx);
    show(1, cx);
    cx.run_until_parked();
    assert!(seen(cx, "by can") && seen(cx, NONE) && !seen(cx, "What you get"));
}

/// `remote-2` R-8: on a page where Escape goes back first, the key ends a sharing whose code nobody
/// has used, and the page stays.
#[gpui::test]
fn the_key_that_cuts_everybody_off_works_on_the_page_of_an_entry(cx: &mut TestAppContext) {
    let home = Home::new("cut");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    let waits = RemoteShared {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: id(1),
        alias: "api".into(),
        types: false,
        since_ms: 0,
        expires_at: "2099-01-01T00:00:00Z".into(),
        code: PairState::Waiting { expires_in_secs: 290 },
        used_at_ms: None,
        visits: 0,
        here: false,
        last_here_ms: None,
        typed: false,
        on_sign: false,
        ended: false,
    };
    fake.look.remote = Some(RemoteStatus { shared: vec![waits], ..RemoteStatus::default() });
    fake.show(cx);
    open(&shell, &home.0, cx);
    let entry = listed("mod", "elif/notes", "notes", 'a', json!({}));
    browse(&shell, &home, &[entry], cx);
    assert!(click_on(cx, &card("elif/notes", 'a')) && seen(cx, "In the words of elif:"));
    fake.asked.clear();
    press(cx, "ctrl-shift-k");
    fake.run(cx);
    let ends = |r: &Request| matches!(r, Request::Revoke { grant_id, capability: None } if grant_id == "grt_1");
    assert_eq!(fake.asked.iter().filter(|r| ends(r)).count(), 1, "{:?}", fake.asked);
    assert!(seen(cx, "In the words of elif:"), "the page stays");
}

/// I-2, I-3 (AC-6, AC-12).
#[gpui::test]
fn a_theme_is_used_after_another_press_and_names_the_mods_it_misses(cx: &mut TestAppContext) {
    let home = Home::new("theme");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    open(&shell, &home.0, cx);
    let panels = json!([{"mod": "notes", "side": "right"}, {"mod": "clock", "side": "bottom"}]);
    home.write("designs", "dusk", json!({"name": "Dusk", "panels": panels}), &[]);
    let github = home.0.join("github/deniz");
    std::fs::create_dir_all(&github).unwrap();
    std::fs::rename(home.0.join("designs/dusk"), github.join("theme-dusk")).unwrap();
    let list = [
        listed("design", "deniz/theme-dusk", "dusk", 'a', json!({"name": "Dusk"})),
        listed("mod", "elif/notes", "notes", 'a', json!({})),
        listed("mod", "can/notes", "notes", 'a', json!({})),
        listed("mod", "can/other", "other", 'a', json!({})),
    ];
    browse(&shell, &home, &list, cx);
    assert!(click_on(cx, &theme("deniz/theme-dusk", 'a')) && click_seen(cx, "Install"));
    let used = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.mods.decided.design.clone());
    assert_eq!(used(cx), None, "it changes nothing by itself");
    let cards = |cx: &mut VisualTestContext| ["elif/notes", "can/notes", "can/other"].map(|place| shows(cx, &card(place, 'a')));
    assert_eq!(cards(cx), [true, true, false]);
    assert!(seen(cx, "Not here: notes, clock") && shell.read_with(cx, |s, _| s.mods.all.is_empty()));
    assert!(click_seen(cx, "Use"));
    assert_eq!(used(cx).as_deref(), Some("dusk"));
    assert!(seen(cx, "In use") && !shows(cx, "button Use"));
    // A press on one of them leads to its page, and back to the theme.
    press(cx, "pagedown");
    assert!(click_on(cx, &card("can/notes", 'a')) && seen(cx, "by can") && shows(cx, "button Install"));
    assert!(click_on(cx, "button Back") && seen(cx, "by deniz") && shows(cx, &card("can/notes", 'a')));
}

/// U-6 (AC-10, AC-14): what came with an earlier app, beside the list of today and that of tomorrow.
#[gpui::test]
fn a_copy_from_an_earlier_app_is_offered_the_one_of_its_new_repository(cx: &mut TestAppContext) {
    let home = Home::new("earlier");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    home.a_mod("notes", json!({}), "1;");
    home.write("designs", "paper", json!({}), &[]);
    std::fs::write(home.0.join("mods.json"), json!({"mods": {"notes": {"on": true, "from": "weavr"}}}).to_string()).unwrap();
    open(&shell, &home.0, cx);
    let old = |kind: &str, place: &str| json!({"kind": kind, "name": "Old", "author": "Weavr", "from": place});
    let places = ["weavr-dev/weavr-app/gallery/mods/notes", "weavr-dev/weavr-app/gallery/designs/paper"];
    browse(&shell, &home, &[old("mod", places[0]), old("design", places[1])], cx);
    assert!(!shows(cx, &format!("card {}", places[0])) && !shows(cx, &format!("theme {}", places[1])));
    let newer = |cx: &mut VisualTestContext| {
        let of = [("notes", false), ("paper", true)];
        shell.read_with(cx, |s, _| of.map(|(id, is_design)| s.mods.newer(id, is_design).cloned()))
    };
    assert!(shows(cx, "row notes") && newer(cx).iter().all(Option::is_none) && !told(cx).contains("by Weavr"));

    let new = [
        listed("mod", "weavr-dev/mod-notes", "notes", 'a', json!({})),
        listed("design", "weavr-dev/theme-paper", "paper", 'a', json!({})),
        listed("mod", "elif/notes", "notes", 'a', json!({})),
    ];
    browse(&shell, &home, &new, cx);
    for entry in newer(cx).map(Option::unwrap) {
        shell.update_in(cx, |s, window, cx| s.open_entry(&entry, window, cx));
        assert!(shows(cx, "button Update") && click_seen(cx, "Back"), "{entry:?}");
    }
    assert!(click_on(cx, &card("elif/notes", 'a')) && shows(cx, "button Install"));
}

/// U-1: a repository can be a theme that brings mods, and a mod itself. What the theme brought is
/// not a copy of that mod.
#[gpui::test]
fn a_mod_that_a_theme_brought_is_no_copy_of_another_one_from_there(cx: &mut TestAppContext) {
    let home = Home::new("both");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    home.a_mod("notes", json!({}), "1;");
    let kept = json!({"mods": {"notes": {"on": true, "from": at("deniz/dusk", 'b')}}});
    std::fs::write(home.0.join("mods.json"), kept.to_string()).unwrap();
    open(&shell, &home.0, cx);
    browse(&shell, &home, &[listed("mod", "deniz/dusk", "clock", 'a', json!({}))], cx);
    assert!(!seen(cx, "Newer version") && click_on(cx, &card("deniz/dusk", 'a')) && shows(cx, "button Install"));
    // With its own id it is one, and there is a newer one.
    browse(&shell, &home, &[listed("mod", "deniz/dusk", "notes", 'a', json!({}))], cx);
    assert!(!shows(cx, &card("deniz/dusk", 'a')) && click_seen(cx, "Update to 1.2") && shows(cx, "button Update"));
}

/// U-3, U-6: from the address in the repository of the app to the one of its own, with everything.
#[gpui::test]
fn a_copy_keeps_everything_when_it_moves_to_its_new_repository(cx: &mut TestAppContext) {
    let home = Home::new("moves");
    let (_, shell, cx) = at_work(cx);
    let github = home.publish("weavr-dev/mod-notes", "notes", json!({}), "2;");
    home.a_mod("notes", json!({}), "1;");
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    for from in ["weavr", "weavr-dev/weavr-app/gallery/mods/notes", &at("weavr-dev/weavr-app/gallery/mods/notes", 'c')] {
        std::fs::create_dir_all(home.0.join("mods-data")).unwrap();
        std::fs::write(home.0.join("mods-data/notes.json"), r#"{"seen": "yes"}"#).unwrap();
        shell.update(cx, |s, _| {
            let settings = json!({"large": true}).as_object().unwrap().clone();
            let agreed = serde_json::from_value(json!({"terminals": true})).unwrap();
            let before = Kept { on: true, from: from.into(), settings, agreed, ..Kept::default() };
            s.mods.decided.mods.insert("notes".into(), before);
        });
        let before = kept(&shell, cx);
        install(&shell, "weavr-dev/mod-notes", 'a', cx);
        assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"), "nobody knows whether it was changed");
        let after = kept(&shell, cx);
        assert_eq!(after.from, at("weavr-dev/mod-notes", 'a'));
        assert_eq!((after.on, &after.settings, &after.agreed), (true, &before.settings, &before.agreed), "{from}");
        let data = std::fs::read_to_string(home.0.join("mods-data/notes.json")).unwrap();
        assert!(data.contains("yes"), "{from}: {data}");
        assert!(!shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Permit(_)))));
    }
}

#[gpui::test]
fn each_one_of_the_gallery_works(cx: &mut TestAppContext) {
    let home = Home::new("ours");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1900.), px(1000.)));
    fake.stage(&[(1, "waiting"), (2, "working")]);
    fake.show(cx);
    open(&shell, &home.0, cx);
    for one in gallery::all() {
        shell.update_in(cx, |s, window, cx| s.bring_in(one.wish(), window, cx));
        cx.run_until_parked();
        if one.is_design {
            shell.update_in(cx, |s, window, cx| s.choose_design(Some(&one.id), window, cx));
            let (design, found) = shell.read_with(cx, |s, _| (s.mods.design().cloned(), format!("{:?}", s.mods.designs)));
            let design = design.unwrap_or_else(|| panic!("{}: {found}", one.id));
            assert_eq!((design.id.as_str(), design.not_used), (one.id.as_str(), Vec::new()));
            continue;
        }
        // One that starts a program asks GitHub or git: its script is tried in `tests/gallery.rs`.
        if !one.starts_nothing() {
            shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
            continue;
        }
        assert!(click_seen(cx, "Turn on"), "{}", one.id);
        let m = |cx: &mut VisualTestContext| {
            shell.read_with(cx, |s, _| s.mods.get(&one.id).map(|m| (m.view.is_some(), m.trouble(), m.stopped)))
        };
        until(&mut fake, &shell, cx, &one.id, |cx| m(cx) == Some((true, None, None)));
    }
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Mods, window, cx));
    fake.run(cx);
    assert!(seen(cx, "Agent board") && seen(cx, "Control room"));
}

// ---- in the column and its strip (`arrange-1`) ----

/// Two mods with a panel each and one without, in a window with a small column.
fn three_mods<'a>(home: &Home, strip: Strip, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { column: false, strip, ..Settings::default() }, cx, |_| {});
    cx.simulate_resize(size(px(1500.), px(900.)));
    for (id, side) in [("board", "right"), ("to-do", "left")] {
        home.a_mod(id, json!({"panel": {"side": side, "size": 300}}), &format!(r#"weavr.view(() => ui.text("here is {id}"));"#));
    }
    home.a_mod("quiet", json!({}), "");
    open(&shell, &home.0, cx);
    for id in ["board", "to-do", "quiet"] {
        turn_on(&shell, id, cx);
    }
    until(&mut fake, &shell, cx, "the panels", |cx| seen(cx, "here is board") && seen(cx, "here is to-do"));
    (fake, shell, cx)
}

fn place(cx: &mut VisualTestContext, selector: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = place(cx, selector).unwrap_or_else(|| panic!("no {selector}")).center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// AC-8, and AC-2 for this part.
#[gpui::test]
fn ac_8_a_panel_is_shown_and_hidden_from_the_strip(cx: &mut TestAppContext) {
    for strip in [Strip::Icons, Strip::Names] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("strip-{strip:?}"));
        let (mut fake, shell, cx) = three_mods(&home, strip, &mut cx);
        assert!(place(cx, "mod quiet shown").is_none() && place(cx, "mod quiet hidden").is_none(), "it has no panel");
        let wide = shell.update_in(cx, |s, window, _| s.panes_area(window).width);
        press_on(cx, "mod board shown");
        assert!(place(cx, "panel board").is_none() && place(cx, "panel to-do").is_some());
        assert_eq!(shell.update_in(cx, |s, window, _| s.panes_area(window).width), wide + 300);
        // Its row stays where it was, and brings the panel back.
        press_on(cx, "mod board hidden");
        fake.run(cx);
        assert!(place(cx, "panel board").is_some());
        // As high as in the open column, where that has its side for itself.
        shell.update_in(cx, |s, _, cx| s.change_kept("to-do", cx, |kept| kept.side = Some(Side::Right)));
        let rows = |cx: &mut VisualTestContext| {
            ["mods part", "mod board shown", "mod to-do shown"].map(|row| place(cx, row).map(|b| (b.top(), b.bottom())))
        };
        let before = rows(cx);
        assert!(before.iter().all(Option::is_some));
        shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
        assert_eq!(rows(cx), before);
    }
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn width_of_terminals(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> i32 {
    cx.run_until_parked();
    shell.update_in(cx, |s, window, _| i32::from(s.panes_area(window).width))
}

/// AC-8: small, peeked at and pinned, at both sides.
#[gpui::test]
fn ac_8_a_panel_can_be_small_and_is_peeked_at(cx: &mut TestAppContext) {
    let home = Home::new("small");
    let (mut fake, shell, cx) = three_mods(&home, Strip::Icons, cx);
    for (id, at_right) in [("board", true), ("to-do", false)] {
        let (panel, letters) = (format!("panel {id}"), format!("small {id}"));
        let wide = width_of_terminals(&shell, cx);
        let before = place(cx, &panel).unwrap();
        press_on(cx, &format!("shrink {id}"));
        assert!(place(cx, &panel).is_none(), "{id}: it is still there");
        let strip = place(cx, &letters).unwrap();
        assert!(strip.bottom() <= before.bottom(), "{id}: {strip:?} is cut by the window: {before:?}");
        // `arrange-4` 3.1: the strip is at the edge of the window, and the same as that of the list,
        // which comes first in it.
        let list = place(cx, "strip").unwrap();
        let edge =
            if at_right { strip.right() == before.right() } else { strip.left() == list.left() && strip.top() > list.bottom() };
        assert!(edge, "{id}: {strip:?} is not at the edge beside {before:?} and {list:?}");
        let more = if at_right { 300 - 46 } else { 300 };
        assert_eq!(width_of_terminals(&shell, cx), wide + more);
        // The pointer that made it small opens nothing; one that comes and rests does.
        cx.simulate_mouse_move(point(px(700.), px(500.)), None, Modifiers::default());
        wait(cx, 600);
        assert!(place(cx, &panel).is_none());
        cx.simulate_mouse_move(strip.center(), None, Modifiers::default());
        wait(cx, 160);
        assert!(place(cx, &panel).is_none(), "{id}: too early");
        wait(cx, 20);
        assert_eq!(place(cx, &panel).unwrap().size.width, px(300.));
        assert!(!place(cx, &panel).unwrap().intersects(&strip), "{id}: it covers its letters");
        if !at_right {
            assert_eq!(place(cx, &panel).unwrap().left(), list.right(), "{id}: it covers the signs of the list");
        }
        assert_eq!(width_of_terminals(&shell, cx), wide + more, "{id}: a look moved the terminals");
        cx.simulate_mouse_move(point(px(700.), px(500.)), None, Modifiers::default());
        wait(cx, 300);
        assert!(place(cx, &panel).is_none(), "{id}: it stayed");
        // A press for a finger, and the pin.
        press_on(cx, &letters);
        press_on(cx, &format!("pin {id}"));
        fake.run(cx);
        assert_eq!(place(cx, &panel), Some(before));
        assert_eq!(width_of_terminals(&shell, cx), wide);
    }
}

/// Below the last letters of a strip nothing is meant: only what lies there already stays.
#[gpui::test]
fn the_empty_end_of_a_strip_opens_nothing(cx: &mut TestAppContext) {
    let home = Home::new("small-empty");
    let (_, _, cx) = three_mods(&home, Strip::Icons, cx);
    press_on(cx, "shrink board");
    let letters = place(cx, "small board").unwrap();
    let empty = point(letters.center().x, letters.bottom() + px(200.));
    cx.simulate_mouse_move(point(px(700.), px(500.)), None, Modifiers::default());
    wait(cx, 600);
    cx.simulate_mouse_move(empty, None, Modifiers::default());
    wait(cx, 600);
    assert!(place(cx, "panel board").is_none(), "it opened beside its letters");
    cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
    wait(cx, 200);
    assert!(place(cx, "panel board").is_some());
    cx.simulate_mouse_move(empty, None, Modifiers::default());
    wait(cx, 600);
    assert!(place(cx, "panel board").is_some(), "it closed on the way to it");
}

/// AC-8: what is small stays so, can be hidden, and gives way in a small window.
#[gpui::test]
fn ac_8_a_small_panel_is_kept_and_hidden(cx: &mut TestAppContext) {
    let home = Home::new("small-kept");
    let (mut fake, shell, cx) = three_mods(&home, Strip::Icons, cx);
    press_on(cx, "shrink board");
    assert!(std::fs::read_to_string(home.0.join("mods.json")).unwrap().contains("\"small\": true"));
    press_on(cx, "mod board shown");
    assert!(place(cx, "small board").is_none() && place(cx, "mod board hidden").is_some());
    press_on(cx, "mod board hidden");
    assert!(place(cx, "small board").is_some() && place(cx, "panel board").is_none());
    cx.simulate_resize(size(px(500.), px(500.)));
    fake.run(cx);
    assert!(place(cx, "small board").is_none());
    shell.update_in(cx, |s, window, cx| s.show_panel("board", true, window, cx));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Mod(_)))) && seen(cx, "here is board"));
}

/// AC-8: what is being typed into it is not taken away.
#[gpui::test]
fn ac_8_a_look_stays_while_its_field_is_typed_in(cx: &mut TestAppContext) {
    let home = Home::new("small-field");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let list = r#"weavr.view(() => ui.column(ui.text("here"), ui.field("new", {label: "New", enter: () => {}})));"#;
    home.a_mod("list", json!({"panel": {"side": "right", "size": 300}}), list);
    open(&shell, &home.0, cx);
    turn_on(&shell, "list", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "here"));
    press_on(cx, "shrink list");
    press_on(cx, "small list");
    let field = shell.read_with(cx, |s, _| s.mods.get("list").unwrap().field("new").cloned()).unwrap();
    cx.update(|window, cx| window.focus(&field.read(cx).focus.clone(), cx));
    cx.simulate_mouse_move(point(px(500.), px(500.)), None, Modifiers::default());
    wait(cx, 600);
    assert!(place(cx, "panel list").is_some(), "it closed over what was being typed");
    // A press beside it ends that, and the keyboard is the terminal's again.
    cx.simulate_click(point(px(500.), px(500.)), Modifiers::default());
    cx.run_until_parked();
    assert!(place(cx, "panel list").is_none());
    assert!(!cx.update(|window, cx| field.read(cx).focus.is_focused(window)));
}

/// `count-1` M-4: what the app noted about a mod and the gallery, and whether it would be named.
fn noted(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Option<bool>, usize) {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| (s.mods.kept("notes").listed, s.mods.decided.counted(|_| true).len()))
}

/// AC-3: from the gallery, taken off the list later, and a list that does not come.
#[gpui::test]
fn ac_3_a_mod_chosen_in_the_gallery_is_noted_and_the_next_list_corrects_it(cx: &mut TestAppContext) {
    let home = Home::new("count-listed");
    let (_, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1000.), px(900.)));
    home.publish("elif/notes", "notes", json!({}), "1;");
    open(&shell, &home.0, cx);
    let there = [listed("mod", "elif/notes", "notes", 'a', json!({}))];
    browse(&shell, &home, &there, cx);
    assert!(click_on(cx, &card("elif/notes", 'a')) && click_seen(cx, "Install"));
    cx.run_until_parked();
    assert_eq!(noted(&shell, cx), (Some(true), 0), "it is not on yet");
    assert!(click_seen(cx, "Turn on"));
    assert_eq!(noted(&shell, cx), (Some(true), 1));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(home.0.join("mods.json")).unwrap()).unwrap();
    assert_eq!(written["mods"]["notes"]["listed"], json!(true));

    // Another mod of the same repository is not this one.
    browse(&shell, &home, &[listed("mod", "elif/notes", "clock", 'a', json!({}))], cx);
    assert_eq!(noted(&shell, cx), (Some(false), 0));
    browse(&shell, &home, &there, cx);
    assert_eq!(noted(&shell, cx), (Some(true), 1));
    std::fs::write(home.0.join("github/gallery.json"), "<html>").unwrap();
    shell.update(cx, |s, cx| s.look_in_gallery(cx));
    assert_eq!(noted(&shell, cx), (Some(true), 1), "no list came: nothing is known better");
    browse(&shell, &home, &[listed("design", "elif/notes", "notes", 'a', json!({}))], cx);
    assert_eq!(noted(&shell, cx), (Some(false), 0), "a theme is not the mod");
}

/// AC-3: an address says nothing about the gallery, and a mod from elsewhere starts anew.
#[gpui::test]
fn ac_3_a_mod_from_an_address_is_not_in_the_gallery_until_a_list_says_so(cx: &mut TestAppContext) {
    let home = Home::new("count-typed");
    let (_, shell, cx) = at_work(cx);
    home.publish("elif/notes", "notes", json!({}), "1;");
    let github = home.publish("deniz/notes", "notes", json!({}), "2;");
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| s.mods.nearby = Some(github));
    install(&shell, "elif/notes", 'a', cx);
    assert!(click_seen(cx, "Turn on"));
    assert_eq!(noted(&shell, cx), (None, 0));
    browse(&shell, &home, &[listed("mod", "elif/notes", "notes", 'a', json!({}))], cx);
    assert_eq!(noted(&shell, cx), (Some(true), 1));
    install(&shell, "deniz/notes", 'a', cx);
    assert!(asks_to_replace(&shell, cx) && click_seen(cx, "Replace"));
    assert_eq!(noted(&shell, cx), (None, 0), "it is another mod now");
}

/// `count-1` M-3: what the service is told is how it is now, after each change once.
#[gpui::test]
fn the_service_hears_which_mods_of_the_gallery_are_on(cx: &mut TestAppContext) {
    let home = Home::new("count-told");
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.count = Some(weavr_client::CountView::default()));
    let github = home.publish("weavr-dev/mod-notes", "notes", json!({}), "1;");
    open(&shell, &home.0, cx);
    shell.update(cx, |s, _| (s.mods.nearby, s.count.app) = (Some(github), Some("1.0.22".into())));
    let told = |fake: &mut Fake, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(3));
        fake.run(cx);
        let mods = |r: &Request| if let Request::CountApp { mods, .. } = r { Some(mods.clone()) } else { None };
        fake.asked.iter().filter_map(mods).collect::<Vec<_>>()
    };
    let (none, notes) = (Vec::new(), vec!["weavr-dev/mod-notes".to_owned()]);
    assert_eq!(told(&mut fake, cx), std::slice::from_ref(&none));
    install(&shell, "weavr-dev/mod-notes", 'a', cx);
    assert!(click_seen(cx, "Turn on"));
    assert_eq!(told(&mut fake, cx), [none.clone(), notes.clone()]);
    shell.update_in(cx, |s, window, cx| s.turn_mod("notes", false, window, cx));
    shell.update_in(cx, |s, window, cx| s.turn_mod("notes", true, window, cx));
    assert!(click_seen(cx, "Turn on"));
    assert_eq!(told(&mut fake, cx).len(), 2, "off and on again at once is no news");
    shell.update_in(cx, |s, window, cx| s.turn_mod("notes", false, window, cx));
    assert_eq!(told(&mut fake, cx), [none.clone(), notes, none]);
}

// ---- sides (`arrange-4`) ----

/// One panel each at these sides, in the order of their names, in a window of 1500 by 900.
fn at_sides<'a>(
    home: &Home,
    settings: Settings,
    panels: &[(&str, &str, u16)],
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(settings, cx, |_| {});
    cx.simulate_resize(size(px(1500.), px(900.)));
    for (id, side, size) in panels {
        let panel = json!({"panel": {"side": side, "size": size}});
        home.a_mod(id, panel, &format!(r#"weavr.view(() => ui.text("here is {id}"));"#));
    }
    open(&shell, &home.0, cx);
    for (id, ..) in panels {
        turn_on(&shell, id, cx);
    }
    until(&mut fake, &shell, cx, "the panels", |cx| panels.iter().all(|(id, ..)| seen(cx, &format!("here is {id}"))));
    (fake, shell, cx)
}

type Four = (f32, f32, f32, f32);

/// Left, top, width and height.
fn four(place: gpui::Bounds<gpui::Pixels>) -> Four {
    (place.left().into(), place.top().into(), place.size.width.into(), place.size.height.into())
}

/// Where the terminals are, by what the panes are put into and by their headers.
fn terminals(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Four {
    cx.run_until_parked();
    let place = shell.update_in(cx, |s, window, _| in_pixels(s.panes_area(window)) + s.panes_corner(window));
    let [api, tests] = [1, 2].map(|n| place_of_header(n, cx));
    let beside = [api.left() - place.left(), api.top() - place.top(), tests.right() - place.right()];
    assert!(beside.iter().all(|by| by.abs() <= px(2.)), "{place:?}: {api:?} {tests:?}");
    four(place)
}

fn place_of_header(n: u8, cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    place(cx, &format!("header {}", id(n))).unwrap()
}

/// AC-12: panels at their sides, as the release before put them.
#[gpui::test]
fn ac_12_panels_stand_where_they_stood(cx: &mut TestAppContext) {
    let open = Settings::default;
    let hidden = || Settings { column: false, strip: Strip::Hidden, ..Settings::default() };
    type Case<'a> = (Settings, &'a [(&'a str, &'a str, u16)], (f32, f32), &'a [Four], Four);
    let table: [Case; 9] = [
        (open(), &[("first", "right", 320)], (1500., 900.), &[(1180., 44., 320., 856.)], (268., 44., 912., 856.)),
        (open(), &[("first", "top", 160)], (1500., 900.), &[(268., 44., 1232., 160.)], (268., 204., 1232., 696.)),
        (open(), &[("first", "bottom", 160)], (1500., 900.), &[(268., 740., 1232., 160.)], (268., 44., 1232., 696.)),
        (hidden(), &[("first", "left", 320)], (1500., 900.), &[(0., 44., 320., 856.)], (320., 44., 1180., 856.)),
        (hidden(), &[("first", "right", 320)], (1000., 900.), &[(680., 44., 320., 856.)], (0., 44., 680., 856.)),
        // As wide and as high as there is room for.
        (open(), &[("first", "right", 900)], (1500., 900.), &[(748., 44., 752., 856.)], (268., 44., 480., 856.)),
        (open(), &[("first", "right", 320)], (1000., 900.), &[(712., 44., 288., 856.)], (232., 44., 480., 856.)),
        (open(), &[("first", "bottom", 160)], (1500., 400.), &[(268., 284., 1232., 116.)], (268., 44., 1232., 240.)),
        (
            open(),
            &[("first", "right", 320), ("second", "bottom", 160), ("third", "top", 100)],
            (1500., 900.),
            &[(1180., 44., 320., 856.), (268., 740., 912., 160.), (268., 44., 912., 100.)],
            (268., 144., 912., 596.),
        ),
    ];
    for (n, (settings, panels, (width, height), expected, left)) in table.into_iter().enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("stood-{n}"));
        let (_fake, shell, cx) = at_sides(&home, settings, panels, &mut cx);
        cx.simulate_resize(size(px(width), px(height)));
        for ((id, ..), room) in panels.iter().zip(expected) {
            assert_eq!(four(place(cx, &format!("panel {id}")).unwrap()), *room, "{panels:?} in {width} by {height}");
        }
        assert_eq!(terminals(&shell, cx), left, "{panels:?} in {width} by {height}");
    }
}

/// AC-12: the differences of 3.8. What stands at one side shares it, and the bottom is between the
/// sides whichever panel comes first.
#[gpui::test]
fn ac_12_what_stands_at_one_side_shares_it(cx: &mut TestAppContext) {
    type Case<'a> = (&'a [(&'a str, &'a str, u16)], Four, &'a [Four], Four);
    let list = (0., 0., 268., 900.);
    let table: [Case; 4] = [
        (
            &[("first", "right", 320), ("second", "right", 500)],
            list,
            &[(1000., 44., 500., 428.), (1000., 472., 500., 428.)],
            (268., 44., 732., 856.),
        ),
        (&[("first", "left", 320)], (0., 0., 320., 540.), &[(0., 540., 320., 360.)], (320., 44., 1180., 856.)),
        (
            &[("first", "bottom", 160), ("second", "bottom", 48)],
            list,
            &[(268., 740., 616., 160.), (884., 740., 616., 160.)],
            (268., 44., 1232., 696.),
        ),
        (
            &[("first", "bottom", 160), ("second", "right", 320)],
            list,
            &[(268., 740., 912., 160.), (1180., 44., 320., 856.)],
            (268., 44., 912., 696.),
        ),
    ];
    for (n, (panels, column, expected, left)) in table.into_iter().enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("share-{n}"));
        let (_fake, shell, cx) = at_sides(&home, Settings::default(), panels, &mut cx);
        assert_eq!(four(place(cx, "column").unwrap()), column, "{panels:?}");
        for ((id, ..), room) in panels.iter().zip(expected) {
            assert_eq!(four(place(cx, &format!("panel {id}")).unwrap()), *room, "{id} of {panels:?}");
        }
        assert_eq!(terminals(&shell, cx), left, "{panels:?}");
    }
}

/// AC-2: one pixel to both sides of each limit, first at the right, then at the left. In the strip
/// it can be looked at, and what its owner chose stays.
#[gpui::test]
fn ac_2_a_panel_without_room_has_its_letters_in_a_strip(cx: &mut TestAppContext) {
    let home = Home::new("no-room");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 320)], cx);
    let table = [
        (872., "column", "panel first"),
        (871., "column", "small first"),
        (738., "column", "small first"),
        (737., "strip", "small first"),
        (560., "strip", "small first"),
    ];
    for (width, list, panel) in table.into_iter().chain(table.into_iter().rev()) {
        cx.simulate_resize(size(px(width), px(700.)));
        let seen = |cx: &mut VisualTestContext, names: [&'static str; 2]| names.map(|name| place(cx, name).is_some());
        assert_eq!(seen(cx, ["column", "strip"]), [list == "column", list == "strip"], "{width}");
        assert_eq!(seen(cx, ["panel first", "small first"]), [panel == "panel first", panel == "small first"], "{width}");
        // Its row says that it is not there; a press brings it over the terminals.
        assert_eq!(place(cx, "mod first shown").is_some(), panel == "panel first", "{width}");
    }
    cx.simulate_resize(size(px(800.), px(700.)));
    fake.run(cx);
    let sizes = [1, 2].map(|n| fake.sizes_of(n));
    let letters = place(cx, "small first").unwrap();
    assert_eq!((letters.right(), letters.top()), (px(800.), px(44.)));
    cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
    wait(cx, 200);
    assert_eq!(place(cx, "panel first").unwrap().size.width, px(320.));
    assert!(place(cx, "pin first").is_none());
    press_on(cx, "no room first");
    assert!(place(cx, "panel first").is_some() && !shell.read_with(cx, |s, _| s.mods.kept("first").small));
    cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
    wait(cx, 300);
    assert!(place(cx, "panel first").is_none());
    press_on(cx, "mod first hidden");
    assert!(shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::Mod(id)) if id == "first")));
    fake.run(cx);
    assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes, "a look gave a terminal another size");
}

#[gpui::test]
fn ac_2_a_low_window_has_the_letters_below_the_terminals(cx: &mut TestAppContext) {
    let home = Home::new("low");
    let (_fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "bottom", 160), ("second", "right", 320)], cx);
    cx.simulate_resize(size(px(1500.), px(332.)));
    assert_eq!(four(place(cx, "panel first").unwrap()), (268., 284., 912., 48.));
    cx.simulate_resize(size(px(1500.), px(331.)));
    assert!(place(cx, "panel first").is_none());
    let letters = place(cx, "small first").unwrap();
    assert_eq!((letters.left(), letters.bottom()), (px(268.), px(331.)));
    assert_eq!(terminals(&shell, cx), (268., 44., 912., 249.));
    cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
    wait(cx, 200);
    let panel = place(cx, "panel first").unwrap();
    assert_eq!((panel.left(), panel.size.width), (px(268.), px(912.)));
    assert!((panel.bottom() - px(331. - 38.)).abs() < px(1.), "it lies above its letters: {panel:?}");
    // Its button says why it does not stay, and does nothing.
    assert!(place(cx, "pin first").is_none());
    press_on(cx, "no room first");
    assert!(place(cx, "panel first").is_some() && !shell.read_with(cx, |s, _| s.mods.kept("first").small));
    // From the letters to the panel it stays.
    cx.simulate_mouse_move(panel.center(), None, Modifiers::default());
    wait(cx, 1_000);
    assert!(place(cx, "panel first").is_some());
    cx.simulate_resize(size(px(1500.), px(332.)));
    assert_eq!(four(place(cx, "panel first").unwrap()), (268., 284., 912., 48.), "as before");
    assert!(place(cx, "small first").is_none());
    // Made small by its owner it stays so, and a narrow window has no strip at all.
    shell.update_in(cx, |s, window, cx| s.shrink_panel("first", true, window, cx));
    cx.simulate_resize(size(px(1500.), px(900.)));
    assert!(place(cx, "small first").is_some());
    cx.simulate_resize(size(px(559.), px(900.)));
    assert!(place(cx, "small first").is_none() && place(cx, "panel first").is_none());
}

/// 3.1: with the list open the letters of a small panel stand at the edge of the window, and the list
/// beside them. Each is looked at and pulled where it is drawn.
#[gpui::test]
fn letters_at_the_left_stand_beside_the_open_list(cx: &mut TestAppContext) {
    let home = Home::new("letters-left");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "left", 300)], cx);
    press_on(cx, "shrink first");
    assert_eq!(four(place(cx, "column").unwrap()), (46., 0., 268., 900.));
    let letters = place(cx, "small first").unwrap();
    assert_eq!((letters.left(), letters.top()), (px(0.), px(44.)), "beside the title bar the window is moved");
    assert_eq!(terminals(&shell, cx).0, 314.);
    let edge = place(cx, "column edge").unwrap().center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(edge + point(px(50.), px(0.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(edge + point(px(50.), px(0.)), MouseButton::Left, Modifiers::default());
    fake.run(cx);
    let (x, y, width, height) = four(place(cx, "column").unwrap());
    assert!((x, y, height) == (46., 0., 900.) && (width - 318.).abs() <= 1., "{width}");
    assert_eq!(shell.read_with(cx, |s, _| s.mods.kept("first").size), None, "a small one keeps its size");
    cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
    wait(cx, 200);
    assert_eq!(four(place(cx, "panel first").unwrap()), (46., 44., 300., 856.), "beside its letters, over the list");
}

/// AC-6: a panel at the bottom made small leaves its letters in one strip there, and is looked at
/// above it. The terminals get one new size when it becomes small, and none by the look, which takes no
/// keyboard.
#[gpui::test]
fn ac_6_a_small_panel_at_the_bottom_opens_above_its_strip(cx: &mut TestAppContext) {
    // Below the open list, a small one, and one at the right.
    let lists =
        [(true, sides::Side::Left, 268., 1232.), (false, sides::Side::Left, 46., 1454.), (true, sides::Side::Right, 0., 1232.)];
    for (n, (column, list_side, x, width)) in lists.into_iter().enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("look-bottom-{n}"));
        let settings = Settings { column, list_side, ..Settings::default() };
        let (mut fake, shell, cx) = at_sides(&home, settings, &[("first", "bottom", 160)], &mut cx);
        fake.run(cx);
        let before = [1, 2].map(|n| fake.sizes_of(n).len());
        press_on(cx, "menu of first");
        assert!(is_offered(cx, "Make it small"));
        press_on(cx, "cut Make it small");
        fake.run(cx);
        assert!(place(cx, "panel first").is_none());
        let letters = place(cx, "small first").unwrap();
        assert_eq!((letters.left(), letters.bottom()), (px(x), px(900.)));
        assert_eq!(terminals(&shell, cx), (x, 44., width, 818.), "the strip is 38 high");
        let sizes = [1, 2].map(|n| fake.sizes_of(n));
        assert!(sizes.iter().zip(before).all(|(now, before)| now.len() <= before + 1), "{before:?} {sizes:?}");

        cx.simulate_mouse_move(point(px(700.), px(400.)), None, Modifiers::default());
        wait(cx, 600);
        assert!(place(cx, "panel first").is_none(), "the pointer that made it small opened it");
        cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
        wait(cx, 160);
        assert!(place(cx, "panel first").is_none(), "too early");
        wait(cx, 20);
        assert_eq!(four(place(cx, "panel first").unwrap()), (x, 702., width, 160.));
        assert_eq!(place(cx, "small first"), Some(letters), "it covers its letters");
        // What is typed goes where it went.
        cx.simulate_input("y");
        assert_eq!(fake.typed(1), "y");
        cx.simulate_mouse_move(point(px(700.), px(720.)), None, Modifiers::default());
        wait(cx, 1_000);
        assert!(place(cx, "panel first").is_some(), "it closed under the pointer");
        cx.simulate_mouse_move(point(px(700.), px(400.)), None, Modifiers::default());
        wait(cx, 270);
        assert!(place(cx, "panel first").is_some(), "too early");
        wait(cx, 30);
        assert!(place(cx, "panel first").is_none());
        fake.run(cx);
        assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes, "a look gave a terminal another size");

        press_on(cx, "small first");
        press_on(cx, "pin first");
        fake.run(cx);
        assert_eq!(four(place(cx, "panel first").unwrap()), (x, 740., width, 160.));
        assert!(place(cx, "small first").is_none());
    }
}

/// AC-3: from the side to the bottom and back, open and small, by the button in its header, which a low
/// one has beside what it shows. It is there after a restart and comes back with "Undo".
#[gpui::test]
fn ac_3_a_panel_is_put_at_the_bottom_and_back(cx: &mut TestAppContext) {
    let home = Home::new("put-bottom");
    let mut later = cx.clone();
    let (_fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 260)], cx);
    let room = |cx: &mut VisualTestContext| place(cx, "panel first").map(four);
    let before = room(cx);
    press_on(cx, "menu of first");
    press_on(cx, "cut Put it at the bottom");
    // As high as a panel is there: its width is no height.
    let low = Some((268., 740., 1232., 160.));
    assert_eq!(room(cx), low);
    shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, "The first was moved: Bottom of the window."));
    press_on(cx, "button Undo");
    assert_eq!(room(cx), before);

    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    cx.simulate_input("the first bottom");
    press(cx, "enter");
    assert_eq!(room(cx), low, "from the command list");
    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    cx.simulate_input("make the first small");
    press(cx, "enter");
    assert!(room(cx).is_none());
    let (_other, again, other) = again(&home, Settings::default(), &mut later);
    assert_eq!(place(other, "small first").map(four), place(cx, "small first").map(four), "after a restart");
    assert_eq!(terminals(&again, other), (268., 44., 1232., 818.));

    // Its letters have the menu too, and so has the panel that is looked at.
    let letters = place(cx, "small first").unwrap().center();
    right_click(cx, letters);
    assert!(is_offered(cx, "Keep it open") && !is_offered(cx, "Make it small"));
    press(cx, "escape");
    press_on(cx, "small first");
    press_on(cx, "menu of first");
    press_on(cx, "cut Put it at the right");
    assert_eq!(place(cx, "small first").unwrap().right(), px(1500.), "it stays small");
    shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
    cx.simulate_input("keep the first open");
    press(cx, "enter");
    assert_eq!(room(cx), before);
}

/// The plan's cases: a panel of 48 alone and beside a high one. Where its owner wants its three buttons
/// they stand in it, and it is looked at as high as it is, over the one that stays open.
#[gpui::test]
fn a_low_panel_stands_alone_and_beside_a_high_one(cx: &mut TestAppContext) {
    let whole = |id: &str, cx: &mut VisualTestContext| {
        let panel = place(cx, &format!("panel {id}")).unwrap();
        for button in ["menu of", "hide"] {
            let button = place(cx, &format!("{button} {id}")).unwrap();
            assert_eq!(button.intersect(&panel), button, "{id}");
        }
        four(panel)
    };
    for alone in [true, false] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("low-{alone}"));
        let panels = [("lower", "bottom", 48), ("higher", "bottom", 160)];
        let panels = &panels[..if alone { 1 } else { 2 }];
        let (_fake, shell, cx) = at_sides(&home, Settings::default(), panels, &mut cx);
        right_click_in(cx, "panel lower");
        press_on(cx, "cut Show its buttons");
        if alone {
            assert_eq!(whole("lower", cx), (268., 852., 1232., 48.));
        } else {
            // In the order of their names, each as high as the higher.
            assert_eq!(whole("higher", cx), (268., 740., 616., 160.));
            assert_eq!(whole("lower", cx), (884., 740., 616., 160.));
        }
        press_on(cx, "menu of lower");
        press_on(cx, "cut Make it small");
        if !alone {
            assert_eq!(whole("higher", cx), (268., 702., 1232., 160.), "it stands on the strip");
        }
        let left = terminals(&shell, cx);
        assert_eq!(left, (268., 44., 1232., if alone { 818. } else { 658. }));
        let letters = place(cx, "small lower").unwrap().center();
        cx.simulate_mouse_move(letters, None, Modifiers::default());
        wait(cx, 200);
        assert_eq!(four(place(cx, "panel lower").unwrap()), (268., 814., 1232., 48.));
        // One press more and it is somewhere else or open: nothing here needs the other button.
        assert!(place(cx, "menu of lower").is_some() && place(cx, "pin lower").is_some());
        assert!(place(cx, "hide lower").is_none(), "there is room for three buttons");
        press_on(cx, "pin lower");
        assert!(place(cx, "small lower").is_none());
    }
}

fn right_click_in(cx: &mut VisualTestContext, selector: &str) {
    let at = place(cx, selector).unwrap_or_else(|| panic!("no {selector}")).center();
    right_click(cx, at);
}

/// Which of its buttons are seen: its menu, small or open, its settings, and hiding it.
fn buttons_of(id: &str, cx: &mut VisualTestContext) -> usize {
    let all = ["menu of", "shrink", "pin", "set", "hide"];
    all.iter().filter(|what| place(cx, &format!("{what} {id}")).is_some()).count()
}

/// A panel that is a line along the window has all of that line for itself. What its buttons do is in its
/// menu, and there its owner brings them back.
#[gpui::test]
fn a_low_line_has_no_buttons_until_its_owner_wants_them(cx: &mut TestAppContext) {
    for side in ["bottom", "top"] {
        let mut cx = cx.clone();
        let mut later = cx.clone();
        let home = Home::new(&format!("bare-{side}"));
        let (_fake, shell, cx) = at_sides(&home, Settings::default(), &[("line", side, 48)], &mut cx);
        let whole = place(cx, "panel line").unwrap();
        assert_eq!((buttons_of("line", cx), place(cx, "body of line").unwrap().size.width), (0, whole.size.width), "{side}");
        // Anywhere on it, for it has no header.
        right_click_in(cx, "panel line");
        assert!(["Settings of this mod", "Show its buttons", "Hide it", "Move…"].iter().all(|words| is_offered(cx, words)));
        press_on(cx, "cut Show its buttons");
        assert_eq!(buttons_of("line", cx), 3, "{side}");
        assert_eq!(place(cx, "panel line"), Some(whole), "it is as high as it was");
        for button in ["menu of line", "set line", "hide line"] {
            let button = place(cx, button).unwrap();
            assert_eq!(button.intersect(&whole), button, "{side}");
        }
        let (_other, _again, other) = again(&home, Settings::default(), &mut later);
        assert_eq!(buttons_of("line", other), 3, "{side}: after a restart");
        press_on(cx, "menu of line");
        press_on(cx, "cut Hide its buttons");
        assert_eq!(buttons_of("line", cx), 0, "{side}");

        // In the command list, for whoever has no mouse.
        shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
        cx.simulate_input("the line show its buttons");
        press(cx, "enter");
        assert_eq!(buttons_of("line", cx), 3, "{side}");
        right_click_in(cx, "panel line");
        press_on(cx, "cut Settings of this mod");
        let open = shell.read_with(cx, |s, _| s.mods.chosen.as_ref().map(|chosen| chosen.id.clone()));
        assert!(open.as_deref() == Some("line") && seen(cx, "The line") && seen(cx, "It may:"), "{side}");
    }
}

/// Every other one has them, and can be without. While it is looked at nothing else keeps it open, so it
/// has them then.
#[gpui::test]
fn a_panel_at_a_side_can_be_without_its_buttons(cx: &mut TestAppContext) {
    let home = Home::new("bare-side");
    let panels = [("board", "right", 300), ("high", "bottom", 80)];
    let (_fake, _shell, cx) = at_sides(&home, Settings::default(), &panels, cx);
    assert_eq!((buttons_of("board", cx), buttons_of("high", cx)), (4, 3));
    press_on(cx, "menu of board");
    press_on(cx, "cut Hide its buttons");
    assert_eq!(buttons_of("board", cx), 0);
    assert!(place(cx, "hold of board").is_some(), "its name stays, and it is taken by that");
    let header = place(cx, "panel board").unwrap().origin + point(px(100.), px(16.));
    right_click(cx, header);
    press_on(cx, "cut Make it small");
    press_on(cx, "small board");
    assert_eq!(buttons_of("board", cx), 4);
    press_on(cx, "pin board");
    assert_eq!(buttons_of("board", cx), 0, "it is as its owner left it");
}

/// 3.1: the edge towards the terminals is pulled for all that are open there, with larger text too, and
/// one that is small keeps its size.
#[gpui::test]
fn the_edge_at_the_bottom_is_pulled_with_larger_text(cx: &mut TestAppContext) {
    let home = Home::new("bottom-edge");
    let panels = [("first", "bottom", 160), ("second", "bottom", 100), ("third", "bottom", 120)];
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &panels, cx);
    shell.update_in(cx, |s, window, cx| {
        s.follow_text_scale(1.25, window, cx);
        s.shrink_panel("third", true, window, cx);
    });
    fake.run(cx);
    let before = [1, 2].map(|n| fake.sizes_of(n).len());
    let high = |cx: &mut VisualTestContext| {
        ["first", "second"].map(|id| f32::from(place(cx, &format!("panel {id}")).unwrap().size.height))
    };
    assert_eq!(high(cx), [200., 200.]);
    let from = place(cx, "edge of second").unwrap().center();
    let to = from - point(px(0.), px(50.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    assert_eq!(high(cx), [200., 200.], "only the line moves");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    fake.run(cx);
    assert!(high(cx).iter().all(|height| (height - 250.).abs() <= 1.5), "{:?}", high(cx));
    assert_eq!([1, 2].map(|n| fake.sizes_of(n).len()), before.map(|n| n + 1));
    let sizes = shell.read_with(cx, |s, _| ["first", "second", "third"].map(|id| s.mods.kept(id).size));
    assert!(sizes[0] == sizes[1] && sizes[0].is_some_and(|size| size.abs_diff(200) <= 1) && sizes[2].is_none(), "{sizes:?}");
}

/// The line between parts that share a side is pulled: the team's messages with a panel below them, and
/// two panels beside each other at the bottom. The terminals keep their size, and with a panel goes what
/// was kept about it.
#[gpui::test]
fn the_line_between_two_parts_is_pulled(cx: &mut TestAppContext) {
    for (side, over, below) in [("right", "messages beside", "panel first"), ("bottom", "panel first", "panel second")] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("between-{side}"));
        let panels: &[_] = if side == "right" { &[("first", side, 320)] } else { &[("first", side, 160), ("second", side, 160)] };
        let settings = Settings { talk_side: (side == "right").then_some(sides::Side::Right), ..Settings::default() };
        let (mut fake, shell, cx) = at_sides(&home, settings, panels, &mut cx);
        fake.log_in();
        fake.wrote(&[]);
        fake.show(cx);
        fake.run(cx);
        let long = |cx: &mut VisualTestContext, of: &str| {
            let size = place(cx, of).unwrap_or_else(|| panic!("no {of}")).size;
            f32::from(if side == "right" { size.height } else { size.width })
        };
        let (before, sizes) = ([over, below].map(|of| long(cx, of)), [1, 2].map(|n| fake.sizes_of(n).len()));
        assert!((before[0] - before[1]).abs() <= 1., "{before:?}");
        let from = place(cx, &format!("line over {below}")).unwrap().center();
        let to = from + if side == "right" { point(px(0.), px(100.)) } else { point(px(100.), px(0.)) };
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        fake.run(cx);
        let now = [over, below].map(|of| long(cx, of));
        assert!((now[0] - before[0] - 100.).abs() <= 1. && (before[1] - now[1] - 100.).abs() <= 1., "{side}: {before:?} {now:?}");
        assert_eq!([1, 2].map(|n| fake.sizes_of(n).len()), sizes, "{side}");
        assert!(fake.kept().side_shares.contains_key(below));
        shell.update_in(cx, |s, window, cx| s.remove_mod(below.trim_start_matches("panel "), window, cx));
        assert!(!shell.read_with(cx, |s, _| s.settings.side_shares.contains_key(below)));
    }
}

/// AC-14: a question that waits and the sign of who may watch are seen and pressed with a panel at the
/// bottom, open, small, and looked at as high as it goes.
#[gpui::test]
fn ac_14_what_must_be_seen_is_seen_over_a_panel_at_the_bottom(cx: &mut TestAppContext) {
    for how in ["open", "small", "looked at"] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("seen-{}", how.len()));
        let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "bottom", 700)], &mut cx);
        fake.log_in();
        fake.question(|_| {});
        let mut watched = shared_with("deniz");
        (watched.shared[0].here, watched.shared[0].on_sign) = (true, true);
        fake.look.remote = Some(watched);
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| s.shrink_panel("first", how != "open", window, cx));
        if how == "looked at" {
            press_on(cx, "small first");
        }
        fake.run(cx);
        let panel = place(cx, "panel first");
        assert_eq!(panel.is_some(), how != "small");
        for sign in ["guests sign", "button Later"] {
            let sign = place(cx, sign).unwrap_or_else(|| panic!("{how}: no {sign}"));
            let covered = how != "open" && sign.top() < px(44.) && panel.is_some_and(|panel| panel.intersects(&sign));
            assert!(!covered && sign.bottom() <= px(900.) && sign.right() <= px(1500.), "{how}: {sign:?}");
        }
        press_on(cx, "button Later");
        assert!(place(cx, "button Later").is_none(), "{how}: something lies over it");
        press_on(cx, "guests sign");
        assert!(place(cx, "guests menu").is_some(), "{how}");
    }
}

/// AC-15: the strips of all three sides and what stands in them have names for a screen reader.
#[gpui::test]
fn ac_15_each_strip_has_a_name(cx: &mut TestAppContext) {
    let home = Home::new("strip-names");
    let panels = [("first", "left", 300), ("second", "right", 300), ("third", "bottom", 160)];
    let settings = Settings { column: false, ..Settings::default() };
    let (_fake, shell, cx) = at_sides(&home, settings, &panels, cx);
    shell.update_in(cx, |s, window, cx| panels.iter().for_each(|(id, ..)| s.shrink_panel(id, true, window, cx)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let tree: Value = serde_json::from_str(&cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()).unwrap();
    let nodes: Vec<_> = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]).collect();
    let is_there = |role: &str, name: &str| nodes.iter().any(|aria| aria["role"] == role && aria["label"] == name);
    for strip in ["List of terminals", "Small panels at the left", "Small panels at the right", "Small panels at the bottom"] {
        assert!(is_there("Group", strip), "{strip}");
    }
    assert!(["The first", "The second", "The third"].iter().all(|name| is_there("Button", name)));
}

fn right_click(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn is_offered(cx: &mut VisualTestContext, words: &str) -> bool {
    place(cx, &format!("cut {words}")).is_some()
}

/// AC-3: a panel is put at the left and at the right from its menu, open and small, as wide as it was,
/// and is there when the app is started again. By the same menu it goes back.
#[gpui::test]
fn ac_3_a_panel_is_put_at_each_side_from_its_menu(cx: &mut TestAppContext) {
    let home = Home::new("put");
    let mut first = cx.clone();
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 260)], cx);
    let room = |cx: &mut VisualTestContext| four(place(cx, "panel first").unwrap());
    let before = room(cx);
    assert_eq!(before, (1240., 44., 260., 856.));
    press_on(cx, "menu of first");
    let offered = ["Put it at the left", "Put it at the right", "Put it at the bottom", "Make it small", "Hide it"];
    assert_eq!(offered.map(|words| is_offered(cx, words)), [true; 5]);
    press_on(cx, "cut Put it at the left");
    let at_left = room(cx);
    // Below the list, whose side is as wide as the wider of the two.
    assert_eq!(at_left, (0., 540., 268., 360.));
    shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, "The first was moved: Left side of the window."));
    let (_other, again, other) = at_work_with(Settings::default(), &mut first, |_| {});
    other.simulate_resize(size(px(1500.), px(900.)));
    open(&again, &home.0, other);
    assert_eq!(room(other), at_left, "after a restart");

    // Its header with the other button, and its sign in the strip.
    press_on(cx, "menu of first");
    press_on(cx, "cut Make it small");
    let letters = place(cx, "small first").unwrap();
    assert_eq!(letters.left(), px(0.));
    right_click(cx, letters.center());
    assert!(is_offered(cx, "Keep it open") && !is_offered(cx, "Make it small"));
    press_on(cx, "cut Put it at the right");
    let letters = place(cx, "small first").unwrap();
    assert_eq!(letters.right(), px(1500.), "it stays small");
    right_click(cx, letters.center());
    press_on(cx, "cut Keep it open");
    assert_eq!(room(cx), before);
    right_click(cx, point(px(1300.), px(44. + 14.)));
    press_on(cx, "cut Hide it");
    assert!(place(cx, "panel first").is_none() && place(cx, "mod first hidden").is_some());
    fake.run(cx);
}

/// 3.3 and D-9: a panel above or below the terminals stays there until its owner puts it at a side;
/// its height is no width. In the command list are the places where a part is not.
#[gpui::test]
fn ac_3_a_panel_is_put_at_a_side_from_the_command_list(cx: &mut TestAppContext) {
    let home = Home::new("put-commands");
    let panels = [("first", "top", 100), ("second", "bottom", 160)];
    let (_fake, shell, cx) = at_sides(&home, Settings::default(), &panels, cx);
    press_on(cx, "menu of first");
    assert!(is_offered(cx, "Put it at the left") && !is_offered(cx, "Make it small"));
    press(cx, "escape");
    let labels = |query: &str, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.palette_items(query, cx).into_iter().map(|item| item.label.to_string()).collect::<Vec<_>>())
    };
    let at = |part: &str, side: &str| format!("{part}: Put it at the {side}");
    let mut all = labels("put it at the", cx);
    all.sort();
    let list = "List of terminals";
    let first = ["bottom", "left", "right"].map(|side| at("The first", side));
    let second = ["left", "right"].map(|side| at("The second", side));
    assert_eq!(all, [vec![at(list, "right")], first.into(), second.into()].concat());
    for (typed, id, x) in [("the first right", "first", 1500. - 320.), ("the second left", "second", 0.)] {
        shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
        cx.simulate_input(typed);
        press(cx, "enter");
        let now = place(cx, &format!("panel {id}")).unwrap();
        assert_eq!((now.left(), now.size.width), (px(x), px(320.)), "{typed}");
    }
    // Hidden it is only shown again, where it was.
    shell.update_in(cx, |s, window, cx| s.show_panel("first", false, window, cx));
    assert!(!labels("put it at the", cx).iter().any(|label| label.contains("first")));
}

/// AC-6: the letters at the right stand below the signs of a small list there, and beside an open one.
/// Each is looked at from its place, and the terminals stay as they are.
#[gpui::test]
fn ac_6_a_small_panel_is_looked_at_beside_a_list_at_the_right(cx: &mut TestAppContext) {
    for column in [false, true] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("look-right-{column}"));
        let settings = Settings { column, list_side: sides::Side::Right, ..Settings::default() };
        let (mut fake, shell, cx) = at_sides(&home, settings, &[("first", "right", 300)], &mut cx);
        press_on(cx, "shrink first");
        let list = place(cx, if column { "column" } else { "strip" }).unwrap();
        let letters = place(cx, "small first").unwrap();
        assert_eq!(letters.right(), px(1500.));
        if column {
            assert_eq!(four(list), (1500. - 46. - 268., 44., 268., 856.));
        } else {
            assert_eq!((list.right(), list.top()), (px(1500.), px(44.)));
            assert!(letters.top() >= list.bottom() && letters.bottom() <= px(900.));
        }
        let left = terminals(&shell, cx);
        assert_eq!(left, (0., 44., if column { 1186. } else { 1454. }, 856.));
        fake.run(cx);
        let sizes = [1, 2].map(|n| fake.sizes_of(n));
        cx.simulate_mouse_move(letters.center(), None, Modifiers::default());
        wait(cx, 160);
        assert!(place(cx, "panel first").is_none(), "too early");
        wait(cx, 20);
        // Beside the signs, or beside its letters and over the open list.
        assert_eq!(four(place(cx, "panel first").unwrap()), (1454. - 300., 44., 300., 856.));
        cx.simulate_mouse_move(point(px(500.), px(400.)), None, Modifiers::default());
        wait(cx, 300);
        assert!(place(cx, "panel first").is_none());
        assert_eq!(terminals(&shell, cx), left);
        fake.run(cx);
        assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes);
    }
}

/// AC-16: what was pulled together keeps its size when one of the two goes to the other side, is
/// hidden or small, and after a restart.
#[gpui::test]
fn ac_16_both_keep_the_size_of_their_edge_when_they_part(cx: &mut TestAppContext) {
    let home = Home::new("part");
    let mut again = cx.clone();
    let settings = Settings { list_side: sides::Side::Right, ..Settings::default() };
    let (mut fake, _, cx) = at_sides(&home, settings, &[("first", "right", 320)], cx);
    let edge = place(cx, "edge of first").unwrap().center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(edge - point(px(80.), px(0.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(edge - point(px(80.), px(0.)), MouseButton::Left, Modifiers::default());
    fake.run(cx);
    let wide = |cx: &mut VisualTestContext, name: &str| f32::from(place(cx, name).unwrap().size.width);
    let size = wide(cx, "panel first");
    assert!((size - 400.).abs() <= 4. && wide(cx, "column") == size, "{size}");
    let sizes = |cx: &mut VisualTestContext| (wide(cx, "column"), wide(cx, "panel first"));
    for (menu, row) in [("first", "left"), ("the list", "left"), ("first", "right"), ("the list", "right")] {
        press_on(cx, &format!("menu of {menu}"));
        press_on(cx, &format!("cut Put it at the {row}"));
        assert_eq!(sizes(cx), (size, size), "{menu} at the {row}");
    }
    press_on(cx, "menu of the list");
    press_on(cx, "cut Put it at the left");
    press_on(cx, "hide first");
    assert_eq!(wide(cx, "column"), size);
    press_on(cx, "mod first hidden");
    press_on(cx, "shrink first");
    press_on(cx, "small first");
    press_on(cx, "pin first");
    assert_eq!(sizes(cx), (size, size));
    let (_other, new, other) = at_work_with(fake.kept(), &mut again, |_| {});
    other.simulate_resize(gpui::size(px(1500.), px(900.)));
    open(&new, &home.0, other);
    assert_eq!(sizes(other), (size, size), "after a restart");
}

/// 3.1: every open part at a side gets the size that its edge is pulled to, within what it can be.
#[gpui::test]
fn ac_16_the_edge_of_a_side_is_pulled_for_all_of_it(cx: &mut TestAppContext) {
    for (grip, side) in ["edge of first", "column edge"].into_iter().flat_map(|grip| [(grip, "left"), (grip, "right")]) {
        let mut cx = cx.clone();
        let home = Home::new(&format!("shared-{}-{side}", &grip[..4]));
        let at_right = side == "right";
        let list_side = if at_right { sides::Side::Right } else { sides::Side::Left };
        let settings = Settings { list_side, ..Settings::default() };
        let (mut fake, shell, cx) = at_sides(&home, settings, &[("first", side, 320)], &mut cx);
        // Where the side begins, and which way it grows.
        let (top, grows) = if at_right { (44., -1.) } else { (0., 1.) };
        let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
        let pull = |fake: &mut Fake, cx: &mut VisualTestContext, by: f32| {
            let before = sizes(fake);
            let edge = place(cx, grip).unwrap().center();
            cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
            let to = edge + point(px(by * grows), px(0.));
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            fake.run(cx);
            let line = place(cx, "held line").unwrap();
            assert!((line.center().x - to.x).abs() < px(4.) || by.abs() > 200., "{grip}: {line:?}");
            assert_eq!((line.top(), line.size.height >= px(900. - top)), (px(top), true), "{grip}: it is the whole side");
            assert_eq!(sizes(fake), before);
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            fake.run(cx);
            assert_eq!(sizes(fake), before.map(|n| n + 1), "{grip} by {by}");
        };
        let kept = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| (s.settings.column_width, s.mods.kept("first").size));
        let near = |(list, panel): (Option<u16>, Option<u16>), want: u16| {
            [list, panel].into_iter().all(|size| size.is_some_and(|size| size.abs_diff(want) <= 4))
        };
        pull(&mut fake, cx, -40.);
        assert!(near(kept(cx), 280), "{grip}: {:?}", kept(cx));
        // Each within its own: the list is never wider than 480, nor narrower than 212.
        pull(&mut fake, cx, 300.);
        let (list, panel) = kept(cx);
        assert!(list == Some(480) && panel.unwrap().abs_diff(580) <= 6, "{grip}: {list:?} {panel:?}");
        pull(&mut fake, cx, -440.);
        assert_eq!(kept(cx), (Some(212), Some(160)), "{grip}: as narrow as each can be");
        assert_eq!(place(cx, "column").unwrap().size.width, px(212.));
        // Twice: as at first.
        let position = place(cx, grip).unwrap().center();
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        for click_count in [1, 2] {
            cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
            cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
        }
        assert_eq!(kept(cx), (None, None), "{grip}");
    }
}

/// One change at a side gives each terminal one new size.
#[gpui::test]
fn a_change_at_a_side_gives_each_terminal_one_size(cx: &mut TestAppContext) {
    let home = Home::new("one-size");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 320), ("second", "left", 400)], cx);
    let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
    let mut before = sizes(&fake);
    let kept = |id: &'static str, change: fn(&mut Kept)| {
        let shell = shell.clone();
        move |cx: &mut VisualTestContext| shell.update_in(cx, |s, _, cx| s.change_kept(id, cx, change))
    };
    let wide = |width: f32| move |cx: &mut VisualTestContext| cx.simulate_resize(size(px(width), px(900.)));
    type Change = Box<dyn Fn(&mut VisualTestContext)>;
    let put = |id: &'static str, side: Side| {
        let shell = shell.clone();
        move |cx: &mut VisualTestContext| shell.update_in(cx, |s, window, cx| s.put_panel(id, side, window, cx))
    };
    let changes: [(&str, Change); 13] = [
        ("both at one side", Box::new(put("first", Side::Left))),
        ("one at each", Box::new(put("first", Side::Right))),
        ("small", Box::new(kept("first", |k| k.small = true))),
        ("open", Box::new(kept("first", |k| k.small = false))),
        ("hidden", Box::new(kept("second", |k| k.hidden = true))),
        ("shown", Box::new(kept("second", |k| k.hidden = false))),
        ("at the bottom", Box::new(kept("first", |k| (k.side, k.size) = (Some(Side::Bottom), Some(200))))),
        ("small there", Box::new(kept("first", |k| k.small = true))),
        ("open there", Box::new(kept("first", |k| k.small = false))),
        ("at the right", Box::new(kept("first", |k| (k.side, k.size) = (None, None)))),
        ("narrower", Box::new(wide(1100.))),
        ("the right small", Box::new(wide(1000.))),
        ("both small", Box::new(wide(700.))),
    ];
    for (what, change) in changes {
        change(cx);
        fake.run(cx);
        wait(cx, 1_000);
        fake.run(cx);
        assert_eq!(sizes(&fake), before.map(|n| n + 1), "{what}");
        before = sizes(&fake);
    }
}

/// AC-5: a pane is carried and lands where it is painted, whatever stands at the left, and as a tab
/// where the line in the row is. At 1006 the terminals have no more than they need beside a small list.
#[gpui::test]
fn ac_5_a_landing_is_where_it_is_painted_beside_each_side(cx: &mut TestAppContext) {
    let small = |strip| Settings { column: false, strip, ..Settings::default() };
    let right = Settings { list_side: sides::Side::Right, ..Settings::default() };
    let lists =
        [Settings::default(), small(Strip::Icons), small(Strip::Hidden), right.clone(), Settings { column: false, ..right }];
    let widths = [1500., 1160., 1052., 1006.];
    for (n, (list, width)) in lists.iter().flat_map(|list| widths.map(|width| (list, width))).enumerate() {
        let mut cx = cx.clone();
        let home = Home::new(&format!("landing-{n}"));
        let panels = [("first", "left", 320), ("second", "right", 200), ("third", "top", 80)];
        let (mut fake, shell, cx) = at_sides(&home, list.clone(), &panels, &mut cx);
        cx.simulate_resize(size(px(width), px(900.)));
        fake.run(cx);
        let place_in = format!("{} {:?} {:?} {width}", list.column, list.strip, list.list_side);
        // An open list at the right needs more than the panel that shares its side.
        let gives_way = list.column && list.list_side == sides::Side::Right && width < 1052.;
        assert!(place(cx, "panel first").is_some() && place(cx, "panel second").is_some() != gives_way, "{place_in}");
        let carry = |to: gpui::Point<gpui::Pixels>, fake: &mut Fake, cx: &mut VisualTestContext| {
            let api = place_of_header(1, cx);
            let from = api.origin + point(px(60.), api.size.height / 2.);
            cx.simulate_mouse_move(from, None, Modifiers::default());
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            for at in [from + point(px(30.), px(30.)), to] {
                cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
                fake.run(cx);
            }
        };
        // Near the lower edge of the other pane.
        let tests = place_of_header(2, cx);
        let area = shell.update_in(cx, |s, window, _| in_pixels(s.panes_area(window)) + s.panes_corner(window));
        let to = point(tests.center().x, area.bottom() - px(120.));
        carry(to, &mut fake, cx);
        let painted = place(cx, "landing").unwrap();
        assert!(painted.contains(&to), "{place_in}: {painted:?} without {to:?}");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        fake.run(cx);
        let now = place_of_header(1, cx);
        let beside = [now.left() - painted.left(), now.top() - painted.top(), now.right() - painted.right()];
        assert!(beside.iter().all(|by| by.abs() <= px(3.)), "{place_in}: {painted:?} {now:?}");
        // Before the first tab.
        let tab = place(cx, "whole tab 0").unwrap();
        let to = tab.center() - point(tab.size.width / 4., px(0.));
        carry(to, &mut fake, cx);
        let mark = place(cx, "drop mark").unwrap();
        assert!((mark.center().x - tab.left()).abs() <= px(6.), "{place_in}: {mark:?} before {tab:?}");
        assert!(place(cx, "landing").is_none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        fake.run(cx);
        let (count, front) = shell.read_with(cx, |s, _| {
            let layout = &s.open.as_ref().unwrap().layout;
            (layout.tabs.len(), layout.active_tab)
        });
        assert_eq!((count, front), (2, 0), "{place_in}");
    }
}

/// In a low window three shares of the height are little: what has no room in the list is left out,
/// and nothing lies over something else.
#[gpui::test]
fn a_low_list_above_a_panel_has_nothing_over_another(cx: &mut TestAppContext) {
    let home = Home::new("low-list");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "left", 320)], cx);
    fake.log_in();
    fake.shared = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
        "provider": "some-tool", "state": "idle", "capabilities": ["ask"]}]);
    fake.show(cx);
    until(&mut fake, &shell, cx, "what is shared", |cx| place(cx, "cut Team shares").is_some());
    for height in (420..=900).step_by(20) {
        cx.simulate_resize(size(px(1000.), px(height as f32)));
        let list = place(cx, "column").unwrap();
        let foot = ["cut Questions", "cut Settings"].map(|name| place(cx, name).unwrap());
        assert!(foot[1].bottom() <= list.bottom(), "{height}: {foot:?} in {list:?}");
        let heading = place(cx, "cut Team shares");
        assert!(heading.is_none_or(|heading| heading.bottom() <= foot[0].top()), "{height}: {heading:?} {foot:?}");
        assert!(heading.is_some() || height < 520, "{height}: there is room for it");
    }
}

// ---- carried ----

fn take_at(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
}

fn pull_to(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn let_go(at: gpui::Point<gpui::Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    fake.run(cx);
}

/// Where a part is taken: the name in the header of a panel, and the sign and the name of the list.
fn hold_of(part: &str, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    place(cx, &format!("hold of {part}")).unwrap_or_else(|| panic!("{part} cannot be taken")).center()
}

/// AC-4: from taking a part to letting go nobody gets a new size, whatever happens in the window, and
/// then each terminal at most one. What is typed goes on to its terminal.
#[gpui::test]
fn ac_4_no_size_is_sent_while_a_part_is_carried(cx: &mut TestAppContext) {
    for (part, to) in [("first", point(px(20.), px(450.))), ("the list", point(px(1480.), px(450.)))] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("carried-{}", part.len()));
        let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 260)], &mut cx);
        fake.run(cx);
        let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
        let before = (sizes(&fake), fake.layout(API).clone(), terminals(&shell, cx));
        let from = hold_of(part, cx);
        take_at(from, cx);
        for at in [point(px(750.), px(400.)), point(px(750.), px(890.)), to, point(px(-40.), px(300.)), to] {
            pull_to(at, cx);
            assert!(place(cx, "carried").is_some(), "{part} at {at:?}");
            cx.simulate_input("y");
            fake.run(cx);
            assert_eq!((sizes(&fake), terminals(&shell, cx)), (before.0, before.2), "{part} at {at:?}");
        }
        assert_eq!(fake.typed(1), "yyyyy", "the keyboard stays where it was");
        // Not when the window gets another size either.
        cx.simulate_resize(size(px(1460.), px(880.)));
        fake.run(cx);
        assert_eq!(sizes(&fake), before.0);
        cx.simulate_resize(size(px(1500.), px(900.)));
        let painted = place(cx, "landing").map(four);
        let_go(to, &mut fake, cx);
        let there = place(cx, if part == "first" { "panel first" } else { "column" }).map(four);
        assert_eq!((painted, there.is_some()), (there, true), "it was painted as it is now");
        assert!(terminals(&shell, cx) != before.2);
        wait(cx, 1_000);
        fake.run(cx);
        assert_eq!(sizes(&fake), before.0.map(|n| n + 1), "{part}");
        assert_eq!(fake.layout(API), &before.1);
        cx.simulate_input("z");
        assert_eq!(fake.typed(1), "z");
        press_on(cx, "button Undo");
        assert_eq!(terminals(&shell, cx), before.2);
    }
}

/// But for the line at an edge.
fn is_same(a: gpui::Bounds<gpui::Pixels>, b: gpui::Bounds<gpui::Pixels>) -> bool {
    let near = |a: gpui::Pixels, b: gpui::Pixels| (a - b).abs() <= px(1.);
    near(a.left(), b.left()) && near(a.top(), b.top()) && near(a.right(), b.right()) && near(a.bottom(), b.bottom())
}

fn says(cx: &mut VisualTestContext, words: &str) -> bool {
    place(cx, "carried").is_some() && place(cx, &format!("words {words}")).is_some()
}

/// Everything that a move could change.
fn all_places(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Vec<Option<Four>>, Settings, Vec<Kept>, usize) {
    let seen = ["column", "strip", "panel first", "small first", "panel second", "small second"];
    let seen = seen.map(|name| place(cx, name).map(four)).to_vec();
    shell.read_with(cx, |s, _| {
        (seen, s.settings.clone(), ["first", "second"].map(|id| s.mods.kept(id)).to_vec(), s.messages.len())
    })
}

/// AC-3: with the mouse each part is put at each side it can have, open and small, from its header and
/// from its sign. What is painted is where it is then, and where it is after a restart.
#[gpui::test]
fn ac_3_a_part_is_put_at_each_side_with_the_mouse(cx: &mut TestAppContext) {
    let (left, right, low) = (point(px(30.), px(500.)), point(px(1470.), px(500.)), point(px(700.), px(880.)));
    let panel = [(right, "Right side of the window"), (low, "Bottom of the window"), (left, "Left side of the window")];
    let list = [(right, "Right side of the window"), (left, "Left side of the window")];
    for (part, small) in [("first", false), ("first", true), ("the list", false), ("the list", true)] {
        // On a Mac the window's buttons stand where a small list at the left has its sign.
        if cfg!(target_os = "macos") && (part, small) == ("the list", true) {
            continue;
        }
        let (mut cx, mut later) = (cx.clone(), cx.clone());
        let home = Home::new(&format!("mouse-{}-{small}", part.len()));
        let settings = Settings { column: !(small && part == "the list"), ..Settings::default() };
        let panels = [("first", "left", 260), ("second", "right", 300)];
        let (mut fake, shell, cx) = at_sides(&home, settings, &panels, &mut cx);
        if small && part == "first" {
            shell.update_in(cx, |s, window, cx| s.shrink_panel("first", true, window, cx));
        }
        let name = match (part, small) {
            ("first", false) => "panel first",
            ("first", true) => "small first",
            (_, false) => "column",
            (_, true) => "strip",
        };
        let (hold, said) = if part == "first" { ("small first", "The first") } else { ("hold of the list", "List of terminals") };
        for (to, words) in if part == "first" { &panel[..] } else { &list[..] } {
            let from = if name == "small first" { place(cx, hold).unwrap().center() } else { hold_of(part, cx) };
            take_at(from, cx);
            pull_to(*to, cx);
            assert!(says(cx, words), "{name}: {words}");
            assert!(place(cx, "faded").is_some(), "{name}");
            let painted = place(cx, "landing").unwrap();
            let_go(*to, &mut fake, cx);
            let now = place(cx, name).unwrap();
            assert!(is_same(now, painted), "{name} {words}: painted {painted:?}, is {now:?}");
            assert!(place(cx, "faded").is_none() && place(cx, "carried").is_none());
            shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, format!("{said} was moved: {words}.")));
            let chosen = shell.read_with(cx, |s, _| s.settings.clone());
            let (_other, _again, other) = again(&home, chosen, &mut later);
            assert_eq!(place(other, name), Some(now), "{name} {words}: after a restart");
        }
    }
}

/// Escape, letting go where it was, in the middle or outside, a window that loses the front, and a
/// button that was let go unseen: nothing is another way, and nothing is offered to be undone.
#[gpui::test]
fn a_part_that_is_not_put_anywhere_stays(cx: &mut TestAppContext) {
    let home = Home::new("stays");
    let panels = [("first", "right", 260), ("second", "bottom", 160)];
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &panels, cx);
    let (before, sizes) = (all_places(&shell, cx), [1, 2].map(|n| fake.sizes_of(n)));
    let (left, middle) = (point(px(30.), px(500.)), point(px(700.), px(400.)));
    for part in ["first", "second", "the list"] {
        for how in ["escape", "itself", "middle", "outside", "front", "unseen"] {
            let from = hold_of(part, cx);
            take_at(from, cx);
            // The list is at the left.
            let there = if part == "the list" { point(px(1470.), px(500.)) } else { left };
            pull_to(there, cx);
            assert!(place(cx, "landing").is_some(), "{part} {how}");
            match how {
                "escape" => press(cx, "escape"),
                "itself" => {
                    pull_to(from, cx);
                    assert!(says(cx, "It is here already") && place(cx, "landing").is_none(), "{part}");
                    let_go(from, &mut fake, cx);
                }
                "middle" => {
                    pull_to(middle, cx);
                    assert!(says(cx, "It cannot be put here") && place(cx, "landing").is_none(), "{part}");
                    let_go(middle, &mut fake, cx);
                }
                "outside" => let_go(point(px(-20.), px(500.)), &mut fake, cx),
                "front" => {
                    cx.deactivate_window();
                    cx.run_until_parked();
                    assert!(place(cx, "carried").is_none());
                    cx.update(|window, _| window.activate_window());
                }
                _ => cx.simulate_mouse_move(there, None, Modifiers::default()),
            }
            fake.run(cx);
            assert!(place(cx, "carried").is_none(), "{part} {how}");
            let_go(there, &mut fake, cx);
            assert_eq!(all_places(&shell, cx), before, "{part} {how}");
            assert_eq!([1, 2].map(|n| fake.sizes_of(n)), sizes, "{part} {how}");
            assert!(shell.read_with(cx, |s, _| s.put_back.ends_with("is back in its place.")), "{part} {how}");
        }
    }
    // One that is gone meanwhile is in nobody's hand.
    let from = hold_of("first", cx);
    take_at(from, cx);
    pull_to(left, cx);
    shell.update_in(cx, |s, window, cx| s.show_panel("first", false, window, cx));
    cx.run_until_parked();
    assert!(place(cx, "carried").is_none() && !shell.read_with(cx, |s, _| s.holds_sizes()));
}

/// The plan's cases: a sign in a strip is still pressed, buttons stay buttons, a press on a header
/// does nothing by itself, and what is beside the name of the list takes nothing.
#[gpui::test]
fn a_press_without_moving_does_what_it_did(cx: &mut TestAppContext) {
    let home = Home::new("press");
    let panels = [("first", "right", 260), ("second", "bottom", 48)];
    let (mut fake, shell, cx) = at_sides(&home, Settings { list_side: sides::Side::Right, ..Settings::default() }, &panels, cx);
    shell.update(cx, |s, cx| s.change_kept("second", cx, |kept| kept.buttons = Some(true)));
    let before = all_places(&shell, cx);
    for part in ["first", "second", "the list"] {
        let at = hold_of(part, cx);
        take_at(at, cx);
        pull_to(at + point(px(3.), px(3.)), cx);
        assert!(place(cx, "carried").is_none());
        let_go(at + point(px(3.), px(3.)), &mut fake, cx);
        assert_eq!(all_places(&shell, cx), before, "{part}");
    }
    let to = point(px(500.), px(500.));
    // Between the name and the buttons the window is moved.
    let (hold, button) = (place(cx, "hold of the list").unwrap(), place(cx, "menu of the list").unwrap());
    let between = point((hold.right() + button.left()) / 2., hold.center().y);
    assert!(!hold.contains(&between) && !button.contains(&between));
    for at in [between, button.center(), place(cx, "hide first").unwrap().center(), place(cx, "shrink first").unwrap().center()] {
        take_at(at, cx);
        pull_to(to, cx);
        assert!(place(cx, "carried").is_none(), "{at:?}");
        let_go(to, &mut fake, cx);
        assert_eq!(all_places(&shell, cx), before);
    }
    // A low one is also taken by the button of its menu, which opens that when it is only pressed.
    press_on(cx, "menu of second");
    assert!(is_offered(cx, "Move…") && is_offered(cx, "Make it small"));
    press(cx, "escape");
    let at = place(cx, "menu of second").unwrap().center();
    take_at(at, cx);
    pull_to(point(px(30.), px(500.)), cx);
    assert!(says(cx, "Left side of the window"));
    press(cx, "escape");
    let_go(to, &mut fake, cx);
    // The signs open a look.
    shell.update_in(cx, |s, window, cx| {
        s.set(window, cx, |s| s.column = false);
        s.shrink_panel("second", true, window, cx);
    });
    press_on(cx, "small second");
    assert!(place(cx, "panel second").is_some());
    press_on(cx, "hold of the list");
    assert!(place(cx, "column").is_some() && place(cx, "panel second").is_none());
}

fn held_by_keys(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.away().is_some())
}

/// AC-3 and AC-15: "Move…" from the menu and the command list. The arrows name the side, for a screen
/// reader too, no other key gets anywhere, and the keyboard is then where it was.
#[gpui::test]
fn ac_3_a_part_is_moved_with_the_arrows(cx: &mut TestAppContext) {
    let home = Home::new("arrows");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 260)], cx);
    cx.simulate_accessibility_activation();
    let sizes = |fake: &Fake| [1, 2].map(|n| fake.sizes_of(n).len());
    let told = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let tree: Value = serde_json::from_str(&cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter_map(|node| Some(node["aria"]["label"].as_str()?.to_owned()))
            .collect::<Vec<_>>()
    };
    press_on(cx, "menu of first");
    press_on(cx, "cut Move…");
    let before = (sizes(&fake), terminals(&shell, cx));
    assert!(held_by_keys(&shell, cx) && place(cx, "landing").is_none());
    let how = "The arrows choose the place, Enter puts it there, Esc leaves it where it was";
    let all = told(cx);
    assert!(all.iter().any(|one| one == "Moving The first") && all.iter().any(|one| one == how), "{all:?}");
    let ways = [
        ("down", "Bottom of the window"),
        ("left", "Left side of the window"),
        ("up", "Left side of the window"),
        ("right", "Right side of the window: It is here already"),
    ];
    for (key, words) in ways {
        press(cx, key);
        cx.simulate_input("x");
        // The mouse that chose "Move…" is still over the window.
        cx.simulate_mouse_move(point(px(500.), px(500.)), None, Modifiers::default());
        assert!(held_by_keys(&shell, cx), "{key}");
        assert!(told(cx).iter().any(|one| one == words), "{key}: {words}");
        assert_eq!((sizes(&fake), terminals(&shell, cx)), before, "{key}");
    }
    press(cx, "enter");
    assert!(held_by_keys(&shell, cx) && says(cx, "It is here already. Choose another place or press Esc."));
    press(cx, "down");
    let painted = place(cx, "landing").unwrap();
    press(cx, "enter");
    fake.run(cx);
    assert!(!held_by_keys(&shell, cx));
    assert_eq!(place(cx, "panel first"), Some(painted));
    assert_eq!((fake.typed(1).as_str(), sizes(&fake)), ("", before.0.map(|n| n + 1)));
    cx.simulate_input("y");
    assert_eq!(fake.typed(1), "y", "the terminal has the keyboard again");
    press_on(cx, "button Undo");
    assert_eq!(terminals(&shell, cx), before.1);

    // The words do not hide the small room of letters.
    shell.update_in(cx, |s, window, cx| s.shrink_panel("first", true, window, cx));
    shell.update_in(cx, |s, window, cx| s.carry_part(&Peeked::Panel("first".into()), window, cx));
    for key in ["down", "left"] {
        press(cx, key);
        let (room, words) = (place(cx, "landing").unwrap(), place(cx, "carried").unwrap());
        assert!(!room.intersects(&words), "{key}: {words:?} over {room:?}");
    }
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.shrink_panel("first", false, window, cx));

    // The list has no bottom. Escape, and Enter before any arrow, leave it.
    for last in ["escape", "enter"] {
        shell.update_in(cx, |s, window, cx| s.run(Command::Commands, window, cx));
        cx.simulate_input("terminals: move");
        press(cx, "enter");
        assert!(held_by_keys(&shell, cx), "{last}");
        press(cx, "down");
        assert!(says(cx, how));
        if last == "escape" {
            press(cx, "right");
            assert!(says(cx, "Right side of the window"));
        }
        press(cx, last);
        assert!(!held_by_keys(&shell, cx) && place(cx, "carried").is_none());
        assert_eq!(terminals(&shell, cx), before.1);
    }
    // A press of the mouse puts it at the side below it, and elsewhere leaves it.
    for (at, side) in [(point(px(700.), px(300.)), sides::Side::Left), (point(px(1480.), px(500.)), sides::Side::Right)] {
        shell.update_in(cx, |s, window, cx| s.carry_part(&Peeked::Column, window, cx));
        cx.run_until_parked();
        cx.simulate_click(at, Modifiers::default());
        fake.run(cx);
        assert!(!held_by_keys(&shell, cx));
        assert_eq!(shell.read_with(cx, |s, _| s.settings.list_side), side);
    }
    // Too narrow for any part: that is not offered, and is said to who asks for it.
    cx.simulate_resize(size(px(559.), px(700.)));
    shell.update_in(cx, |s, window, cx| s.open_part_menu(&Peeked::Column, point(px(20.), px(20.)), window, cx));
    assert!(is_offered(cx, "Put it at the left") && !is_offered(cx, "Move…"));
    press(cx, "escape");
    shell.update_in(cx, |s, window, cx| s.carry_part(&Peeked::Column, window, cx));
    assert!(!held_by_keys(&shell, cx));
    shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, "Not enough room here"));
}

/// One that is only looked at is taken by its header too and stays small, one above the terminals goes
/// to a side, and one that is gone while the arrows carry it gives the keyboard back.
#[gpui::test]
fn a_part_is_carried_from_wherever_it_is(cx: &mut TestAppContext) {
    let home = Home::new("wherever");
    let panels = [("first", "right", 260), ("second", "top", 120)];
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &panels, cx);
    let (left, right) = (point(px(30.), px(500.)), point(px(1470.), px(500.)));
    let from = hold_of("second", cx);
    take_at(from, cx);
    pull_to(right, cx);
    let painted = place(cx, "landing").unwrap();
    let_go(right, &mut fake, cx);
    assert!(is_same(place(cx, "panel second").unwrap(), painted));

    shell.update_in(cx, |s, window, cx| {
        s.set(window, cx, |s| s.column = false);
        s.shrink_panel("first", true, window, cx);
    });
    fake.run(cx);
    for (part, sign) in [("first", "small first"), ("the list", "strip")] {
        let sizes = [1, 2].map(|n| fake.sizes_of(n).len());
        let look = if part == "first" { Peeked::Panel("first".into()) } else { Peeked::Column };
        shell.update(cx, |s, cx| s.open_peek(look, cx));
        cx.run_until_parked();
        let to = if part == "first" { left } else { right };
        let from = hold_of(part, cx);
        take_at(from, cx);
        pull_to(to, cx);
        let painted = place(cx, "landing").unwrap();
        assert_eq!([1, 2].map(|n| fake.sizes_of(n).len()), sizes, "{part}");
        let_go(to, &mut fake, cx);
        let now = place(cx, sign).unwrap();
        assert!(is_same(now, painted), "{part}: painted {painted:?}, is {now:?}");
        assert!([1, 2].iter().zip(sizes).all(|(n, had)| fake.sizes_of(*n).len() <= had + 1), "{part}");
    }

    shell.update_in(cx, |s, window, cx| s.carry_part(&Peeked::Panel("second".into()), window, cx));
    assert!(held_by_keys(&shell, cx));
    shell.update_in(cx, |s, window, cx| s.show_panel("second", false, window, cx));
    fake.run(cx);
    assert!(!held_by_keys(&shell, cx) && place(cx, "carried").is_none());
    cx.simulate_input("y");
    assert_eq!(fake.typed(1), "y");
}

/// "Undo" is where it was when a small panel or the list that is looked at closes at the press.
#[gpui::test]
fn a_move_is_undone_while_something_is_looked_at(cx: &mut TestAppContext) {
    let sides = [sides::Side::Left, sides::Side::Right, sides::Side::Bottom];
    for (part, side) in [("list", 0), ("list", 1), ("first", 0), ("first", 1), ("first", 2)] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("undo-{part}-{side}"));
        let (from, to) = (sides[(side + 1) % 2], sides[side]);
        let wide = if from == sides::Side::Left { "left" } else { "right" };
        let settings = Settings { list_side: from, column: false, ..Settings::default() };
        let (mut fake, shell, cx) = at_sides(&home, settings, &[("first", wide, 260)], &mut cx);
        shell.update_in(cx, |s, window, cx| s.shrink_panel("first", true, window, cx));
        let (what, sign) = match part {
            "list" => (Peeked::Column, "strip"),
            _ => (Peeked::Panel("first".into()), "small first"),
        };
        shell.update_in(cx, |s, window, cx| s.do_with_part(&what, Deed::Put(to), window, cx));
        let at = place(cx, sign).unwrap().center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        wait(cx, 200);
        assert!(shell.read_with(cx, |s, _| s.peeks_at(&what)), "{part} {to:?}");
        let undo = place(cx, "button Undo").unwrap().center();
        cx.simulate_mouse_move(undo, None, Modifiers::default());
        cx.simulate_mouse_down(undo, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(undo, MouseButton::Left, Modifiers::default());
        fake.run(cx);
        assert_eq!(shell.read_with(cx, |s, _| s.side_of_part(&what)), Some(from), "{part} {to:?}");
    }
}

/// AC-4: who types in the list or in a field of a panel goes on there after it was moved.
#[gpui::test]
fn ac_4_the_keyboard_stays_where_it_was(cx: &mut TestAppContext) {
    let home = Home::new("keyboard");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let list = r#"weavr.view(() => ui.column(ui.text("here"), ui.field("new", {label: "New", enter: () => {}})));"#;
    home.a_mod("first", json!({"panel": {"side": "right", "size": 300}}), list);
    open(&shell, &home.0, cx);
    turn_on(&shell, "first", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "here"));
    let field = shell.read_with(cx, |s, _| s.mods.get("first").unwrap().field("new").cloned()).unwrap();
    let field = field.read_with(cx, |field, _| field.focus.clone());
    let tree = shell.read_with(cx, |s, _| s.tree_focus.clone());
    let sides = [point(px(30.), px(500.)), point(px(1470.), px(500.))];
    for (who, focus) in [("field", field), ("list", tree)] {
        for part in ["first", "the list"] {
            cx.update(|window, cx| window.focus(&focus, cx));
            for to in sides {
                let from = hold_of(part, cx);
                take_at(from, cx);
                pull_to(to, cx);
                let_go(to, &mut fake, cx);
                assert!(cx.update(|window, _| focus.is_focused(window)), "{who} {part} {to:?}");
            }
            for key in ["left", "right"] {
                let what = if part == "first" { Peeked::Panel("first".into()) } else { Peeked::Column };
                shell.update_in(cx, |s, window, cx| s.carry_part(&what, window, cx));
                press(cx, key);
                press(cx, "enter");
                cx.update(|window, cx| {
                    assert!(focus.is_focused(window), "{who} {part} {key}");
                    window.focus(&focus, cx);
                });
            }
        }
    }
}

/// AC-17: whatever somebody has chosen about movements, no terminal moves while a part is carried or
/// looked at, and the first drawing after letting go is the last one.
#[gpui::test]
fn ac_17_no_terminal_moves_until_a_part_is_let_go(cx: &mut TestAppContext) {
    for still in [false, true] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("moves-{still}"));
        let (mut fake, shell, cx) =
            at_sides(&home, Settings::default(), &[("first", "right", 260), ("second", "left", 240)], &mut cx);
        shell.update_in(cx, |s, window, cx| s.shrink_panel("second", true, window, cx));
        cx.update(|_, cx| cx.set_reduce_motion(still));
        let steps = |what: &str, fake: &mut Fake, cx: &mut VisualTestContext| {
            let places = |cx: &mut VisualTestContext| {
                ["landing".to_owned(), format!("header {}", id(1)), format!("header {}", id(2))].map(|name| place(cx, &name))
            };
            let before = places(cx);
            for _ in 0..40 {
                wait(cx, 16);
                fake.run(cx);
                assert_eq!(places(cx), before, "{what}, still {still}");
            }
            before
        };
        let to = point(px(700.), px(880.));
        let from = hold_of("first", cx);
        take_at(from, cx);
        pull_to(to, cx);
        let carried = steps("carried", &mut fake, cx);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        let there = steps("let go", &mut fake, cx);
        assert!(carried[0].is_some() && there[0].is_none() && carried[1..] != there[1..], "it was put there");
        press_on(cx, "small second");
        assert_eq!(steps("looked at", &mut fake, cx), there);
    }
}

// ---- as usual, and taken back ----

/// Every place that its owner can change is another one than the usual: of the list, of two panels.
fn moved_about(home: &Home, cx: &mut TestAppContext) -> Settings {
    let chosen = Settings { list_side: sides::Side::Right, column_width: Some(301), look: Look::Dark, ..Settings::default() };
    let panels = [("first", "right", 260), ("second", "right", 300), ("third", "bottom", 200)];
    let (_fake, shell, cx) = at_sides(home, chosen, &panels, cx);
    shell.update_in(cx, |s, window, cx| {
        s.put_panel("first", Side::Left, window, cx);
        s.change_kept("first", cx, |k| (k.size, k.small) = (Some(333), true));
        s.show_panel("second", false, window, cx);
        s.settings.clone()
    })
}

/// What the file says of mods and designs, and the settings.
fn decided(home: &Home, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Value, Settings) {
    let file = std::fs::read_to_string(home.0.join("mods.json")).unwrap();
    (serde_json::from_str(&file).unwrap(), shell.read_with(cx, |s, _| s.settings.clone()))
}

/// A design that changes everything that it can, also for a mod that is not here.
fn dusk(home: &Home) {
    let panels = json!([
        {"mod": "first", "side": "bottom", "size": 180}, {"mod": "second", "side": "left", "size": 280},
        {"mod": "elsewhere", "side": "right", "size": 260},
    ]);
    let look = json!({"look": "light", "column": {"shown": false, "width": 240}, "panels": panels, "panes": {"gap": 10}});
    home.write("designs", "dusk", look, &[]);
}

/// A window of its own on the files that another one left.
fn again<'a>(home: &Home, settings: Settings, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (fake, shell, cx) = at_work_with(settings, cx, |_| {});
    cx.simulate_resize(size(px(1500.), px(900.)));
    open(&shell, &home.0, cx);
    (fake, shell, cx)
}

/// AC-10: a design is chosen over the places of its owner and undone, in the settings, which stay open.
/// The files and the look are as before.
#[gpui::test]
fn ac_10_a_design_is_taken_back_with_all_it_changed(cx: &mut TestAppContext) {
    let home = Home::new("design-back");
    let settings = moved_about(&home, &mut cx.clone());
    dusk(&home);
    let (_fake, shell, cx) = again(&home, settings, cx);
    let look = |cx: &mut VisualTestContext| {
        let gap = shell.read_with(cx, |s, _| s.gap());
        (cx.update(|_, cx| weavr_app::ui::style::theme(cx)), gap)
    };
    let (before, looked) = (decided(&home, &shell, cx), look(cx));
    for by_its_button in [true, false] {
        shell.update_in(cx, |s, window, cx| {
            s.open_settings(window, cx);
            s.choose_design(Some("dusk"), window, cx);
        });
        cx.run_until_parked();
        let (kept, settings) =
            shell.read_with(cx, |s, _| (["first", "second", "elsewhere"].map(|id| s.mods.kept(id)), s.settings.clone()));
        let places = kept.map(|k| (k.side, k.size, k.hidden));
        let of_design = [(Side::Bottom, 180), (Side::Left, 280), (Side::Right, 260)];
        assert_eq!(places, of_design.map(|(side, size)| (Some(side), Some(size), false)));
        assert_eq!((settings.look, settings.column, settings.column_width), (Look::Light, false, Some(240)));
        assert!(look(cx) != looked);
        shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, "The dusk is in use now."));
        if by_its_button {
            press_on(cx, "button Undo");
            assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(_)))), "it went with the button");
        } else {
            shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
        }
        assert_eq!(decided(&home, &shell, cx), before);
        assert!(look(cx) == looked);
        assert!(!shell.read_with(cx, |s, _| s.possible(Command::TakeBack)));
    }
}

/// AC-10: what was moved after the choice stays, after a restart and when the design is a newer one.
#[gpui::test]
fn ac_10_what_is_moved_after_a_design_stays(cx: &mut TestAppContext) {
    let home = Home::new("design-then");
    let settings = moved_about(&home, &mut cx.clone());
    dusk(&home);
    let mut later = cx.clone();
    let (_fake, shell, cx) = again(&home, settings, cx);
    shell.update_in(cx, |s, window, cx| {
        s.choose_design(Some("dusk"), window, cx);
        s.put_panel("second", Side::Right, window, cx);
        s.set(window, cx, |s| s.column = true);
    });
    assert!(!shell.read_with(cx, |s, _| s.possible(Command::TakeBack)), "the list was opened since");
    let after = decided(&home, &shell, cx);
    let panels = json!([{"mod": "second", "side": "bottom", "size": 170}]);
    home.write("designs", "dusk", json!({"version": "2", "column": {"shown": false}, "panels": panels}), &[]);
    shell.update_in(cx, |s, window, cx| s.look_at_mods(window, cx));
    assert_eq!(decided(&home, &shell, cx), after, "a newer one came");
    let (_other, shell, cx) = again(&home, after.1.clone(), &mut later);
    assert_eq!(decided(&home, &shell, cx), after, "a restart");
    assert_eq!(shell.read_with(cx, |s, _| s.mods.kept("second").side), Some(Side::Right));
}

/// AC-11: with a design it is as that says, and what it says nothing about is as at first; without one
/// each panel is where its mod wants it. The look and the layout stay. "Undo" brings all back.
#[gpui::test]
fn ac_11_as_usual_is_as_the_design_says(cx: &mut TestAppContext) {
    for design in [Some("dusk"), None] {
        let mut cx = cx.clone();
        let home = Home::new(&format!("usual-{}", design.is_some()));
        let settings = moved_about(&home, &mut cx.clone());
        dusk(&home);
        let (fake, shell, cx) = again(&home, settings, &mut cx);
        shell.update_in(cx, |s, window, cx| {
            s.choose_design(design, window, cx);
            // And on from there.
            s.set(window, cx, |s| (s.look, s.list_side, s.column_width) = (Look::Dark, sides::Side::Right, Some(320)));
            s.put_panel("first", Side::Right, window, cx);
            s.change_kept("third", cx, |k| (k.side, k.hidden, k.small) = (Some(Side::Top), true, true));
        });
        let (before, layout) = (decided(&home, &shell, cx), fake.layout(API).clone());
        let letters = place(cx, "small first").unwrap().center();
        right_click(cx, letters);
        press_on(cx, "cut Put the sides back as usual");
        let (kept, now) = shell.read_with(cx, |s, _| {
            let panels = ["first", "second", "third"].map(|id| (s.mods.panel(id).unwrap(), s.mods.kept(id)));
            (panels.map(|(panel, kept)| (panel.side, panel.size, kept.hidden, kept.small)), s.settings.clone())
        });
        let places = match design {
            Some(_) => [(Side::Bottom, 180), (Side::Left, 280), (Side::Bottom, 200)],
            None => [(Side::Right, 260), (Side::Right, 300), (Side::Bottom, 200)],
        };
        assert_eq!(kept, places.map(|(side, size)| (side, size, false, false)), "{design:?}");
        let (column, column_width) = if design.is_some() { (false, Some(240)) } else { (true, None) };
        assert_eq!(now, Settings { list_side: sides::Side::Left, column, column_width, ..before.1.clone() }, "{design:?}");
        assert_eq!(fake.layout(API), &layout);
        press_on(cx, "button Undo");
        assert_eq!(decided(&home, &shell, cx), before, "{design:?}");
    }
}

/// AC-16: "as usual" returns the size of the list and of the panel that were pulled together.
#[gpui::test]
fn ac_16_as_usual_returns_both_sizes(cx: &mut TestAppContext) {
    let home = Home::new("usual-sizes");
    let (mut fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "left", 240)], cx);
    let wide = |cx: &mut VisualTestContext| ["column", "panel first"].map(|name| place(cx, name).unwrap().size.width);
    let before = wide(cx);
    let edge = place(cx, "edge of first").unwrap().center();
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(edge + point(px(80.), px(0.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(edge + point(px(80.), px(0.)), MouseButton::Left, Modifiers::default());
    fake.run(cx);
    let pulled = wide(cx);
    assert!(pulled != before && pulled[0] == pulled[1]);
    shell.update_in(cx, |s, window, cx| s.run(Command::UsualPlaces, window, cx));
    assert_eq!(wide(cx), before);
    assert_eq!(shell.read_with(cx, |s, _| (s.settings.column_width, s.mods.kept("first").size)), (None, None));
    shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
    assert_eq!(wide(cx), pulled);
}

/// A panel goes back to where it was, hidden as it was, also from a window over the terminals. One
/// that nothing moved is none to take back.
#[gpui::test]
fn a_move_of_a_panel_is_taken_back(cx: &mut TestAppContext) {
    let home = Home::new("panel-back");
    let (_fake, shell, cx) = at_sides(&home, Settings::default(), &[("first", "right", 320)], cx);
    shell.update_in(cx, |s, window, cx| s.show_panel("first", false, window, cx));
    let before = decided(&home, &shell, cx);
    for (side, words) in [
        (Side::Left, "Left side of the window"),
        (Side::Bottom, "Bottom of the window"),
        (Side::Top, "Above the terminals"),
        (Side::Window, "In a window over the terminals"),
    ] {
        shell.update_in(cx, |s, window, cx| s.put_panel("first", side, window, cx));
        shell.read_with(cx, |s, _| assert_eq!(s.messages[0].text, format!("The first was moved: {words}.")));
        press_on(cx, "button Undo");
        assert_eq!(decided(&home, &shell, cx), before, "{side:?}");
    }
    shell.update_in(cx, |s, window, cx| s.put_panel("first", Side::Right, window, cx));
    assert!(shell.read_with(cx, |s, _| !s.mods.kept("first").hidden && !s.possible(Command::TakeBack)));
}

/// The chosen design may be missing, as when its folder was deleted: moves are taken back all the same.
#[gpui::test]
fn a_move_is_taken_back_also_when_the_design_is_missing(cx: &mut TestAppContext) {
    let home = Home::new("design-missing");
    let settings = moved_about(&home, &mut cx.clone());
    let (_fake, shell, cx) = again(&home, settings, cx);
    shell.update_in(cx, |s, _, cx| {
        s.mods.decided.design = Some("lost".into());
        s.keep_decisions(cx);
    });
    let before = decided(&home, &shell, cx);
    shell.update_in(cx, |s, window, cx| s.put_panel("first", Side::Right, window, cx));
    press_on(cx, "button Undo");
    assert_eq!(decided(&home, &shell, cx), before);
}

/// Nothing leads back to a design whose folder is gone, and removing one is not offered to be undone.
#[gpui::test]
fn a_design_that_was_removed_does_not_come_back(cx: &mut TestAppContext) {
    let home = Home::new("design-gone");
    let settings = moved_about(&home, &mut cx.clone());
    dusk(&home);
    let (_fake, shell, cx) = again(&home, settings, cx);
    let possible = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.possible(Command::TakeBack));
    for first_another in [true, false] {
        dusk(&home);
        shell.update_in(cx, |s, window, cx| {
            s.look_at_mods(window, cx);
            s.choose_design(Some("dusk"), window, cx);
            if first_another {
                s.choose_design(None, window, cx);
            }
        });
        assert!(possible(cx));
        shell.update_in(cx, |s, window, cx| s.remove_design("dusk", window, cx));
        cx.run_until_parked();
        assert!(!possible(cx) && place(cx, "button Undo").is_none(), "{first_another}");
        shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
        assert_eq!(shell.read_with(cx, |s, _| s.mods.decided.design.clone()), None);
    }
}

/// Whoever writes a task for an agent reads what they wrote; it is one line of text all the same.
#[gpui::test]
fn a_long_text_in_a_field_that_wraps_is_seen_whole(cx: &mut TestAppContext) {
    let home = Home::new("wrapping");
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1500.), px(900.)));
    let script = r#"let told = "nothing"; let wrap = true;
        weavr.view(() => ui.column(
            ui.field("task", {label: "Task", wrap, enter: (text) => { told = text; if (text === "narrow") wrap = false; }}),
            ui.field("name", {label: "Name"}),
            ui.row({gap: 6}, ui.field("why", {label: "Why", wrap: true, value: "because ".repeat(60)}), ui.button("Add", () => {})),
            ui.text(`told ${told}`), ui.text(wrap ? "wraps" : "one row")));"#;
    home.a_mod("list", json!({"panel": {"side": "right"}}), script);
    open(&shell, &home.0, cx);
    turn_on(&shell, "list", cx);
    until(&mut fake, &shell, cx, "the panel", |cx| seen(cx, "told nothing"));
    let field = shell.read_with(cx, |s, _| s.mods.get("list").unwrap().field("task").cloned()).unwrap();
    cx.update(|window, cx| window.focus(&field.read(cx).focus.clone(), cx));
    let high = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        f32::from(cx.debug_bounds("field Task").unwrap().size.height)
    };
    let text = |cx: &mut VisualTestContext| field.read_with(cx, |field, _| field.text().to_owned());
    let row = f32::from(cx.debug_bounds("field Name").unwrap().size.height);
    // Beside something it leaves that its room.
    let (panel, why, add) = ["panel list", "field Why", "button Add"].map(|part| cx.debug_bounds(part).unwrap()).into();
    assert!(why.right() < add.left() && add.right() <= panel.right(), "{why:?} {add:?} in {panel:?}");
    assert!(f32::from(why.size.height) > row);
    assert_eq!(high(cx), row, "one row while there is little in it");
    cx.simulate_input(&"look at the cart again and ".repeat(6));
    let some = high(cx);
    assert!(some > 2. * row && some < 8. * row, "{some}");
    let name = cx.debug_bounds("field Name").unwrap();
    assert!(name.top() > cx.debug_bounds("field Task").unwrap().bottom(), "what is below makes room");
    field.update(cx, |field, cx| field.set(&"look at the cart again and ".repeat(40), cx));
    assert_eq!(high(cx), 8. * row, "then it is scrolled");
    // What is pasted has no lines of its own, and Enter begins none.
    field.update(cx, |field, cx| field.select_all(cx));
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("fix\r\nthe cart\nand\tship".into()));
    press(cx, if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" });
    assert_eq!(text(cx), "fix the cart and ship");
    cx.simulate_keystrokes("enter");
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    until(&mut fake, &shell, cx, "the text", |cx| seen(cx, "told fix the cart and ship"));
    assert_eq!(text(cx), "fix the cart and ship");
    // A view may change its mind; what is written stays.
    field.update(cx, |field, cx| field.set("narrow", cx));
    press(cx, "enter");
    until(&mut fake, &shell, cx, "one row", |cx| seen(cx, "one row"));
    let now = shell.read_with(cx, |s, _| s.mods.get("list").unwrap().field("task").cloned()).unwrap();
    cx.simulate_input(&" and longer than one row".repeat(9));
    assert_eq!((now == field, high(cx)), (true, row));
    assert!(text(cx).starts_with("narrow and longer"));
}

// ---- its owner lets it from the card ----

const LETS_LINES: &str = "switch From now on The teller writes to agents without asking";
const LETS_STARTS: &str = "switch From now on The starter starts agents without asking";
const CAN_BE_TURNED_OFF: &str = "You can turn this off again in the settings of this mod.";
const ALL_ASK: &str = "All mods show you this first, because “Mods may act without asking” is off on the page for mods.";

/// Whether this mod may write and start without asking, as it is written down.
fn is_let(home: &Home, of: &str) -> (bool, bool) {
    let written = std::fs::read_to_string(home.0.join("mods.json")).unwrap();
    let kept = &serde_json::from_str::<Value>(&written).unwrap()["mods"][of];
    (kept["unasked"] == true, kept["starts_unasked"] == true)
}

/// The teller, which is asked for each line.
fn asks_first<'a>(home: &Home, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (fake, shell, cx) = teller(home, 1, cx);
    shell.update(cx, |s, cx| s.change_kept("teller", cx, |kept| kept.unasked = false));
    (fake, shell, cx)
}

fn is_on(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.is_letting())
}

#[gpui::test]
fn a_mod_is_let_to_write_from_its_card(cx: &mut TestAppContext) {
    let home = Home::new("card-lines");
    let (mut fake, shell, cx) = asks_first(&home, cx);
    let hint = weavr_app_model::text::Texts::new(weavr_app_model::text::Lang::En).get("mods.unasked_hint");
    tell(&mut fake, &shell, cx);
    // tell() waits longer than the first moment: the next card is one that has just come.
    assert!(is_asked(cx) && !is_on(&shell, cx) && !seen(cx, &hint));
    press_on(cx, LETS_LINES);
    assert!(is_on(&shell, cx) && seen(cx, &hint) && seen(cx, CAN_BE_TURNED_OFF));
    assert_eq!(is_let(&home, "teller"), (false, false), "turning it on changes nothing yet");
    // What stands there now is something else to say yes to: that has a first moment of its own.
    assert!(click(cx, "Send"));
    assert!(is_asked(cx));
    read_it(cx);
    press_on(cx, LETS_LINES);
    assert!(!is_on(&shell, cx) && !seen(cx, &hint), "it can be turned off again");
    read_it(cx);
    press_on(cx, LETS_LINES);
    // No saves nothing, and the next card begins anew.
    assert!(click_seen(cx, "Not now"));
    assert_eq!(is_let(&home, "teller"), (false, false));
    tell(&mut fake, &shell, cx);
    assert!(is_asked(cx) && !is_on(&shell, cx));
    // Yes without it lets this one line go.
    assert!(click_seen(cx, "Send"));
    a_moment(&mut fake, &shell, cx);
    assert_eq!((fake.typed(1).as_str(), is_let(&home, "teller")), (LINE, (false, false)));
    cx.executor().advance_clock(Duration::from_secs(5));
    tell(&mut fake, &shell, cx);
    press_on(cx, LETS_LINES);
    assert!(click_seen(cx, "Send"));
    assert_eq!(is_let(&home, "teller"), (true, false), "lines, and no starts");
    a_moment(&mut fake, &shell, cx);
    assert_eq!(fake.typed(1), LINE);
    let did = std::fs::read_to_string(home.0.join("mods-did.json")).unwrap();
    assert!(!did.contains("\"seen\":false"), "its owner saw this one: {did}");
    // From now on, with a notice.
    cx.executor().advance_clock(Duration::from_secs(5));
    tell(&mut fake, &shell, cx);
    assert!(!is_asked(cx));
    assert_eq!(fake.typed(1), LINE);
    assert!(shell.read_with(cx, |s, _| s.messages.iter().any(|m| m.text.contains("The teller"))));
}

/// The first moment of a card is that of the switch, too.
#[gpui::test]
fn the_switch_of_a_card_does_nothing_in_its_first_moment(cx: &mut TestAppContext) {
    let home = Home::new("card-first");
    let (mut fake, shell, cx) = starter(&home, cx);
    begin_asks(&mut fake, &shell, cx);
    press_on(cx, LETS_STARTS);
    assert!(!is_on(&shell, cx));
    read_it(cx);
    press_on(cx, LETS_STARTS);
    assert!(is_on(&shell, cx));
}

#[gpui::test]
fn a_mod_is_let_to_start_agents_from_its_card(cx: &mut TestAppContext) {
    let home = Home::new("card-starts");
    let (mut fake, shell, cx) = starter(&home, cx);
    begin_asks(&mut fake, &shell, cx);
    read_it(cx);
    press_on(cx, LETS_STARTS);
    let hint = weavr_app_model::text::Texts::new(weavr_app_model::text::Lang::En).get("mods.starts_unasked_hint");
    assert!(seen(cx, &hint));
    assert!(click_seen(cx, "Start"));
    until(&mut fake, &shell, cx, "the start", |cx| seen(cx, "said started codex") && seen(cx, "may unseen no"));
    assert_eq!(is_let(&home, "starter"), (false, true), "starts, and no lines");
    fake.show(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    begin(&mut fake, &shell, "started codex-2", cx);
    assert_eq!(begun(&fake).len(), 2);
}

/// Where a card comes in any case the switch would promise too much.
#[gpui::test]
fn a_card_that_comes_in_any_case_has_no_switch(cx: &mut TestAppContext) {
    let home = Home::new("card-any");
    let (mut fake, shell, cx) = asks_first(&home, cx);
    let has_switch = |cx: &mut VisualTestContext| place(cx, LETS_LINES).is_some();
    for remote in [Some(shared_with("elif")), None] {
        fake.look.remote = remote;
        fake.show(cx);
        tell(&mut fake, &shell, cx);
        assert!(is_asked(cx) && !has_switch(cx) && !seen(cx, ALL_ASK));
        assert!(click_seen(cx, "Not now"));
    }
    // Somebody comes while it is on: what is pressed then lets nothing but this line.
    well(&mut fake, 1, cx);
    tell(&mut fake, &shell, cx);
    press_on(cx, LETS_LINES);
    assert!(is_on(&shell, cx));
    fake.look.remote = Some(shared_with("elif"));
    fake.show(cx);
    a_moment(&mut fake, &shell, cx);
    assert!(!has_switch(cx) && !is_on(&shell, cx));
    // They go again: the same card, and its switch is off.
    well(&mut fake, 1, cx);
    assert!(has_switch(cx) && !is_on(&shell, cx));
    fake.look.remote = Some(shared_with("elif"));
    fake.show(cx);
    assert!(click_seen(cx, "Send"));
    assert_eq!(is_let(&home, "teller"), (false, false));
    // And gone again it is off.
    well(&mut fake, 1, cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    fake.run(cx);
    tell(&mut fake, &shell, cx);
    assert!(is_asked(cx) && has_switch(cx) && !is_on(&shell, cx));
}

#[gpui::test]
fn where_all_mods_ask_the_card_says_so_instead(cx: &mut TestAppContext) {
    let home = Home::new("card-all");
    let (mut fake, shell, cx) = asks_first(&home, cx);
    tell(&mut fake, &shell, cx);
    press_on(cx, LETS_LINES);
    // Also when that is turned off while the card is there.
    shell.update(cx, |s, cx| s.turn_unseen(false, cx));
    a_moment(&mut fake, &shell, cx);
    assert!(place(cx, LETS_LINES).is_none() && seen(cx, ALL_ASK) && !is_on(&shell, cx));
    assert!(shell.read_with(cx, |s, cx| s.words_of_line(cx).unwrap()).contains(ALL_ASK));
    assert!(click_seen(cx, "Send"));
    assert_eq!(is_let(&home, "teller"), (false, false));
}

/// A line that its owner let already, and that is shown only because it could not be noted.
#[gpui::test]
fn a_mod_that_was_let_already_has_no_switch_on_its_card(cx: &mut TestAppContext) {
    let home = Home::new("card-let");
    let (mut fake, shell, cx) = teller(&home, 1, cx);
    std::fs::create_dir_all(home.0.join("mods-did.json/x")).unwrap();
    tell(&mut fake, &shell, cx);
    assert!(is_asked(cx) && place(cx, LETS_LINES).is_none() && !seen(cx, ALL_ASK));
}

/// Two lines wait: the second one is still shown, and has nothing more to let.
#[gpui::test]
fn what_is_let_from_one_card_is_not_asked_on_the_next(cx: &mut TestAppContext) {
    let home = Home::new("card-two");
    let (mut fake, shell, cx) = asks_first(&home, cx);
    tell(&mut fake, &shell, cx);
    tell(&mut fake, &shell, cx);
    press_on(cx, LETS_LINES);
    assert!(click_seen(cx, "Send"));
    a_moment(&mut fake, &shell, cx);
    assert!(is_asked(cx) && !is_on(&shell, cx) && place(cx, LETS_LINES).is_none());
}

/// With the keyboard alone, and for whoever hears the screen.
#[gpui::test]
fn the_switch_of_a_card_is_reached_and_said(cx: &mut TestAppContext) {
    let home = Home::new("card-keys");
    let (mut fake, shell, cx) = asks_first(&home, cx);
    tell(&mut fake, &shell, cx);
    let label = LETS_LINES.trim_start_matches("switch ");
    let tree: Value = serde_json::from_str(&told(cx)).unwrap();
    let switch = |tree: &Value| {
        let mut nodes = tree["nodes"].as_object().unwrap().values().cloned();
        nodes.find(|n| n["aria"]["label"] == label && n["aria"]["role"] == "Switch")
    };
    assert!(switch(&tree).is_some(), "no such switch");
    let mut steps = 0;
    while !cx.update(|window, cx| cx.global::<Stops>().is_on("line lets", window)) {
        steps += 1;
        assert!(steps < 40, "the keyboard does not get there");
        press(cx, "shift-tab");
    }
    press(cx, "space");
    assert!(is_on(&shell, cx));
    assert!(told(cx).contains(CAN_BE_TURNED_OFF));
    press(cx, "tab");
    press(cx, "tab");
    read_it(cx);
    press(cx, "enter");
    assert_eq!(is_let(&home, "teller"), (true, false));
}
