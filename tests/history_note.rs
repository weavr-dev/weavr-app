//! `session-14`: a terminal whose agent keeps no history in it says so, and the switch for that is the
//! service's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_app_model::text::{Lang, Texts};
use weavr_client::Request;

const LABEL: &str = "cut History bar off";
const SWITCH: &str = "switch Conversation history bar";
const SAYS: &str = "switch Say when the bar is off";
const TOLD: &str = "words Claude opened with the history bar here. You can change that in Settings.";
const FULL: &str = "\x1b[?1049h\x1b[2J> hello";
const NORMAL: &str = "\x1b[?1049l";

fn sees(cx: &mut VisualTestContext, what: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what).is_some()
}

/// The label, with words or without.
fn has_label(cx: &mut VisualTestContext) -> bool {
    sees(cx, format!("no history {}", id(1)).leak())
}

fn agent(fake: &mut Fake, name: &str, cx: &mut VisualTestContext) {
    // One that comes after another came after it had gone.
    fake.stage(&[]);
    fake.show(cx);
    fake.stage(&[(1, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].name = name.into();
    fake.show(cx);
}

/// A window in which Claude Code is in the first terminal, on the whole screen.
fn with(history: Option<(bool, bool)>, told: bool, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { history_told: told, ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.history = history;
        if history.is_none() {
            fake.look.contract = 23;
        }
    });
    cx.simulate_resize(size(px(1500.), px(800.)));
    piece(&fake, 1, FULL);
    agent(&mut fake, "Claude Code", cx);
    (fake, shell, cx)
}

fn page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Terminals, window, cx));
    fake.run(cx);
    read_it(cx);
}

fn move_switch(fake: &mut Fake, what: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(what).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
}

fn asked(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::HistoryBar | Request::HistoryBarSet { .. }))
}

/// AC-9.
#[gpui::test]
fn the_label_stands_where_claude_code_leaves_no_history(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some((true, false)), true, cx);
    assert!(has_label(cx) && sees(cx, LABEL));
    piece(&fake, 1, NORMAL);
    fake.show(cx);
    assert!(!has_label(cx), "the bar is there");
    piece(&fake, 1, FULL);
    for other in ["Codex", "OpenCode"] {
        agent(&mut fake, other, cx);
        assert!(!has_label(cx), "{other}");
    }
    fake.stage(&[]);
    fake.show(cx);
    assert!(!has_label(cx), "another program");
    agent(&mut fake, "Claude Code", cx);
    assert!(has_label(cx));
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.history_label = false));
    assert!(!has_label(cx), "put away");
}

/// AC-9: whoever wants it so is not told.
#[gpui::test]
fn nobody_is_told_who_turned_it_off_or_set_it_themselves(cx: &mut TestAppContext) {
    for (history, stands) in [((true, false), true), ((false, false), false), ((true, true), false), ((false, true), false)] {
        let mut cx = cx.clone();
        let (_, _, cx) = with(Some(history), true, &mut cx);
        assert_eq!(has_label(cx), stands, "{history:?}");
    }
}

/// AC-10.
#[gpui::test]
fn a_click_on_the_label_opens_the_settings_and_the_pointer_alone_does_not(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some((true, false)), true, cx);
    let at = cx.debug_bounds(LABEL).unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Terminals)))));
    let (switch, others) = (cx.debug_bounds(SWITCH).unwrap(), cx.debug_bounds("switch Go on after a restart").unwrap());
    assert!(switch.bottom() < others.top(), "first on the page");
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    // Only the sign has room.
    cx.simulate_resize(size(px(700.), px(800.)));
    fake.show(cx);
    fake.show(cx);
    assert!(has_label(cx) && !sees(cx, LABEL));
}

/// AC-10: the reason stands below the head, wherever on the label the pointer rests, and goes with the click.
#[gpui::test]
fn the_reason_covers_no_label_and_goes_with_the_click(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some((true, false)), true, cx);
    let why = "words Claude fills the whole screen here, so your messages cannot stand at the right. The bar comes when this \
               terminal is opened again.";
    let label: &str = format!("no history {}", id(1)).leak();
    for scale in [1., 2.25] {
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
        cx.simulate_resize(size(px(1400. * scale), px(800. * scale)));
        fake.show(cx);
        let there = cx.debug_bounds(label).unwrap();
        for at in [there.origin + point(px(12.), px(1.)), there.center(), there.bottom_right() - point(px(12.), px(1.))] {
            cx.simulate_mouse_move(there.origin - point(px(200.), px(-300.)), None, Modifiers::default());
            assert!(!sees(cx, why));
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.executor().advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            let words = cx.debug_bounds(why).unwrap_or_else(|| panic!("nothing is said at {at:?}"));
            assert!(words.top() >= there.bottom(), "{words:?} over {there:?}");
        }
    }
    let at = cx.debug_bounds(label).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| s.overlay.is_some()));
    assert!(!sees(cx, why), "over the settings");
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    assert!(!sees(cx, why), "it does not come back");
}

/// AC-11.
#[gpui::test]
fn the_switch_is_the_services(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some((true, false)), true, cx);
    page(&mut fake, &shell, cx);
    fake.refuse_history = Some("history_bar_not_saved");
    move_switch(&mut fake, SWITCH, cx);
    assert!(shell.read_with(cx, |s, _| s.history.unwrap().on), "refused, so as before");
    let why = "words The choice could not be written down, so nothing changed. Check that the disk has room, then try again.";
    assert!(sees(cx, why));
    fake.refuse_history = None;
    read_it(cx);
    move_switch(&mut fake, SWITCH, cx);
    assert_eq!(fake.history, Some((false, false)));
    assert!(!sees(cx, SAYS), "nothing is said while it is off");
    read_it(cx);
    move_switch(&mut fake, SWITCH, cx);
    assert_eq!(fake.history, Some((true, false)));
    read_it(cx);
    move_switch(&mut fake, SAYS, cx);
    assert!(!fake.kept().history_label);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(!has_label(cx));

    // Set by the person: it says so and does not move.
    fake.history = Some((true, true));
    page(&mut fake, &shell, cx);
    let own = "words You have set CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN on this computer yourself. For Claude that counts, and not this switch.";
    assert!(sees(cx, own));
    let sets = |fake: &Fake| fake.count(|r| matches!(r, Request::HistoryBarSet { .. }));
    let before = sets(&fake);
    read_it(cx);
    let at = cx.debug_bounds("words Conversation history bar").unwrap();
    cx.simulate_click(at.top_right() + point(px(330.), px(20.)), Modifiers::default());
    fake.run(cx);
    assert_eq!(sets(&fake), before);
}

/// AC-12.
#[gpui::test]
fn a_service_from_before_is_asked_nothing_and_shows_no_switch(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(None, false, cx);
    assert!(has_label(cx));
    page(&mut fake, &shell, cx);
    assert!(!sees(cx, SWITCH) && sees(cx, SAYS));
    let old = "words The local service is from before this switch. Until it is a newer one, type /tui default in Claude.";
    assert!(sees(cx, old));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    piece(&fake, 1, NORMAL);
    fake.show(cx);
    assert!(!sees(cx, TOLD) && !fake.kept().history_told);
    assert_eq!(asked(&fake), 0);
}

/// AC-13.
#[gpui::test]
fn that_it_opened_with_the_bar_is_said_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Some((true, false)), false, cx);
    assert!(!sees(cx, TOLD), "it has no bar");
    piece(&fake, 1, NORMAL);
    agent(&mut fake, "Codex", cx);
    assert!(!sees(cx, TOLD), "another agent");
    agent(&mut fake, "Claude Code", cx);
    assert!(sees(cx, TOLD) && fake.kept().history_told);
    read_it(cx);
    assert!(click(cx, "Settings"));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Terminals)))));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.show(cx);
    assert!(!sees(cx, TOLD));
}

#[gpui::test]
fn whoever_moved_the_switch_or_wants_no_messages_is_not_told(cx: &mut TestAppContext) {
    for (history, change) in [
        ((false, false), (|_: &mut Settings| ()) as fn(&mut Settings)),
        ((true, true), |_| ()),
        ((true, false), |s| s.messages = false),
    ] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = with(Some(history), false, &mut cx);
        shell.update_in(cx, |s, window, cx| s.set(window, cx, change));
        piece(&fake, 1, NORMAL);
        fake.show(cx);
        assert!(!sees(cx, TOLD) && !fake.kept().history_told, "{history:?}");
        if history == (false, false) {
            page(&mut fake, &shell, cx);
            move_switch(&mut fake, SWITCH, cx);
            shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
            fake.show(cx);
            assert!(!sees(cx, TOLD) && fake.kept().history_told, "they know it");
        }
    }
}

/// AC-14: in every width all of it is in the head, beside the eye and the buttons. The name of the terminal
/// can be read wherever the words stand, and elsewhere it gives only the room of the sign.
#[gpui::test]
fn the_label_has_room_in_every_pane(cx: &mut TestAppContext) {
    for lang in [Lang::En, Lang::Tr] {
        for scale in [1., 1.5, 2.25] {
            let mut cx = cx.clone();
            let settings = Settings { language: Some(lang), history_told: true, column: false, ..Settings::default() };
            let (mut fake, shell, cx) = at_work_with(settings, &mut cx, |fake| {
                fake.history = Some((true, false));
                fake.log_in();
                fake.look.shares = vec![shared_out(1, "api")];
            });
            shell.update_in(cx, |s, window, cx| s.follow_text_scale(scale, window, cx));
            piece(&fake, 1, FULL);
            for width in [360., 420., 520., 600., 760., 1000., 1400.] {
                let place = format!("{lang:?}, {scale}, {width}");
                cx.simulate_resize(size(px(width * scale), px(700. * scale)));
                agent(&mut fake, "Claude Code", cx);
                fake.show(cx);
                let one = |what: String, cx: &mut VisualTestContext| {
                    cx.debug_bounds(what.clone().leak()).unwrap_or_else(|| panic!("no {what}: {place}"))
                };
                let head = one(format!("header {}", id(1)), cx);
                let label = one(format!("no history {}", id(1)), cx);
                let eye = one(format!("head eye {} open", id(1)), cx);
                let name = one("cut api".into(), cx);
                assert!(label.right() <= eye.left() && eye.right() <= head.right(), "{place}: {label:?} {eye:?} {head:?}");
                let words = sees(cx, format!("cut {}", Texts::new(lang).get("pane.no_history")).leak());
                shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.history_label = false));
                cx.run_until_parked();
                let alone = one("cut api".into(), cx).size.width;
                shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.history_label = true));
                let needs = if words { alone } else { alone - px(33. * scale) };
                // What has no room at all is cut away, with the label or without.
                let apart = name.size.width == px(0.) || name.right() <= label.left();
                assert!(apart && name.size.width >= needs, "{place}: {name:?} {label:?} {alone:?}");
                assert!(label.size.width >= px(22. * scale), "{place}: {label:?}");
            }
        }
    }
}
