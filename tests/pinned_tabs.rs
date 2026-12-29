//! Pinned tabs (`arrange-3`): small, in front of the others, and not closed by mistake.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{
    Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext, VisualTestContext,
    point, px, size,
};
use support::*;
use weavr_app::ui::closing::TAKE_BACK;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::palette::Act;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::panes;
use weavr_app_model::settings::Settings;
use weavr_app_model::text::Lang;
use weavr_app_model::tree::Row;
use weavr_client::{RemoteStatus, RemoteWatching, Request, SessionView};
use weavr_types::{Continues, HELPER_STAYS, Layout, SessionId, SessionState};

type Work<'a> = (Fake, Entity<Shell>, &'a mut VisualTestContext);

type Way = fn(&Entity<Shell>, &mut Fake, &mut VisualTestContext);

/// A tab for each name, numbered from 1, of which the first ones are pinned; the first is in front.
fn row(names: &[&str], pinned: usize, fake: &mut Fake) {
    let mut layout = tab_with(1);
    for n in 2..=names.len() as u8 {
        let pane = layout.new_tab(&n.to_string());
        layout.assign(pane, SessionId::parse(&id(n)).unwrap());
    }
    layout.active_tab = 0;
    for tab in 0..pinned {
        let pane = layout.tabs[tab].focus;
        assert!(layout.pin_tab(pane, true));
    }
    fake.layouts[0].1 = layout;
    fake.look.sessions = names.iter().enumerate().map(|(n, name)| session(n as u8 + 1, name, API)).collect();
    fake.look.sessions.push(session(50, "cart", WEB));
    fake.layouts[1].1 = tab_with(50);
}

fn with_row<'a>(names: &[&str], pinned: usize, cx: &'a mut TestAppContext) -> Work<'a> {
    at_work_after(cx, |fake| row(names, pinned, fake))
}

/// `server` is pinned and in front; `tests` and `logs` are not.
fn one_pinned(cx: &mut TestAppContext) -> Work<'_> {
    with_row(&["server", "tests", "logs"], 1, cx)
}

fn run(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, command: Command) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    fake.run(cx);
}

fn ended(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| if let Request::Terminate { target } = r { Some(target.clone()) } else { None };
    fake.asked.iter().filter_map(one).collect()
}

/// The terminals of each tab and whether it is pinned.
fn tabs(layout: &Layout) -> Vec<(Vec<String>, bool)> {
    layout.tabs.iter().map(|tab| (panes::terminals_in(tab), tab.pinned)).collect()
}

/// The first of each tab, by its number, and whether that is pinned.
fn order(layout: &Layout) -> Vec<(u8, bool)> {
    let number = |of: &str| (1..200).find(|n| id(*n) == of).unwrap();
    tabs(layout).into_iter().map(|(all, pinned)| (all.first().map_or(0, |of| number(of)), pinned)).collect()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row| match row {
        Row::Terminal(t) => Some(t.name),
        Row::Ended(t) => Some(format!("({})", t.name)),
        _ => None,
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().filter_map(one).collect())
}

fn after(time: Duration, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    fake.run(cx);
}

fn seen(cx: &mut VisualTestContext, what: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak())
}

/// Another window has pinned the tab of this terminal, and this one has not looked since.
fn pinned_unseen(n: u8, fake: &mut Fake) {
    let layout = &mut fake.layouts[0].1;
    let pane = panes::tab_of(layout, &id(n)).unwrap().1;
    assert!(layout.pin_tab(pane, true));
    fake.revision += 1;
}

const STAYED: &str = "server is pinned and was not closed.";

// ---- not closed by mistake ----

#[gpui::test]
fn ac_3_no_way_of_closing_takes_a_pinned_tab_away(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    let before = fake.layout(API).clone();
    let ways: [(&str, Way); 5] = [
        ("the middle button", |_, _, cx| {
            let at = cx.debug_bounds("whole tab 0").unwrap().center();
            cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
        }),
        ("the keys", |_, _, cx| cx.simulate_keystrokes("ctrl-shift-w")),
        ("the command", |shell, fake, cx| run(shell, fake, cx, Command::CloseTab)),
        ("the background", |shell, fake, cx| run(shell, fake, cx, Command::ToBackground)),
        ("the command for a pane", |shell, fake, cx| run(shell, fake, cx, Command::ClosePane)),
    ];
    for (what, way) in ways {
        way(&shell, &mut fake, cx);
        fake.run(cx);
        assert_eq!(told(&shell, cx), [STAYED], "{what}");
        assert_eq!((tabs(fake.layout(API)), ended(&fake).len()), (tabs(&before), 0), "{what}");
        shell.update(cx, |s, _| s.messages.clear());
        cx.simulate_input("x");
        assert_eq!(fake.typed(1), "x", "{what}: the keyboard is where it was");
    }
    after(TAKE_BACK, &mut fake, cx);
    assert_eq!((tabs(fake.layout(API)), ended(&fake).len()), (tabs(&before), 0));
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack), "nothing was closed"));
}

/// Only what is all of a pinned tab stays.
#[gpui::test]
fn a_pane_beside_another_one_is_closed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let pane = layout.tabs[0].focus;
        assert!(layout.pin_tab(pane, true));
    });
    run(&shell, &mut fake, cx, Command::ClosePane);
    assert_eq!(tabs(fake.layout(API)), [(vec![id(2)], true)]);
    run(&shell, &mut fake, cx, Command::ClosePane);
    assert_eq!(tabs(fake.layout(API)), [(vec![id(2)], true)], "the last one stays");
    after(TAKE_BACK, &mut fake, cx);
    assert_eq!(ended(&fake), [id(1)]);
}

/// The other window was faster, and this one has not seen it when the answer is given.
#[gpui::test]
fn what_was_pinned_elsewhere_does_not_end_after_the_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
    fake.going = Some(vec![(1, "npm", None)]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    pinned_unseen(1, &mut fake);
    assert!(click_seen(cx, "End and close"));
    fake.run(cx);
    assert_eq!(ended(&fake), [""; 0]);
    assert_eq!(order(fake.layout(API)), [(1, true), (2, false)]);
    assert_eq!(listed(&shell, cx), ["server", "tests", "cart"]);
}

/// This window sees it while the question is open.
#[gpui::test]
fn a_question_about_what_is_pinned_by_now_closes_nothing(cx: &mut TestAppContext) {
    for answer in ["End and close", "Keep in the background"] {
        let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
        fake.going = Some(vec![(1, "npm", None)]);
        run(&shell, &mut fake, cx, Command::CloseTab);
        pinned_unseen(1, &mut fake);
        shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
        fake.run(cx);
        assert!(click_seen(cx, answer));
        fake.run(cx);
        assert_eq!((ended(&fake).len(), order(fake.layout(API))), (0, vec![(1, true), (2, false)]), "{answer}");
        assert_eq!(told(&shell, cx)[0], STAYED);
    }
}

/// What is idle is closed without a question, and ends some seconds later.
#[gpui::test]
fn what_was_pinned_elsewhere_does_not_end_later(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
    pinned_unseen(1, &mut fake);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(!told(&shell, cx).iter().any(|line| line.contains("was closed")), "{:?}", told(&shell, cx));
    after(TAKE_BACK, &mut fake, cx);
    assert_eq!(ended(&fake), [""; 0]);
    assert_eq!(order(fake.layout(API)), [(1, true), (2, false)]);
    assert_eq!(listed(&shell, cx), ["server", "tests", "cart"]);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

/// The same when the person has gone to another workspace meanwhile.
#[gpui::test]
fn what_was_pinned_elsewhere_does_not_end_from_another_workspace(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
    pinned_unseen(1, &mut fake);
    shell.update_in(cx, |s, window, cx| {
        s.run(Command::CloseTab, window, cx);
        s.open_project(WEB.into(), window, cx);
    });
    fake.run(cx);
    after(TAKE_BACK, &mut fake, cx);
    assert_eq!((ended(&fake).len(), order(fake.layout(API))), (0, vec![(1, true), (2, false)]));
    assert_eq!(listed(&shell, cx), ["server", "tests", "cart"]);
}

/// The tabs are stored first, also when others are on their way already.
#[gpui::test]
fn a_program_ends_only_after_its_tab_is_gone_from_the_service(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
    let saves = |r: &Request| matches!(r, Request::SaveLayout { .. });
    fake.going = Some(vec![(1, "npm", None)]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    // Another change is being stored.
    shell.update_in(cx, |s, window, cx| s.save_layout(window, cx));
    let mut first = fake.hold(saves, cx);
    assert!(click_seen(cx, "End and close"));
    assert!(fake.hold(saves, cx).is_empty(), "one at a time");
    assert_eq!((ended(&fake).len(), listed(&shell, cx).len()), (0, 2), "it is gone from the list at once");
    let stored = fake.reply(&first[0].request);
    first.remove(0).answer(stored, cx);
    let mut second = fake.hold(saves, cx);
    assert_eq!((second.len(), ended(&fake).len()), (1, 0));
    second.remove(0).go_on(&mut fake, cx);
    assert_eq!(ended(&fake), [id(1)]);
}

/// What cannot be stored ends nothing: the terminal is in the list again.
#[gpui::test]
fn a_program_does_not_end_when_the_tabs_cannot_be_stored(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
    fake.going = Some(vec![(1, "npm", None)]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    read_it(cx);
    assert!(click(cx, "End and close"));
    let mut held = fake.hold(|r| matches!(r, Request::SaveLayout { .. }), cx);
    held.remove(0).answer(weavr_client::Response::Error { code: "invalid_request".into() }, cx);
    fake.run(cx);
    assert!(ended(&fake).is_empty());
    assert!(listed(&shell, cx).contains(&"server".to_owned()));
    shell.read_with(cx, |s, _| assert!(s.messages[0].failure));
}

/// The person ends the program itself: it ends, and its tab shows that.
#[gpui::test]
fn a_program_that_is_ended_leaves_its_pinned_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    shell.update_in(cx, |s, window, cx| s.end_program(id(1), window, cx));
    fake.run(cx);
    assert_eq!((ended(&fake), order(fake.layout(API))), (vec![id(1)], vec![(1, true), (2, false), (3, false)]));
    fake.look.sessions.push(SessionView { state: SessionState::Exited, exit_code: Some(0), ..session(1, "server", API) });
    fake.show(cx);
    assert!(listed(&shell, cx).contains(&"(server)".to_owned()), "{:?}", listed(&shell, cx));
}

#[gpui::test]
fn a_helper_that_finished_in_a_pinned_tab_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    fake.look.sessions[1].started_by = Some(id(3));
    fake.look.sessions[2].started_by = None;
    pinned_unseen(2, &mut fake);
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.show(cx);
    fake.look.sessions[1].state = SessionState::Exited;
    fake.look.sessions[1].exit_code = Some(0);
    fake.show(cx);
    let asked = fake.asked.len();
    for _ in 0..30 {
        after(HELPER_STAYS / 10, &mut fake, cx);
    }
    assert_eq!(order(fake.layout(API)), [(1, true), (2, true), (3, false)]);
    let more: Vec<_> =
        fake.asked[asked..].iter().filter(|r| matches!(r, Request::OpenWorkspace { .. } | Request::SaveLayout { .. })).collect();
    assert!(more.is_empty(), "it is not tried again and again: {more:?}");
    assert!(listed(&shell, cx).contains(&"(tests)".to_owned()), "{:?}", listed(&shell, cx));
}

/// The command counts what it closes.
#[gpui::test]
fn closing_all_that_ended_leaves_the_pinned_ones(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests", "logs", "notes"], 1, cx);
    for n in [0, 1, 2] {
        fake.look.sessions[n].state = SessionState::Exited;
        fake.look.sessions[n].exit_code = Some(0);
    }
    fake.show(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.ended_tabs(), [1, 2]));
    run(&shell, &mut fake, cx, Command::CloseEndedTabs);
    assert_eq!(order(fake.layout(API)), [(1, true), (4, false)]);
}

/// The button in the list, for one that ended in a workspace that is not open.
#[gpui::test]
fn a_pinned_tab_of_another_workspace_stays_too(cx: &mut TestAppContext) {
    for continues in [None, Some(Continues::Yes)] {
        let (mut fake, shell, cx) = with_row(&["server", "tests"], 0, cx);
        let pane = fake.layouts[1].1.tabs[0].focus;
        assert!(fake.layouts[1].1.pin_tab(pane, true));
        let cart = fake.look.sessions.pop().unwrap();
        fake.ended = vec![SessionView { state: SessionState::Exited, exit_code: Some(0), continues, ..cart }];
        shell.update_in(cx, |s, window, cx| s.look_at_other(WEB.into(), window, cx));
        fake.show(cx);
        shell.update_in(cx, |s, window, cx| s.close_ended(&id(50), window, cx));
        fake.run(cx);
        shell.read_with(cx, |s, _| assert!(s.overlay.is_none(), "there is nothing to ask"));
        assert_eq!(tabs(fake.layout(WEB)), [(vec![id(50)], true)]);
        assert_eq!(told(&shell, cx), ["cart is pinned and was not closed."]);
    }
}

/// "Unpin" in the line does what it says, here and in a workspace that is not open.
#[gpui::test]
fn ac_3_the_line_takes_the_pin_away(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests"], 2, cx);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert!(click(cx, "Unpin"));
    fake.run(cx);
    assert_eq!(order(fake.layout(API)), [(2, true), (1, false)]);
    assert_eq!(told(&shell, cx), ["server is not pinned any more."]);
    run(&shell, &mut fake, cx, Command::CloseTab);
    assert_eq!(order(fake.layout(API)), [(2, true)], "it is one like the others now");

    let (mut fake, shell, cx) = one_pinned(cx);
    let pane = fake.layouts[1].1.tabs[0].focus;
    assert!(fake.layouts[1].1.pin_tab(pane, true));
    let cart = fake.look.sessions.pop().unwrap();
    fake.ended = vec![SessionView { state: SessionState::Exited, exit_code: Some(0), ..cart }];
    shell.update_in(cx, |s, window, cx| s.look_at_other(WEB.into(), window, cx));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.close_ended(&id(50), window, cx));
    fake.run(cx);
    assert!(click(cx, "Unpin"));
    fake.run(cx);
    assert_eq!(tabs(fake.layout(WEB)), [(vec![id(50)], false)]);
    assert_eq!(order(fake.layout(API))[0], (1, true), "only that one");
}

// ---- pinning ----

fn right_click(what: &str, cx: &mut VisualTestContext) {
    let at = seen(cx, what).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
}

fn click_row(words: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = seen(cx, &format!("cut {words}")).unwrap_or_else(|| panic!("no row {words}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
}

fn in_the_list(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, cx| s.palette_items("", cx).iter().any(|item| item.act == Act::Run(Command::PinTab)))
}

fn carry(from: &str, to: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = seen(cx, from).unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    for at in [at + point(px(9.), px(3.)), to] {
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }
    fake.run(cx);
}

fn let_go(at: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

#[gpui::test]
fn ac_1_both_menus_and_the_command_pin_and_unpin(app: &mut TestAppContext) {
    let names = ["server", "tests", "logs"];
    let (mut fake, shell, cx) = with_row(&names, 0, app);
    for (menu, n) in [("whole tab 2", 3), ("header", 3), ("header", 1)] {
        shell.update_in(cx, |s, window, cx| s.go_to(&id(n), window, cx));
        fake.run(cx);
        let menu = if menu == "header" { format!("header {}", id(n)) } else { menu.to_owned() };
        right_click(&menu, cx);
        click_row("Pin the tab", &mut fake, cx);
        let at = order(fake.layout(API)).iter().position(|one| *one == (n, true)).unwrap_or_else(|| panic!("{menu}"));
        assert_eq!((at, fake.layout(API).active_tab), (0, 0), "{menu}: the same one is in front");
        cx.simulate_input("x");
        assert_eq!(fake.typed(n), "x", "{menu}");
        right_click(if menu.starts_with("whole") { "whole tab 0" } else { &menu }, cx);
        click_row("Unpin the tab", &mut fake, cx);
        assert!(order(fake.layout(API)).iter().all(|(_, pinned)| !pinned), "{menu}");
    }
    assert!(in_the_list(&shell, cx));
    run(&shell, &mut fake, cx, Command::PinTab);
    let stored = fake.layout(API).clone();
    assert_eq!(order(&stored)[0], (1, true));
    let kept = stored.clone();
    let (_, shell, again) = at_work_after(app, |fake| {
        row(&names, 0, fake);
        fake.layouts[0].1 = kept;
    });
    assert_eq!(shell.read_with(again, |s, _| tabs(&s.open.as_ref().unwrap().layout)), tabs(&stored));
}

/// Its tab has other panes: the pane is not the tab.
#[gpui::test]
fn a_pane_beside_others_does_not_pin(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    right_click(&format!("header {}", id(1)), cx);
    assert!(seen(cx, "cut Close the pane").is_some() && seen(cx, "cut Pin the tab").is_none());
    press(cx, "escape");
    right_click("whole tab 0", cx);
    assert!(seen(cx, "cut Pin the tab").is_some());
    assert!(in_the_list(&shell, cx));
}

/// In the words at the pointer, too.
#[gpui::test]
fn ac_1_carrying_pins_and_unpins(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests", "logs", "notes"], 2, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    let between = seen(cx, "whole tab 1").unwrap().origin + point(px(4.), px(20.));
    carry("whole tab 3", between, &mut fake, cx);
    assert!(seen(cx, "words Place 2 in the tab row · It will be pinned").is_some());
    let_go(between, &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(1, true), (4, true), (2, true), (3, false)]);
    assert_eq!(told(&shell, cx), ["notes was moved: Place 2 in the tab row. It is pinned now."]);

    let end = seen(cx, "whole tab 3").unwrap();
    let end = point(end.right() - px(6.), end.center().y);
    carry("whole tab 0", end, &mut fake, cx);
    assert!(seen(cx, "words Place 4 in the tab row · It will be unpinned").is_some());
    let_go(end, &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(4, true), (2, true), (3, false), (1, false)]);
    assert_eq!(told(&shell, cx)[0], "server was moved: Place 4 in the tab row. It is not pinned any more.");

    // Over the panes of another tab: "server" is in front.
    let pane = seen(cx, &format!("header {}", id(1))).unwrap();
    let below = pane.origin + point(pane.size.width / 2., px(620.));
    carry("whole tab 1", below, &mut fake, cx);
    assert!(seen(cx, "words Below the pane “server” · It will be unpinned").is_some());
    let_go(below, &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(4, true), (3, false), (1, false)]);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert_eq!(order(fake.layout(API)), [(4, true), (2, true), (3, false), (1, false)]);
}

/// The row in the list on the left stands for its tab.
#[gpui::test]
fn a_row_of_the_list_that_is_carried_says_what_becomes_of_the_pin(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with_row(&["server", "tests", "logs"], 2, cx);
    let to = seen(cx, &format!("row {}", id(2))).unwrap().origin + point(px(60.), px(3.));
    carry(&format!("row {}", id(3)), to, &mut fake, cx);
    assert!(seen(cx, "cut It will be pinned").is_some());
    let_go(to, &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(1, true), (3, true), (2, true)]);
}

#[gpui::test]
fn ac_7_undo_gives_back_the_place_and_the_pin(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests", "logs"], 1, cx);
    let before = fake.layout(API).tabs.clone();
    for n in [3, 1] {
        shell.update_in(cx, |s, window, cx| s.go_to(&id(n), window, cx));
        run(&shell, &mut fake, cx, Command::PinTab);
        assert_ne!(fake.layout(API).tabs, before);
        assert!(click(cx, "Undo"));
        fake.run(cx);
        assert_eq!(fake.layout(API).tabs, before);
        cx.simulate_input("x");
        assert_eq!(fake.typed(n), "x");
    }
}

/// With the keys and the menu it stays among its own.
#[gpui::test]
fn one_step_does_not_cross_the_line(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests", "logs", "notes"], 2, cx);
    for (n, side, can) in
        [(1, Side::Left, false), (1, Side::Right, true), (1, Side::Right, false), (3, Side::Left, false), (4, Side::Left, true)]
    {
        shell.update_in(cx, |s, window, cx| s.go_to(&id(n), window, cx));
        assert_eq!(shell.read_with(cx, |s, _| s.possible(Command::MoveTab(side))), can, "{n} {side:?}");
        run(&shell, &mut fake, cx, Command::MoveTab(side));
    }
    assert_eq!(order(fake.layout(API)), [(2, true), (1, true), (4, false), (3, false)]);
}

#[gpui::test]
fn ac_6_a_service_from_before_pins_offers_none(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        row(&["server", "tests", "logs"], 0, fake);
        fake.look.contract = 17;
    });
    assert!(!in_the_list(&shell, cx));
    for menu in ["whole tab 0".to_owned(), format!("header {}", id(1))] {
        right_click(&menu, cx);
        assert!(seen(cx, "cut Rename…").is_some());
        assert!(seen(cx, "cut Pin the tab").is_none(), "{menu}");
        press(cx, "escape");
    }
    run(&shell, &mut fake, cx, Command::PinTab);
    let end = seen(cx, "whole tab 2").unwrap();
    let end = point(end.right() - px(6.), end.center().y);
    carry("whole tab 0", end, &mut fake, cx);
    assert!(seen(cx, "words Place 3 in the tab row").is_some());
    let_go(end, &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(2, false), (3, false), (1, false)]);
}

// ---- its menu ----

/// Closing is seen there and cannot be chosen, with the reason below it.
#[gpui::test]
fn ac_3_in_its_menu_closing_cannot_be_chosen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    let before = tabs(fake.layout(API));
    let chosen = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| {
            let Some(Overlay::Menu { items, chosen, .. }) = &s.overlay else { panic!("no menu") };
            items[*chosen].clone()
        })
    };
    for (menu, words) in [("whole tab 0".to_owned(), "Close the tab"), (format!("header {}", id(1)), "Close the pane")] {
        right_click(&menu, cx);
        for words in [words, "Put in the background"] {
            let row = seen(cx, &format!("cut {words}")).unwrap_or_else(|| panic!("no {words}"));
            let why = seen(cx, "cut Unpin it first").expect("no reason");
            assert!(why.left() == row.left());
            cx.simulate_mouse_move(row.center(), None, Modifiers::default());
            cx.simulate_click(row.center(), Modifiers::default());
            fake.run(cx);
            assert!(!matches!(chosen(&shell, cx), MenuItem::ForTab(Command::CloseTab | Command::ToBackground, _)));
        }
        for _ in 0..30 {
            press(cx, "down");
        }
        let last = chosen(&shell, cx);
        assert!(shell.read_with(cx, |s, _| !s.is_off(&last)), "{last:?}");
        press(cx, "escape");
        assert_eq!((tabs(fake.layout(API)), told(&shell, cx).len()), (before.clone(), 0), "{menu}");
    }
    // One that is not pinned is closed from there.
    right_click("whole tab 1", cx);
    assert!(seen(cx, "cut Unpin it first").is_none());
    click_row("Close the tab", &mut fake, cx);
    assert_eq!(order(fake.layout(API)), [(1, true), (3, false)]);
}

// ---- how it looks ----

fn wide(tab: usize, cx: &mut VisualTestContext) -> (f32, f32) {
    let one = |what: &str, cx: &mut VisualTestContext| f32::from(seen(cx, &format!("{what} {tab}")).unwrap().size.width);
    (one("whole tab", cx), one("face", cx))
}

#[gpui::test]
fn ac_2_a_pinned_tab_is_small_and_a_line_ends_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["server", "tests", "logs"], 2, cx);
    assert_eq!((wide(0, cx), wide(1, cx)), ((61., 58.), (68., 58.)));
    assert!(wide(2, cx).0 >= 116.);
    let (line, last, next) =
        (seen(cx, "after the pinned").unwrap(), seen(cx, "face 1").unwrap(), seen(cx, "whole tab 2").unwrap());
    assert!(last.right() < line.left() && line.right() < next.left());
    // The mark for what is carried there is another one.
    carry("whole tab 0", next.origin + point(px(4.), px(20.)), &mut fake, cx);
    let mark = seen(cx, "drop mark").expect("no mark");
    assert!(mark.left() >= line.right(), "{mark:?} {line:?}");
    press(cx, "escape");
    // Neither a button to close it nor a name that goes by, and no line without others behind.
    for tab in [0, 1] {
        let at = seen(cx, &format!("whole tab {tab}")).unwrap().center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        assert!(seen(cx, &format!("close tab {tab}")).is_none() && seen(cx, &format!("goes by {tab}")).is_none());
    }
    let at = seen(cx, "whole tab 2").unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    assert!(seen(cx, "close tab 2").is_some());
    shell.update_in(cx, |s, window, cx| s.go_to(&id(3), window, cx));
    run(&shell, &mut fake, cx, Command::PinTab);
    assert!(seen(cx, "after the pinned").is_none());
}

/// The row is longer than its room: whichever tab is in front is in sight, the numbers are right, and
/// a press goes to the tab that is there.
#[gpui::test]
fn ac_2_a_long_row_with_both_widths(cx: &mut TestAppContext) {
    let names: Vec<String> = (1..=14).map(|n| format!("n{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut fake, shell, cx) = with_row(&names, 5, cx);
    cx.simulate_resize(size(px(1000.), px(700.)));
    for front in [13, 0, 6, 4, 10, 2] {
        shell.update_in(cx, |s, window, cx| s.go_to_tab(front, window, cx));
        fake.run(cx);
        let row = shell.read_with(cx, |s, _| s.tabs.bounds());
        let number =
            |side: &str, cx: &mut VisualTestContext| (1..15).find_map(|n| Some((n, seen(cx, &format!("hidden {side} {n}"))?)));
        let (left, right) = (number("left", cx), number("right", cx));
        let from = left.map_or(row.left(), |(_, b)| b.right());
        let to = right.map_or(row.right(), |(_, b)| b.left());
        let all: Vec<_> = (0..14).map(|i| seen(cx, &format!("face {i}")).unwrap()).collect();
        assert!(
            all[front].left() >= from - px(1.5) && all[front].right() <= to + px(1.5),
            "{front}: {:?} {from} {to}",
            all[front]
        );
        let hidden = |is: &dyn Fn(&Bounds<Pixels>) -> bool| all.iter().filter(|tab| is(tab)).count();
        assert_eq!(left.map_or(0, |(n, _)| n), hidden(&|tab| tab.left() < from - px(1.5)), "{front}");
        assert_eq!(right.map_or(0, |(n, _)| n), hidden(&|tab| tab.right() + px(3.) > to + px(1.5)), "{front}");
        let there = (0..14).filter(|i| all[*i].center().x > from && all[*i].center().x < to).collect::<Vec<_>>();
        for tab in [there[0], there[there.len() - 1]] {
            shell.update_in(cx, |s, window, cx| s.go_to_tab(front, window, cx));
            let at = seen(cx, &format!("whole tab {tab}")).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            assert_eq!(shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.active_tab), tab);
        }
    }
}

/// The signs differ in their form, and the one of a share stands beside them.
#[gpui::test]
fn ac_4_its_state_is_a_sign_in_its_corner(cx: &mut TestAppContext) {
    let names = ["asks", "works", "idle", "broke", "went", "plain"];
    let (mut fake, _, cx) = with_row(&names, 6, cx);
    fake.stage(&[(1, "waiting"), (2, "working"), (3, "idle")]);
    for (n, code) in [(3, 7), (4, 0)] {
        fake.look.sessions[n].state = SessionState::Exited;
        fake.look.sessions[n].exit_code = Some(code);
    }
    fake.look.shares = vec![shared_out(1, "asks")];
    fake.show(cx);
    for (tab, state) in [(0, "waits"), (1, "works"), (3, "failed"), (4, "finished")] {
        let sign = seen(cx, &format!("tab state {tab} {state}")).unwrap_or_else(|| panic!("{state}"));
        let face = seen(cx, &format!("face {tab}")).unwrap();
        assert!(sign.right() <= face.right() && sign.bottom() <= face.bottom() && sign.top() > face.center().y - px(4.));
    }
    let any = |tab: usize, cx: &mut VisualTestContext| {
        ["waits", "works", "done", "failed", "finished", "ended"]
            .iter()
            .any(|s| seen(cx, &format!("tab state {tab} {s}")).is_some())
    };
    assert!(!any(2, cx) && !any(5, cx), "nothing new has no sign");
    let (eye, state) = (seen(cx, "tab eye 0 open").expect("no eye"), seen(cx, "tab state 0 waits").unwrap());
    assert!(!eye.intersects(&state));
    // That somebody watches there is seen in a small tab too, and its filled field stays inside it.
    let watching = RemoteWatching {
        grant_id: "grt_1".into(),
        login: "elif".into(),
        session_id: id(1),
        alias: "asks".into(),
        types: false,
        since_ms: 1,
        expires_at: "2027-01-01T10:15:00Z".into(),
    };
    fake.look.remote = Some(RemoteStatus { watching: vec![watching], ..RemoteStatus::default() });
    fake.show(cx);
    let (eye, face) = (seen(cx, "tab eye 0 watched").expect("no eye"), seen(cx, "face 0").unwrap());
    let field = eye.dilate(px(2.));
    assert!(!field.intersects(&state), "{field:?} {state:?}");
    assert!(field.left() >= face.left() && field.right() <= face.right() && field.top() >= face.top(), "{field:?} {face:?}");
    // An agent that was at work and has finished, in a tab that nobody looks at.
    fake.stage(&[(1, "waiting"), (2, "idle"), (3, "idle")]);
    fake.show(cx);
    assert!(seen(cx, "tab state 1 done").is_some());
}

/// What each tab is called by a screen reader, in the order of the row.
fn spoken(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
    let mut all: Vec<String> =
        nodes.filter(|aria| aria["role"] == "Tab").map(|aria| aria["label"].as_str().unwrap().to_owned()).collect();
    all.sort();
    all
}

#[gpui::test]
fn ac_5_two_with_the_same_program_are_told_apart(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_row(&["api", "web", "worker"], 3, cx);
    fake.stage(&[(1, "waiting"), (2, "idle"), (3, "idle")]);
    fake.look.shares = vec![shared_out(1, "api")];
    fake.show(cx);
    for letters in ["letters 0 ap", "letters 1 we", "letters 2 wo"] {
        assert!(seen(cx, letters).is_some(), "{letters}");
    }
    assert_eq!(spoken(&shell, cx), ["api, waiting for you, pinned, shared", "web, pinned", "worker, pinned"]);
    // Two with the same name: their places tell them apart.
    let one = |tab: usize, fake: &mut Fake| fake.layouts[0].1.tabs[tab].title = Some("api".into());
    one(1, &mut fake);
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
    assert_eq!(spoken(&shell, cx)[1], "api, Place 2 in the tab row, pinned");
}

/// The small tab has no room for a field.
#[gpui::test]
fn a_new_name_for_a_pinned_tab_is_written_in_a_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    let at = seen(cx, "whole tab 0").unwrap().center();
    for click_count in [1, 2] {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        cx.simulate_event(MouseDownEvent { button, position: at, modifiers, click_count, first_mouse: false });
        cx.simulate_event(MouseUpEvent { button, position: at, modifiers, click_count });
    }
    assert!(seen(cx, "rename here").is_none());
    assert!(shell.read_with(cx, |s, _| matches!(&s.overlay, Some(Overlay::Dialog(_)))));
    cx.simulate_input("api");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs[0].title.as_deref(), Some("api"));
    assert!(seen(cx, "letters 0 ap").is_some());
}

/// The row that ends a sharing stands where it does in every menu, and works for a pinned tab too.
#[gpui::test]
fn the_menu_of_a_pinned_tab_that_is_shared_has_both_rows(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = one_pinned(cx);
    fake.look.shares = vec![shared_out(1, "server")];
    fake.show(cx);
    right_click("whole tab 0", cx);
    let items = shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { items, .. }) => items.clone(),
        _ => panic!("no menu"),
    });
    assert!(matches!(items[..2], [MenuItem::ForTab(Command::RenameTab, _), MenuItem::EndSharing { .. }]), "{items:?}");
    let pin = items.iter().position(|item| matches!(item, MenuItem::ForTab(Command::PinTab, _))).expect("no pin");
    assert!(matches!(items[pin + 1..], [MenuItem::ForTab(Command::ToBackground, _), MenuItem::ForTab(Command::CloseTab, _)]));
    press(cx, "escape");
    right_click(&format!("header {}", id(1)), cx);
    assert!(seen(cx, "cut Unpin the tab").is_some());
    let share = seen(cx, "cut Share…").expect("no row to share").top();
    let ends = seen(cx, "cut End sharing").expect("no row that ends it").top();
    assert!(ends > share && ends < seen(cx, "cut Unpin the tab").unwrap().top());
}

/// A terminal can stand at the top of the list and in a pinned tab: the two rows that take a pin
/// away do not read the same.
#[gpui::test]
fn the_two_pins_have_different_words(cx: &mut TestAppContext) {
    for (lang, of_the_list, of_the_tab) in
        [(Lang::En, "Unpin", "Unpin the tab"), (Lang::Tr, "Sabitlemeyi kaldır", "Sekmenin sabitlemesini kaldır")]
    {
        let settings = Settings { language: Some(lang), pinned: vec![id(1)], ..Settings::default() };
        let (_, _, cx) = at_work_with(settings, cx, |fake| row(&["server", "tests"], 1, fake));
        right_click(&format!("header {}", id(1)), cx);
        for words in [of_the_list, of_the_tab] {
            assert!(seen(cx, &format!("cut {words}")).is_some(), "no {words}");
        }
    }
}
