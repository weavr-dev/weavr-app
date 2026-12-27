//! Panes and tabs that go to another place, from the menus, the list of commands and with the
//! mouse, and back again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::ui::closing::TAKE_BACK;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::palette::Act;
use weavr_app::ui::shell::{Shell, TITLE_HEIGHT};
use weavr_app_model::drop_place::{LEAST_PANE, Place};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::panes;
use weavr_client::Request;
use weavr_types::{Layout, Panes, Rect, SessionId, SplitDir};

const LEFT: Command = Command::MovePane(Side::Left);
const RIGHT: Command = Command::MovePane(Side::Right);
const UP: Command = Command::MovePane(Side::Up);
const DOWN: Command = Command::MovePane(Side::Down);

/// api and, at its right, tests above logs in the first tab; notes in the second.
fn four(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let (_, tests) = panes::tab_of(layout, &id(2)).unwrap();
        let below = layout.split(tests, SplitDir::Stacked).unwrap();
        layout.assign(below, SessionId::parse(&id(4)).unwrap());
        layout.tabs[0].focus = panes::tab_of(layout, &id(1)).unwrap().1;
        let other = layout.new_tab("2");
        layout.assign(other, SessionId::parse(&id(5)).unwrap());
        layout.active_tab = 0;
        fake.look.sessions.extend([session(4, "logs", API), session(5, "notes", API)]);
    })
}

fn tabs(layout: &Layout) -> Vec<Vec<String>> {
    layout.tabs.iter().map(panes::terminals_in).collect()
}

fn shown(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Layout {
    shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.clone())
}

/// The room of a terminal on the screen.
fn room(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Rect {
    shell.update_in(cx, |s, window, _| {
        let pane = panes::tab_of(&s.open.as_ref().unwrap().layout, &id(n)).unwrap().1;
        s.places(window).into_iter().find(|(p, _)| *p == pane).expect("it is on the screen").1
    })
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

fn run(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, command: Command) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    fake.run(cx);
}

/// A command that moves something: afterwards the panes stand otherwise.
fn moves(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, command: Command) {
    let before = fake.layout(API).clone();
    run(shell, fake, cx, command);
    assert!(!panes::stand_alike(&before, fake.layout(API)), "{command:?} moved nothing");
}

fn go_to(n: u8, shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.go_to(&id(n), window, cx));
    fake.run(cx);
}

fn possible(shell: &Entity<Shell>, cx: &mut VisualTestContext, command: Command) -> bool {
    shell.read_with(cx, |s, _| s.possible(command))
}

fn saves(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::SaveLayout { .. }))
}

fn right_click(cx: &mut VisualTestContext, what: &str) {
    cx.run_until_parked();
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
}

fn click_row(cx: &mut VisualTestContext, words: &str) {
    cx.run_until_parked();
    let at = cx.debug_bounds(format!("cut {words}").leak()).unwrap_or_else(|| panic!("no row {words}")).center();
    cx.simulate_click(at, Modifiers::default());
}

/// The moves in the menu of a terminal's header.
fn offered(n: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Command> {
    right_click(cx, &format!("header {}", id(n)));
    let moves = shell.read_with(cx, |s, _| {
        let Some(Overlay::Menu { items, .. }) = &s.overlay else { panic!("no menu") };
        let one = |item: &MenuItem| match item {
            MenuItem::For(command @ (Command::CarryPane | Command::OwnTab | Command::MovePane(_)), of) if *of == id(n) => {
                Some(*command)
            }
            _ => None,
        };
        items.iter().filter_map(one).collect()
    });
    press(cx, "escape");
    moves
}

/// Another window has changed the tabs, and this one takes them over.
fn stored_elsewhere(shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext, layout: Layout) {
    fake.layouts[0].1 = layout;
    fake.revision += 1;
    shell.update_in(cx, |s, window, cx| s.look_at_layout(window, cx));
    fake.run(cx);
}

/// Longer than the time in which the line offers it.
fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(TAKE_BACK);
    fake.run(cx);
}

fn same(a: &Layout, b: &Layout) -> bool {
    a.tabs == b.tabs && a.active_tab == b.active_tab
}

// ---- the menus and the list of commands ----

#[gpui::test]
fn ac_9_the_menu_puts_a_pane_beside_the_next_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    right_click(cx, &format!("header {}", id(1)));
    click_row(cx, "Move to the right");
    fake.run(cx);
    assert_eq!(tabs(fake.layout(API)), [[id(2), id(1)]]);
    assert!(room(2, &shell, cx).x < room(1, &shell, cx).x);
    assert_eq!(told(&shell, cx), ["api was moved: Right of the pane “tests”."]);
    cx.simulate_input("x");
    assert_eq!((fake.typed(1).as_str(), fake.typed(2).as_str()), ("x", ""), "the moved one has the keyboard");
}

/// Every row, from the menu of a pane that is not in front.
#[gpui::test]
fn ac_9_every_row_of_the_menu_does_its_move(cx: &mut TestAppContext) {
    let rows = [
        ("Give it a tab of its own", vec![vec![id(1), id(2)], vec![id(4)], vec![id(5)]], "A tab of its own, at place 2"),
        ("Move to the left", vec![vec![id(4), id(1), id(2)], vec![id(5)]], "Left of the pane “api”"),
        ("Move to the right", vec![vec![id(1), id(2), id(4)], vec![id(5)]], "Right of all panes"),
        ("Move up", vec![vec![id(1), id(4), id(2)], vec![id(5)]], "Above the pane “tests”"),
        ("Move down", vec![vec![id(1), id(2), id(4)], vec![id(5)]], "Below all panes"),
    ];
    for (row, after, place) in rows {
        let (mut fake, shell, cx) = four(cx);
        right_click(cx, &format!("header {}", id(4)));
        click_row(cx, row);
        fake.run(cx);
        assert_eq!(tabs(fake.layout(API)), after, "{row}");
        assert_eq!(told(&shell, cx), [format!("logs was moved: {place}.")]);
        assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(4)), "{row}: it is in front");
        cx.simulate_input("x");
        assert_eq!(fake.typed(4), "x", "{row}");
    }
}

/// The same moves by the list, for the terminal over which it was opened.
#[gpui::test]
fn ac_9_the_list_of_commands_has_every_move(cx: &mut TestAppContext) {
    let words = [
        ("tab of its own", Command::OwnTab),
        ("move the pane to the left", LEFT),
        ("move the pane to the right", RIGHT),
        ("move the pane up", UP),
        ("move the pane down", DOWN),
    ];
    for (typed, command) in words {
        let (mut fake, shell, cx) = four(cx);
        go_to(4, &shell, &mut fake, cx);
        let before = fake.layout(API).clone();
        shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
        cx.simulate_input(typed);
        let first = shell.read_with(cx, |s, cx| s.palette_items(typed, cx).first().map(|item| item.act.clone()));
        assert_eq!(first, Some(Act::Run(command)));
        press(cx, "enter");
        fake.run(cx);
        assert!(!panes::stand_alike(&before, fake.layout(API)), "{typed}");
        assert_eq!(told(&shell, cx).len(), 1);
        run(&shell, &mut fake, cx, Command::TakeBack);
        assert!(same(&before, fake.layout(API)), "{typed}");
    }
}

/// The rows of a tab are those of before; from both places they say what they did and go back.
#[gpui::test]
fn ac_9_a_tab_moves_in_the_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    let after = [vec![id(5)], vec![id(1), id(2), id(4)]];
    right_click(cx, "tab 1");
    click_row(cx, "Move to the left");
    fake.run(cx);
    assert_eq!(tabs(fake.layout(API)), after);
    assert_eq!(told(&shell, cx), ["notes was moved: Place 1 in the tab row."]);
    // The right button had brought it to the front, and there it stays.
    assert_eq!(fake.layout(API).active_tab, 0);
    assert!(click(cx, "Undo"));
    fake.run(cx);
    assert!(fake.layout(API).tabs == before.tabs && fake.layout(API).active_tab == 1);
    go_to(1, &shell, &mut fake, cx);
    run(&shell, &mut fake, cx, Command::MoveTab(Side::Right));
    assert_eq!(tabs(fake.layout(API)), after);
    assert_eq!(told(&shell, cx), ["api was moved: Place 2 in the tab row."]);
    assert_eq!(fake.layout(API).active_tab, 1, "the one in front goes with it");
}

/// What would change nothing is not there, and neither what has no room.
#[gpui::test]
fn ac_9_a_move_that_does_nothing_is_not_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    // api is at the left of all others.
    assert_eq!(offered(1, &shell, cx), [Command::CarryPane, Command::OwnTab, RIGHT, UP, DOWN]);
    assert_eq!(offered(4, &shell, cx), [Command::CarryPane, Command::OwnTab, LEFT, RIGHT, UP, DOWN]);
    for command in [Command::OwnTab, LEFT, RIGHT, UP, DOWN] {
        assert_eq!(possible(&shell, cx, command), command != LEFT, "{command:?}");
    }
    // Alone in its tab there is nothing beside it, but it can be carried into the other one.
    go_to(5, &shell, &mut fake, cx);
    assert_eq!(offered(5, &shell, cx), [Command::CarryPane]);
    for command in [Command::OwnTab, LEFT, RIGHT, UP, DOWN] {
        assert!(!possible(&shell, cx, command), "{command:?}");
        let before = saves(&fake);
        run(&shell, &mut fake, cx, command);
        assert_eq!(saves(&fake), before);
    }
}

#[gpui::test]
fn ac_9_a_move_without_room_is_not_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    assert_eq!(offered(1, &shell, cx), [Command::CarryPane, Command::OwnTab, RIGHT, UP, DOWN]);
    // One below the other, both would be lower than the least size.
    let rest = cx.update(|window, _| window.viewport_size().height) - gpui::px(f32::from(room(1, &shell, cx).height));
    let low = rest + gpui::px(2. * LEAST_PANE.1 - 4.);
    let width = cx.update(|window, _| window.viewport_size().width);
    cx.simulate_resize(gpui::size(width, low));
    fake.run(cx);
    assert_eq!(offered(1, &shell, cx), [Command::CarryPane, Command::OwnTab, RIGHT]);
    assert!(!possible(&shell, cx, DOWN) && possible(&shell, cx, RIGHT));
}

/// The window became smaller while the menu was open: it is worked out anew, and said.
#[gpui::test]
fn a_move_that_lost_its_room_is_said_and_changes_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let (before, saved) = (shown(&shell, cx), saves(&fake));
    let width = cx.update(|window, _| window.viewport_size().width);
    cx.simulate_resize(gpui::size(width, gpui::px(190.)));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.run_for(DOWN, &id(1), window, cx));
    fake.run(cx);
    assert_eq!(told(&shell, cx), ["Not enough room here"]);
    assert_eq!((shown(&shell, cx), saves(&fake)), (before, saved));
}

/// Shown alone, it goes only into the row (`D-7`).
#[gpui::test]
fn a_pane_that_is_shown_alone_gets_only_a_tab_of_its_own(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    run(&shell, &mut fake, cx, Command::Alone);
    assert_eq!(offered(1, &shell, cx), [Command::CarryPane, Command::OwnTab]);
    run(&shell, &mut fake, cx, Command::OwnTab);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4)], vec![id(1)], vec![id(5)]]);
    assert_eq!(shell.read_with(cx, |s, _| s.alone), None);
}

/// What ended is still to be read: its pane moves like the others. So does one without a terminal.
#[gpui::test]
fn panes_without_a_running_program_move_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.look.sessions.retain(|s| s.id != id(2));
    end(&fake, 2, weavr_app::link::End::Exited(Some(0)));
    fake.show(cx);
    assert_eq!(offered(2, &shell, cx), [Command::CarryPane, Command::OwnTab, LEFT, UP, DOWN]);
    right_click(cx, &format!("header {}", id(2)));
    click_row(cx, "Move to the left");
    fake.run(cx);
    assert_eq!(tabs(fake.layout(API)), [[id(2), id(1)]]);

    let (mut fake, shell, cx) = at_work_after(&mut cx.cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let pane = layout.tabs[0].focus;
        let empty = layout.split(pane, SplitDir::Stacked).unwrap();
        layout.tabs[0].focus = empty;
    });
    let empty = shown(&shell, cx).tabs[0].focus;
    run(&shell, &mut fake, cx, Command::OwnTab);
    let after = fake.layout(API);
    assert_eq!((after.tabs.len(), after.active_tab, after.tabs[1].focus), (2, 1, empty));
    assert_eq!(told(&shell, cx), ["Empty pane was moved: A tab of its own, at place 2."]);
}

// ---- what reaches the service ----

/// Counted: one layout, and one size for each terminal whose room is another one.
#[gpui::test]
fn ac_3_a_move_is_saved_once_and_sizes_go_out_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    // The other tab was looked at, so that its terminal is attached too.
    go_to(5, &shell, &mut fake, cx);
    go_to(1, &shell, &mut fake, cx);
    for command in [DOWN, UP, LEFT, Command::OwnTab] {
        let before: Vec<_> = [1, 2, 4, 5].map(|n| (fake.sizes_of(n).len(), fake.sizes_of(n).last().copied())).into();
        let saved = saves(&fake);
        moves(&shell, &mut fake, cx, command);
        assert_eq!(saves(&fake), saved + 1, "{command:?}");
        for (n, (count, last)) in [1, 2, 4, 5].into_iter().zip(before) {
            let sizes = fake.sizes_of(n);
            let more = &sizes[count..];
            assert!(more.len() <= 1 && more.iter().all(|size| Some(*size) != last), "{command:?}, {n}: {last:?}, {more:?}");
            assert!(n != 5 || more.is_empty(), "it is in another tab");
        }
    }
}

#[gpui::test]
fn ac_13_what_was_moved_is_so_after_the_app_was_started_again(cx: &mut TestAppContext) {
    let (mut fake, shell, first) = four(cx);
    moves(&shell, &mut fake, first, DOWN);
    moves(&shell, &mut fake, first, LEFT);
    let (stored, rooms) = (fake.layout(API).clone(), [1, 2, 4].map(|n| room(n, &shell, first)));
    let kept = stored.clone();
    let (_, shell, again) = at_work_after(cx, |fake| {
        fake.look.sessions.extend([session(4, "logs", API), session(5, "notes", API)]);
        fake.layouts[0].1 = kept;
    });
    assert_eq!(shown(&shell, again), stored);
    assert_eq!([1, 2, 4].map(|n| room(n, &shell, again)), rooms);
}

// ---- taking it back ----

/// Sizes that somebody chose are there again, and the tab that was in front.
#[gpui::test]
fn ac_11_the_line_takes_a_move_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    run(&shell, &mut fake, cx, Command::Grow(Side::Right));
    let (before, was) = (fake.layout(API).clone(), room(1, &shell, cx));
    right_click(cx, &format!("header {}", id(4)));
    click_row(cx, "Give it a tab of its own");
    fake.run(cx);
    assert_eq!(fake.layout(API).active_tab, 1);
    let saved = saves(&fake);
    assert!(click(cx, "Undo"));
    fake.run(cx);
    assert_eq!(saves(&fake), saved + 1);
    let after = fake.layout(API);
    assert!(panes::stand_alike(after, &before) && after.active_tab == 0);
    assert_eq!(room(1, &shell, cx), was);
    assert!(told(&shell, cx).is_empty() && !possible(&shell, cx, Command::TakeBack));
}

/// At 8 seconds the line goes. The command still does it.
#[gpui::test]
fn ac_11_after_eight_seconds_the_command_takes_it_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    moves(&shell, &mut fake, cx, RIGHT);
    cx.executor().advance_clock(TAKE_BACK - std::time::Duration::from_millis(1));
    fake.run(cx);
    assert!(cx.debug_bounds("button Undo").is_some());
    cx.executor().advance_clock(std::time::Duration::from_millis(1));
    fake.run(cx);
    assert!(told(&shell, cx).is_empty());
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert!(same(&before, fake.layout(API)));
}

/// Another tab or pane in front is no change of the panes.
#[gpui::test]
fn ac_11_going_elsewhere_does_not_end_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    moves(&shell, &mut fake, cx, RIGHT);
    go_to(5, &shell, &mut fake, cx);
    go_to(2, &shell, &mut fake, cx);
    let mut theirs = fake.layout(API).clone();
    theirs.active_tab = 1;
    stored_elsewhere(&shell, &mut fake, cx, theirs);
    assert!(click(cx, "Undo"));
    fake.run(cx);
    assert!(same(&before, fake.layout(API)));
}

/// Whatever was opened, closed, moved or made larger since stays as it is.
#[gpui::test]
fn ac_11_after_another_change_nothing_is_taken_back(cx: &mut TestAppContext) {
    type Change = fn(&Entity<Shell>, &mut Fake, &mut VisualTestContext);
    let changes: [(&str, Change); 4] = [
        ("a pane was opened", |shell, fake, cx| run(shell, fake, cx, Command::SplitBelow)),
        ("a pane was closed for good", |shell, fake, cx| {
            run(shell, fake, cx, Command::ClosePane);
            later(fake, cx);
        }),
        ("the layout was changed elsewhere", |shell, fake, cx| {
            let mut theirs = fake.layout(API).clone();
            theirs.new_tab("theirs");
            stored_elsewhere(shell, fake, cx, theirs);
        }),
        ("a pane was made larger", |shell, fake, cx| run(shell, fake, cx, Command::Grow(Side::Right))),
    ];
    for (what, change) in changes {
        let (mut fake, shell, cx) = four(cx);
        moves(&shell, &mut fake, cx, RIGHT);
        change(&shell, &mut fake, cx);
        assert!(cx.debug_bounds("button Undo").is_none(), "{what}");
        assert!(!possible(&shell, cx, Command::TakeBack), "{what}");
        let (now, saved) = (shown(&shell, cx), saves(&fake));
        run(&shell, &mut fake, cx, Command::TakeBack);
        assert_eq!((shown(&shell, cx), saves(&fake)), (now, saved), "{what}");
    }
}

/// Opened and closed again, the panes stand as before. It is over all the same.
#[gpui::test]
fn ac_11_a_change_that_is_gone_again_was_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    moves(&shell, &mut fake, cx, RIGHT);
    let moved = fake.layout(API).clone();
    let mut theirs = moved.clone();
    theirs.new_tab("theirs");
    stored_elsewhere(&shell, &mut fake, cx, theirs);
    stored_elsewhere(&shell, &mut fake, cx, moved);
    assert!(!possible(&shell, cx, Command::TakeBack));
}

/// Only the last move goes back: the one before it was moved since.
#[gpui::test]
fn ac_11_the_second_move_takes_the_place_of_the_first(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    moves(&shell, &mut fake, cx, RIGHT);
    let between = fake.layout(API).clone();
    moves(&shell, &mut fake, cx, DOWN);
    assert_eq!(told(&shell, cx).len(), 1, "one line, for the last");
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert!(same(&between, fake.layout(API)));
    assert!(!possible(&shell, cx, Command::TakeBack));
}

/// The closing after a move is taken back, and the move is not: a pane was closed since. The
/// second time nothing happens, and so again.
#[gpui::test]
fn ac_11_a_move_and_then_a_closing_twice(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    for round in 0..2 {
        moves(&shell, &mut fake, cx, RIGHT);
        let moved = fake.layout(API).clone();
        run(&shell, &mut fake, cx, Command::ClosePane);
        assert_eq!(told(&shell, cx), ["api was closed."], "round {round}: the move is not offered any more");
        run(&shell, &mut fake, cx, Command::TakeBack);
        assert!(same(&moved, fake.layout(API)), "round {round}");
        assert!(!possible(&shell, cx, Command::TakeBack), "round {round}");
        let saved = saves(&fake);
        run(&shell, &mut fake, cx, Command::TakeBack);
        assert!(same(&moved, fake.layout(API)) && saves(&fake) == saved, "round {round}");
        stored_elsewhere(&shell, &mut fake, cx, before.clone());
    }
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
}

/// Another window still shows what was closed here after a move, so all stands as moved. It is
/// the closing that is taken back, and its program does not end.
#[gpui::test]
fn ac_11_only_the_closing_goes_back_when_the_panes_came_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    moves(&shell, &mut fake, cx, RIGHT);
    let moved = fake.layout(API).clone();
    run(&shell, &mut fake, cx, Command::ClosePane);
    stored_elsewhere(&shell, &mut fake, cx, moved.clone());
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert!(panes::stand_alike(&moved, fake.layout(API)));
    later(&mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Terminate { .. })), 0);
    assert!(!possible(&shell, cx, Command::TakeBack));
}

/// The other way round.
#[gpui::test]
fn ac_11_a_closing_and_then_a_move(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    go_to(4, &shell, &mut fake, cx);
    run(&shell, &mut fake, cx, Command::ClosePane);
    let closed = fake.layout(API).clone();
    go_to(1, &shell, &mut fake, cx);
    moves(&shell, &mut fake, cx, RIGHT);
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert!(panes::stand_alike(&closed, fake.layout(API)));
    run(&shell, &mut fake, cx, Command::TakeBack);
    assert!(panes::stand_alike(&before, fake.layout(API)));
    assert_eq!(tabs(&before), tabs(fake.layout(API)));
}

/// A terminal that was started again in its pane, and a new name of the tab, are of now.
#[gpui::test]
fn what_changed_in_the_panes_stays_when_a_move_is_taken_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = four(cx);
    let before = fake.layout(API).clone();
    moves(&shell, &mut fake, cx, RIGHT);
    let mut theirs = fake.layout(API).clone();
    let (tab, pane) = panes::tab_of(&theirs, &id(2)).unwrap();
    fake.look.sessions.retain(|s| s.id != id(2));
    fake.look.sessions.push(session(6, "tests", API));
    theirs.assign(pane, SessionId::parse(&id(6)).unwrap());
    theirs.tabs[tab].title = Some("checks".into());
    stored_elsewhere(&shell, &mut fake, cx, theirs);
    run(&shell, &mut fake, cx, Command::TakeBack);
    let after = fake.layout(API);
    assert!(panes::stand_alike(&before, after));
    assert_eq!(tabs(after), [vec![id(1), id(6), id(4)], vec![id(5)]]);
    assert_eq!(after.tabs[0].title.as_deref(), Some("checks"));
}

/// Of another workspace nothing is taken back, also when its panes have the same numbers.
#[gpui::test]
fn another_workspace_ends_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    moves(&shell, &mut fake, cx, RIGHT);
    go_to(3, &shell, &mut fake, cx);
    assert!(!possible(&shell, cx, Command::TakeBack) && cx.debug_bounds("button Undo").is_none());
    go_to(1, &shell, &mut fake, cx);
    assert!(!possible(&shell, cx, Command::TakeBack));
}

// ---- with the mouse ----

/// What the pointer goes to.
#[derive(Debug, Clone, Copy)]
enum At {
    /// A part of the way through a pane, from its left and from its top.
    Pane(u8, f32, f32),
    /// So many pixels inside the edge of all panes, in the middle of it.
    Edge(Side, f32),
    /// Before the middle of a tab, or behind it.
    Tab(usize, f32),
    /// The header of a pane.
    Header(u8),
    List(u8),
}

/// As `four`, in a window that will not change by itself.
fn wide(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = four(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.run(cx);
    (fake, shell, cx)
}

fn seen(cx: &mut VisualTestContext, what: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak())
}

fn corner(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Point<Pixels> {
    shell.update_in(cx, |s, window, _| point(px(s.side_width(window)), px(TITLE_HEIGHT + s.band_height(window))))
}

fn in_window(room: Rect, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    weavr_app::ui::shell::at(room) + corner(shell, cx)
}

fn point_of(at: At, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Point<Pixels> {
    match at {
        At::Pane(n, x, y) => {
            let room = room(n, shell, cx);
            let room = in_window(room, shell, cx);
            room.origin + point(room.size.width * x, room.size.height * y)
        }
        At::Edge(side, inside) => {
            let area = shell.update_in(cx, |s, window, _| s.panes_area(window));
            let area = in_window(area, shell, cx);
            let middle = area.center() + point(px(3.), px(3.));
            match side {
                Side::Left => point(area.left() + px(inside), middle.y),
                Side::Right => point(area.right() - px(inside), middle.y),
                Side::Up => point(middle.x, area.top() + px(inside)),
                Side::Down => point(middle.x, area.bottom() - px(inside)),
            }
        }
        At::Tab(i, beside) => seen(cx, &format!("tab {i}")).unwrap().center() + point(px(beside), px(0.)),
        At::Header(n) => {
            let header = seen(cx, &format!("header {}", id(n))).unwrap();
            header.origin + point(px(60.), header.size.height / 2.)
        }
        At::List(n) => seen(cx, &format!("row {}", id(n))).unwrap().center(),
    }
}

fn press_on(from: At, shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext) -> Point<Pixels> {
    let at = point_of(from, shell, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
    at
}

fn pull(at: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

fn pull_to(to: At, shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext) -> Point<Pixels> {
    let at = point_of(to, shell, cx);
    pull(at, fake, cx);
    at
}

fn let_go(at: Point<Pixels>, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    fake.run(cx);
}

/// Layouts that were saved, terminals that were attached, and all sizes of all terminals.
fn sent(fake: &Fake) -> (usize, usize, [usize; 5]) {
    (saves(fake), fake.attached.len(), [1, 2, 3, 4, 5].map(|n| fake.sizes_of(n).len()))
}

/// What is said at the pointer about the place.
fn says(cx: &mut VisualTestContext, words: &str) -> bool {
    seen(cx, "carried").is_some() && seen(cx, &format!("words {words}")).is_some()
}

/// From taking hold to letting go, whatever else happens in the window.
#[gpui::test]
fn ac_2_no_size_and_no_layout_is_sent_while_a_pane_is_carried(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    let (before, layout) = (sent(&fake), shown(&shell, cx));
    for to in [At::Pane(1, 0.5, 0.5), At::Pane(2, 0.9, 0.5), At::Edge(Side::Down, 5.), At::Tab(1, 30.), At::List(3)] {
        pull_to(to, &shell, &mut fake, cx);
        assert!(seen(cx, "carried").is_some(), "{to:?}");
        cx.simulate_input("x");
        assert_eq!((fake.typed(1).as_str(), sent(&fake)), ("x", before), "{to:?}");
    }
    // A line comes above the terminals, and the window gets another size.
    let top = room(2, &shell, cx).height;
    shell.update(cx, |s, cx| {
        s.start_again = Some(std::rc::Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    fake.run(cx);
    assert!(room(2, &shell, cx).height < top, "the line is there");
    cx.simulate_resize(size(px(1300.), px(760.)));
    fake.run(cx);
    assert_eq!((sent(&fake), &shown(&shell, cx)), (before, &layout));
    let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(1), id(4)], vec![id(5)]]);
    let (saved, attached, sizes) = sent(&fake);
    assert_eq!((saved, attached), (before.0 + 1, before.1));
    assert_eq!(sizes, [before.2[0] + 1, before.2[1] + 1, before.2[2], before.2[3] + 1, before.2[4]]);
}

/// Each kind of place, for a pane and for a tab: the painted room is the one that it gets.
#[gpui::test]
fn ac_1_what_is_painted_is_what_is_saved(cx: &mut TestAppContext) {
    let two = |a: &[u8], b: &[u8]| vec![a.iter().map(|n| id(*n)).collect::<Vec<_>>(), b.iter().map(|n| id(*n)).collect()];
    let one = |a: &[u8]| vec![a.iter().map(|n| id(*n)).collect::<Vec<_>>()];
    let (pane, tab) = (At::Header(1), At::Tab(1, 0.));
    let ways = [
        (pane, At::Pane(2, 0.1, 0.5), two(&[1, 2, 4], &[5]), "Left of the pane “tests”"),
        (pane, At::Pane(2, 0.9, 0.5), two(&[2, 1, 4], &[5]), "Right of the pane “tests”"),
        (pane, At::Pane(4, 0.5, 0.2), two(&[2, 1, 4], &[5]), "Above the pane “logs”"),
        (pane, At::Pane(4, 0.5, 0.8), two(&[2, 4, 1], &[5]), "Below the pane “logs”"),
        (pane, At::Edge(Side::Right, 5.), two(&[2, 4, 1], &[5]), "Right of all panes"),
        (pane, At::Edge(Side::Up, 5.), two(&[1, 2, 4], &[5]), "Above all panes"),
        (pane, At::Edge(Side::Down, 5.), two(&[2, 4, 1], &[5]), "Below all panes"),
        (At::Header(4), At::Edge(Side::Left, 5.), two(&[4, 1, 2], &[5]), "Left of all panes"),
        (tab, At::Pane(1, 0.1, 0.5), one(&[5, 1, 2, 4]), "Left of the pane “api”"),
        (tab, At::Pane(1, 0.5, 0.9), one(&[1, 5, 2, 4]), "Below the pane “api”"),
        (tab, At::Edge(Side::Right, 5.), one(&[1, 2, 4, 5]), "Right of all panes"),
    ];
    for (from, to, after, words) in ways {
        let (mut fake, shell, cx) = wide(cx);
        press_on(from, &shell, &mut fake, cx);
        let at = pull_to(to, &shell, &mut fake, cx);
        assert!(says(cx, words), "{from:?} to {to:?}: {words}");
        let painted = seen(cx, "landing").unwrap_or_else(|| panic!("{to:?}"));
        assert!(seen(cx, "drop mark").is_none());
        let before = sent(&fake);
        let_go(at, &mut fake, cx);
        assert_eq!(tabs(fake.layout(API)), after, "{from:?} to {to:?}");
        // `AC-3`: once each.
        let now = sent(&fake);
        assert_eq!(now.0, before.0 + 1);
        assert!(now.2.iter().zip(before.2).all(|(now, before)| *now <= before + 1), "{before:?}, {now:?}");
        assert_eq!(told(&shell, cx).len(), 1);
        let moved = match from {
            At::Header(n) => n,
            _ => 5,
        };
        let now = room(moved, &shell, cx);
        assert_eq!(in_window(now, &shell, cx), painted, "{from:?} to {to:?}");
        assert!(seen(cx, "landing").is_none() && seen(cx, "carried").is_none());
        cx.simulate_input("x");
        assert_eq!(fake.typed(moved), "x", "the moved one has the keyboard");
    }
}

/// A tab with several panes goes as it is, and all of its room is painted.
#[gpui::test]
fn ac_1_a_tab_with_several_panes_goes_as_it_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    go_to(5, &shell, &mut fake, cx);
    press_on(At::Tab(0, 0.), &shell, &mut fake, cx);
    let at = pull_to(At::Pane(5, 0.9, 0.5), &shell, &mut fake, cx);
    let painted = seen(cx, "landing").unwrap();
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [[id(5), id(1), id(2), id(4)]]);
    let rooms = [1, 2, 4].map(|n| room(n, &shell, cx));
    let rooms = rooms.map(|room| in_window(room, &shell, cx));
    assert_eq!(rooms[0].union(&rooms[1]).union(&rooms[2]), painted);
}

/// The row takes a pane as a tab of its own, and a tab at another place.
#[gpui::test]
fn ac_1_a_pane_becomes_a_tab_where_the_line_is(cx: &mut TestAppContext) {
    let gaps = [
        (At::Tab(0, -20.), vec![vec![id(1)], vec![id(2), id(4)], vec![id(5)]], 0),
        (At::Tab(1, -20.), vec![vec![id(2), id(4)], vec![id(1)], vec![id(5)]], 1),
        (At::Tab(1, 20.), vec![vec![id(2), id(4)], vec![id(5)], vec![id(1)]], 2),
    ];
    for (to, after, front) in gaps {
        let (mut fake, shell, cx) = wide(cx);
        press_on(At::Header(1), &shell, &mut fake, cx);
        let at = pull_to(to, &shell, &mut fake, cx);
        assert!(says(cx, &format!("A tab of its own, at place {}", front + 1)), "{to:?}");
        assert!(seen(cx, "drop mark").is_some() && seen(cx, "landing").is_none());
        let saved = saves(&fake);
        let_go(at, &mut fake, cx);
        assert_eq!((tabs(fake.layout(API)), fake.layout(API).active_tab, saves(&fake)), (after, front, saved + 1));
        cx.simulate_input("x");
        assert_eq!(fake.typed(1), "x");
    }
}

/// A tab that only changed its place leaves the one in front and the keyboard.
#[gpui::test]
fn a_tab_that_moves_in_the_row_leaves_the_front_and_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Tab(1, 0.), &shell, &mut fake, cx);
    let at = pull_to(At::Tab(0, -20.), &shell, &mut fake, cx);
    assert!(says(cx, "Place 1 in the tab row"));
    let (_, attached, sizes) = sent(&fake);
    let_go(at, &mut fake, cx);
    assert_eq!((tabs(fake.layout(API))[0].clone(), fake.layout(API).active_tab), (vec![id(5)], 1));
    assert_eq!((fake.attached.len(), sent(&fake).2), (attached, sizes));
    cx.simulate_input("x");
    assert_eq!((fake.typed(1).as_str(), fake.typed(5).as_str()), ("x", ""));
}

/// Somebody who looks for something goes on in that field.
#[gpui::test]
fn a_field_that_has_the_keyboard_keeps_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    run(&shell, &mut fake, cx, Command::Find);
    cx.simulate_input("re");
    press_on(At::Tab(1, 0.), &shell, &mut fake, cx);
    let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [[id(1), id(2), id(5), id(4)]]);
    cx.simulate_input("ady");
    assert_eq!([1, 2, 4, 5].map(|n| fake.typed(n)).concat(), "");
}

/// Each way of leaving it, after a place was painted.
#[gpui::test]
fn ac_4_everything_stays_as_it_was(cx: &mut TestAppContext) {
    #[derive(Debug, Clone, Copy)]
    enum End {
        Escape,
        Focus,
        /// The button came up where the window did not see it.
        Unseen,
        Outside,
        Nowhere,
        Home,
    }
    let ends = [End::Escape, End::Focus, End::Unseen, End::Outside, End::Nowhere, End::Home];
    for from in [At::Header(4), At::Tab(1, 0.)] {
        for end in ends {
            let (mut fake, shell, cx) = wide(cx);
            press_on(from, &shell, &mut fake, cx);
            let (before, layout) = (sent(&fake), shown(&shell, cx));
            let at = pull_to(At::Pane(1, 0.1, 0.5), &shell, &mut fake, cx);
            assert!(seen(cx, "landing").is_some());
            match end {
                End::Escape => press(cx, "escape"),
                End::Focus => cx.deactivate_window(),
                End::Unseen => cx.simulate_mouse_move(at, None, Modifiers::default()),
                End::Outside => let_go(point(px(-40.), px(300.)), &mut fake, cx),
                End::Nowhere => {
                    let list = pull_to(At::List(1), &shell, &mut fake, cx);
                    assert!(says(cx, "It cannot be put here") && seen(cx, "landing").is_none());
                    let_go(list, &mut fake, cx);
                }
                End::Home => {
                    let home = if matches!(from, At::Tab(..)) { At::Tab(1, 5.) } else { At::Pane(4, 0.5, 0.7) };
                    let home = pull_to(home, &shell, &mut fake, cx);
                    assert!(says(cx, "It is here already") && seen(cx, "landing").is_none());
                    assert!(seen(cx, "drop mark").is_none());
                    let_go(home, &mut fake, cx);
                }
            }
            fake.run(cx);
            assert!(seen(cx, "landing").is_none() && seen(cx, "carried").is_none(), "{from:?}, {end:?}");
            // What the mouse does afterwards means nothing any more.
            pull(at + point(px(9.), px(9.)), &mut fake, cx);
            let_go(at, &mut fake, cx);
            assert_eq!((sent(&fake), shown(&shell, cx)), (before, layout), "{from:?}, {end:?}");
            assert_eq!(told(&shell, cx), Vec::<String>::new());
            let name = if matches!(from, At::Tab(..)) { "notes" } else { "logs" };
            assert_eq!(shell.read_with(cx, |s, _| s.put_back.to_string()), format!("{name} is back in its place."));
        }
    }
}

/// Just below, at and just above the least height. Refused, it is outlined and said, without a colour too.
#[gpui::test]
fn ac_5_without_room_it_is_refused_and_said(cx: &mut TestAppContext) {
    for (least, fits) in [(LEAST_PANE.1 - 1., false), (LEAST_PANE.1, true), (LEAST_PANE.1 + 1., true)] {
        // The line between the two is taken off the upper one.
        let height = 2. * (least + 1.);
        let (mut fake, shell, cx) = at_work(cx);
        let above = corner(&shell, cx).y;
        cx.simulate_resize(size(px(1400.), above + px(height)));
        fake.run(cx);
        press_on(At::Header(1), &shell, &mut fake, cx);
        let (before, layout) = (sent(&fake), shown(&shell, cx));
        let at = pull_to(At::Pane(2, 0.5, 0.8), &shell, &mut fake, cx);
        assert_eq!((seen(cx, "landing").is_some(), seen(cx, "no room").is_some()), (fits, !fits), "{height}");
        assert_eq!(says(cx, "Not enough room here"), !fits);
        let_go(at, &mut fake, cx);
        assert_eq!(saves(&fake), before.0 + usize::from(fits));
        if fits {
            let heights = [1, 2].map(|n| f32::from(room(n, &shell, cx).height));
            assert_eq!(heights[0].min(heights[1]), least);
        } else {
            assert_eq!((sent(&fake), shown(&shell, cx)), (before, layout));
        }
    }
}

/// Another window closes one of them on the way. No terminal is lost, and none is there twice.
#[gpui::test]
fn ac_7_what_is_gone_is_not_landed_on_and_not_carried(cx: &mut TestAppContext) {
    for (closed, carried_on) in [(2, true), (1, false)] {
        let (mut fake, shell, cx) = wide(cx);
        press_on(At::Header(1), &shell, &mut fake, cx);
        let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
        assert!(says(cx, "Right of the pane “tests”"));
        let sizes = fake.sizes_of(4).len();
        let mut stored = shown(&shell, cx);
        let gone = panes::tab_of(&stored, &id(closed)).unwrap().1;
        stored.close(gone);
        stored_elsewhere(&shell, &mut fake, cx, stored.clone());
        assert_eq!(seen(cx, "carried").is_some(), carried_on);
        assert!(!says(cx, "Right of the pane “tests”"));
        // Nothing holds back the sizes of the others for something that is gone.
        assert_eq!(fake.sizes_of(4).len() > sizes, !carried_on);
        let saved = saves(&fake);
        let_go(at, &mut fake, cx);
        let mut all = tabs(fake.layout(API)).concat();
        all.sort();
        let left: Vec<_> = [1, 2, 4, 5].into_iter().filter(|n| *n != closed).map(id).collect();
        assert_eq!(all, left);
        assert_eq!(saves(&fake), saved + usize::from(carried_on), "it is beside the one that has the place now");
        assert!(same(&shown(&shell, cx), fake.layout(API)));
    }
}

/// Another layout was stored before this one was saved: that one is shown.
#[gpui::test]
fn ac_7_a_refused_save_shows_the_stored_layout(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    let mut stored = shown(&shell, cx);
    let gone = panes::tab_of(&stored, &id(5)).unwrap().1;
    stored.close(gone);
    fake.layouts[0].1 = stored;
    fake.revision += 1;
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    let save = fake.hold(|r| matches!(r, Request::SaveLayout { .. }), cx);
    assert_eq!(save.len(), 1);
    for one in save {
        one.answer(weavr_client::Response::Error { code: "layout_changed".into() }, cx);
    }
    fake.run(cx);
    assert!(same(&shown(&shell, cx), fake.layout(API)));
    let mut all = tabs(fake.layout(API)).concat();
    all.sort();
    assert_eq!(all, [id(1), id(2), id(4)]);
}

/// It is attached after letting go, and until then its sign and its name are there.
#[gpui::test]
fn a_terminal_that_was_not_shown_yet_is_not_attached_meanwhile(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    let before = fake.attached.len();
    let mut stored = shown(&shell, cx);
    let beside = panes::tab_of(&stored, &id(1)).unwrap().1;
    let new = stored.split(beside, SplitDir::Stacked).unwrap();
    stored.assign(new, SessionId::parse(&id(6)).unwrap());
    fake.look.sessions.push(session(6, "build", API));
    fake.show(cx);
    stored_elsewhere(&shell, &mut fake, cx, stored);
    assert!(seen(cx, "carried").is_some() && seen(cx, &format!("header {}", id(6))).is_some());
    assert_eq!(fake.attached.len(), before);
    press(cx, "escape");
    fake.run(cx);
    assert_eq!((fake.attached.len(), fake.sizes_of(6).len()), (before + 1, 1));
}

/// Nothing blinks and nothing slides, whatever somebody has chosen about movements.
#[gpui::test]
fn ac_16_no_terminal_moves_until_it_is_let_go_and_then_once(cx: &mut TestAppContext) {
    for still in [false, true] {
        let (mut fake, shell, cx) = wide(cx);
        cx.update(|_, cx| cx.set_reduce_motion(still));
        let places = |cx: &mut VisualTestContext| [1, 2, 4].map(|n| seen(cx, &format!("header {}", id(n))).unwrap());
        let before = places(cx);
        press_on(At::Header(1), &shell, &mut fake, cx);
        let at = pull_to(At::Pane(4, 0.5, 0.9), &shell, &mut fake, cx);
        let landing = seen(cx, "landing").unwrap();
        for _ in 0..40 {
            cx.executor().advance_clock(std::time::Duration::from_millis(16));
            fake.run(cx);
            assert_eq!((places(cx), seen(cx, "landing")), (before, Some(landing)));
        }
        let_go(at, &mut fake, cx);
        let after = places(cx);
        assert!(after != before && after[0].top() == landing.top());
        for _ in 0..40 {
            cx.executor().advance_clock(std::time::Duration::from_millis(16));
            fake.run(cx);
            assert_eq!(places(cx), after);
        }
    }
}

#[gpui::test]
fn a_pane_that_is_shown_alone_goes_only_into_the_row(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    run(&shell, &mut fake, cx, Command::Alone);
    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Pane(1, 0.9, 0.5), &shell, &mut fake, cx);
    assert!(says(cx, "It cannot be put here") && seen(cx, "landing").is_none());
    let at = pull_to(At::Tab(1, 20.), &shell, &mut fake, cx);
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4)], vec![id(5)], vec![id(1)]]);
}

/// Its own words: a share follows the folder (`D-3`).
#[gpui::test]
fn it_does_not_go_to_another_workspace(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    let before = sent(&fake);
    pull_to(At::List(2), &shell, &mut fake, cx);
    assert!(says(cx, "It cannot be put here"));
    let at = pull_to(At::List(3), &shell, &mut fake, cx);
    assert!(says(cx, "It cannot go to another workspace"));
    let_go(at, &mut fake, cx);
    assert_eq!(sent(&fake), before);
}

/// A press on a header does what it did: focus, alone with two clicks, the menu. So does a hand
/// that shakes, and a button in it.
#[gpui::test]
fn a_press_on_a_header_is_still_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    let saved = saves(&fake);
    let at = press_on(At::Header(4), &shell, &mut fake, cx);
    pull(at + point(px(3.), px(3.)), &mut fake, cx);
    assert!(seen(cx, "carried").is_none());
    let_go(at + point(px(3.), px(3.)), &mut fake, cx);
    cx.simulate_input("x");
    assert_eq!((fake.typed(4).as_str(), shell.read_with(cx, |s, _| s.alone)), ("x", None));
    for click_count in [1, 2] {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        cx.simulate_event(gpui::MouseDownEvent { button, position: at, modifiers, click_count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { button, position: at, modifiers, click_count });
        fake.run(cx);
    }
    assert!(shell.read_with(cx, |s, _| s.alone).is_some(), "two clicks show it alone");
    run(&shell, &mut fake, cx, Command::Alone);
    // The second of two presses takes nothing, and a button is no place to take it at.
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(gpui::MouseDownEvent { button, position: at, modifiers, click_count: 2, first_mouse: false });
    pull(at + point(px(-300.), px(60.)), &mut fake, cx);
    assert!(seen(cx, "carried").is_none());
    let_go(at, &mut fake, cx);
    run(&shell, &mut fake, cx, Command::Alone);
    let header = seen(cx, &format!("header {}", id(4))).unwrap();
    let close = point(header.right() - px(16.), header.center().y);
    cx.simulate_mouse_move(close, None, Modifiers::default());
    cx.simulate_mouse_down(close, MouseButton::Left, Modifiers::default());
    pull(close + point(px(-300.), px(60.)), &mut fake, cx);
    assert!(seen(cx, "carried").is_none());
    let_go(close + point(px(-300.), px(60.)), &mut fake, cx);
    assert!(!offered(4, &shell, cx).is_empty(), "the menu opens");
    assert_eq!(tabs(fake.layout(API)), [vec![id(1), id(2), id(4)], vec![id(5)]]);
    assert!(saves(&fake) >= saved);
}

/// Programs that ask for every movement of the mouse hear nothing of what began on a header.
#[gpui::test]
fn a_program_that_uses_the_mouse_does_not_notice(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    for n in [1, 2, 4] {
        piece(&fake, n, "\x1b[?1003h\x1b[?1006h");
    }
    fake.run(cx);
    // The first movement goes straight from the header into a terminal.
    press_on(At::Header(1), &shell, &mut fake, cx);
    for to in [At::Pane(1, 0.5, 0.5), At::Pane(2, 0.5, 0.6), At::Pane(4, 0.5, 0.5)] {
        pull_to(to, &shell, &mut fake, cx);
    }
    let at = pull_to(At::Pane(4, 0.5, 0.9), &shell, &mut fake, cx);
    let_go(at, &mut fake, cx);
    assert_eq!([1, 2, 4].map(|n| fake.typed(n)).concat(), "");
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4), id(1)], vec![id(5)]]);
    // They still have the mouse for themselves.
    let at = point_of(At::Pane(1, 0.5, 0.5), &shell, cx);
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert!(fake.typed(1).starts_with("\x1b[<0;"));
}

/// Counted: a move sends nothing about a share.
#[gpui::test]
fn ac_10_the_sign_of_a_share_goes_along(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    fake.log_in();
    fake.look.shares = vec![shared_out(4, "logs")];
    fake.show(cx);
    for (from, to, has) in [
        (At::Header(1), At::Pane(2, 0.9, 0.5), false),
        (At::Header(4), At::Pane(2, 0.1, 0.5), true),
        (At::Tab(0, 0.), At::Tab(1, 20.), true),
    ] {
        press_on(from, &shell, &mut fake, cx);
        let asked = fake.asked.len();
        let at = pull_to(to, &shell, &mut fake, cx);
        assert_eq!(seen(cx, "carried eye").is_some(), has, "{from:?}");
        assert!(seen(cx, &format!("head eye {} open", id(4))).is_some());
        let_go(at, &mut fake, cx);
        assert!(fake.asked[asked..].iter().all(|r| matches!(r, Request::SaveLayout { .. })), "{:?}", &fake.asked[asked..]);
        assert_eq!(fake.asked.len(), asked + 1);
    }
}

/// The pointer stays where it is.
fn rest(ms: u64, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(std::time::Duration::from_millis(ms));
    fake.run(cx);
}

/// The tab that a screen reader calls the chosen one.
fn chosen_tab(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    let tree = spoken(shell, cx);
    let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
    let mut chosen = nodes.filter(|aria| aria["role"] == "Tab" && aria["selected"] == true);
    chosen.next().unwrap_or_else(|| panic!("no tab is chosen: {tree}"))["label"].as_str().unwrap().to_owned()
}

/// What a screen reader finds in the window.
fn spoken(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> serde_json::Value {
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
    serde_json::from_str(&tree).unwrap()
}

fn header(n: u8, cx: &mut VisualTestContext) -> bool {
    seen(cx, &format!("header {}", id(n))).is_some()
}

/// The tab is only looked at: nothing is sent, and what is typed goes where it went.
#[gpui::test]
fn ac_6_a_tab_comes_to_the_front_after_550_ms(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    let (before, layout) = (sent(&fake), shown(&shell, cx));
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(549, &mut fake, cx);
    assert!(!header(5, cx));
    rest(1, &mut fake, cx);
    assert!(header(5, cx));
    assert_eq!(chosen_tab(&shell, cx), "notes");
    cx.simulate_input("ls");
    assert_eq!((fake.typed(1).as_str(), fake.typed(5).as_str()), ("ls", ""), "`AC-2`");
    // Not even the one that nobody has seen yet is attached (`D-6`).
    assert_eq!((sent(&fake), &shown(&shell, cx)), (before, &layout));
    let area = shell.update_in(cx, |s, window, _| s.panes_area(window));
    let right = in_window(area, &shell, cx);
    let at = point(right.left() + right.size.width * 0.8, right.center().y);
    pull(at, &mut fake, cx);
    assert!(says(cx, "Right of the pane “notes”"));
    let painted = seen(cx, "landing").unwrap();
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4)], vec![id(5), id(1)]]);
    assert_eq!((fake.layout(API).active_tab, saves(&fake), fake.attached.len()), (1, before.0 + 1, before.1 + 1));
    let now = room(1, &shell, cx);
    assert_eq!((in_window(now, &shell, cx), fake.sizes_of(5).len()), (painted, 1));
    cx.simulate_input("x");
    assert_eq!(fake.typed(1), "x");
}

/// However it ends without a landing, the tab that was in front is there again.
#[gpui::test]
fn ac_4_a_tab_that_was_only_looked_at_goes_back(cx: &mut TestAppContext) {
    for way in ["escape", "focus", "row"] {
        let (mut fake, shell, cx) = wide(cx);
        press_on(At::Tab(0, 0.), &shell, &mut fake, cx);
        let before = sent(&fake);
        let at = pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
        rest(550, &mut fake, cx);
        assert!(header(5, cx));
        match way {
            "escape" => press(cx, "escape"),
            "focus" => cx.deactivate_window(),
            // Only its place in the row is another one then.
            _ => {
                let at = pull_to(At::Tab(1, 20.), &shell, &mut fake, cx);
                let_go(at, &mut fake, cx);
                assert_eq!(tabs(fake.layout(API)), [vec![id(5)], vec![id(1), id(2), id(4)]]);
            }
        }
        fake.run(cx);
        let_go(at, &mut fake, cx);
        assert!(!header(5, cx) && header(1, cx), "{way}");
        let (saved, attached, sizes) = sent(&fake);
        assert_eq!((saved, attached, sizes), (before.0 + usize::from(way == "row"), before.1, before.2));
        assert_eq!(panes::tab_of(&shown(&shell, cx), &id(1)).unwrap().0, shown(&shell, cx).active_tab);
        cx.simulate_input("x");
        assert_eq!(fake.typed(1), "x");
    }
}

/// The time begins anew over another tab. A tab that is carried does not come to the front: it
/// cannot go into its own panes. One can go back to the tab that was there first.
#[gpui::test]
fn ac_6_only_a_rest_over_one_tab_counts(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    press_on(At::Tab(1, 0.), &shell, &mut fake, cx);
    pull_to(At::Tab(1, 10.), &shell, &mut fake, cx);
    rest(2000, &mut fake, cx);
    assert!(seen(cx, "carried").is_some() && !header(5, cx));
    press(cx, "escape");
    let_go(point(px(5.), px(700.)), &mut fake, cx);

    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(400, &mut fake, cx);
    pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    rest(400, &mut fake, cx);
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(400, &mut fake, cx);
    assert!(!header(5, cx));
    // To move over the same tab is still a rest.
    pull_to(At::Tab(1, 9.), &shell, &mut fake, cx);
    rest(150, &mut fake, cx);
    assert!(header(5, cx));
    pull_to(At::Tab(0, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    assert!(!header(5, cx));
    let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    assert!(says(cx, "Right of the pane “tests”"));
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(1), id(4)], vec![id(5)]]);
}

/// Keys do what they always do: the tab somebody goes to is the one to be seen.
#[gpui::test]
fn going_to_a_tab_ends_the_look_at_another_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    go_to(4, &shell, &mut fake, cx);
    run(&shell, &mut fake, cx, Command::OwnTab);
    go_to(1, &shell, &mut fake, cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Tab(2, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    assert!(header(5, cx));
    shell.update_in(cx, |s, window, cx| s.go_to_tab(1, window, cx));
    fake.run(cx);
    assert!(header(4, cx) && !header(5, cx) && seen(cx, "carried").is_some());
}

/// The window has another size since that tab was in front: its terminal hears of it once, when
/// something was put there, and not while somebody only looks.
#[gpui::test]
fn ac_2_a_tab_that_was_in_front_before_notices_no_look(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    go_to(5, &shell, &mut fake, cx);
    go_to(1, &shell, &mut fake, cx);
    cx.simulate_resize(size(px(1200.), px(700.)));
    fake.run(cx);
    press_on(At::Header(1), &shell, &mut fake, cx);
    let (before, was) = (sent(&fake), room(1, &shell, cx));
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    assert!(header(5, cx));
    let at = pull_to(At::Edge(Side::Left, 40.), &shell, &mut fake, cx);
    cx.simulate_input("ls");
    assert_eq!((fake.typed(1).as_str(), fake.typed(5).as_str()), ("ls", ""));
    assert_eq!(sent(&fake), before);
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4)], vec![id(1), id(5)]]);
    let (saved, attached, sizes) = sent(&fake);
    assert_eq!((saved, attached), (before.0 + 1, before.1));
    // The one that is put there is half as wide as the window before and after: nothing to hear.
    let now = room(1, &shell, cx);
    assert_eq!((now.width, now.height), (was.width, was.height));
    assert_eq!((sizes[0], sizes[4]), (before.2[0], before.2[4] + 1));
}

/// The tab it leaves is gone then, and the one it came to is in front.
#[gpui::test]
fn the_only_pane_of_a_tab_goes_into_another_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    go_to(5, &shell, &mut fake, cx);
    press_on(At::Header(5), &shell, &mut fake, cx);
    pull_to(At::Tab(0, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    assert!(header(1, cx));
    let at = pull_to(At::Edge(Side::Left, 4.), &shell, &mut fake, cx);
    let painted = seen(cx, "landing").unwrap();
    let_go(at, &mut fake, cx);
    assert_eq!(tabs(fake.layout(API)).len(), 1);
    assert_eq!(fake.layout(API).active_tab, 0);
    let now = room(5, &shell, cx);
    assert_eq!(in_window(now, &shell, cx), painted);
    cx.simulate_input("x");
    assert_eq!(fake.typed(5), "x");
}

/// Shown alone, a pane keeps the others away; the panes of another tab do not (`D-7`).
#[gpui::test]
fn another_tab_takes_something_while_a_pane_is_shown_alone(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    run(&shell, &mut fake, cx, Command::Alone);
    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    let at = pull_to(At::Edge(Side::Left, 40.), &shell, &mut fake, cx);
    assert!(says(cx, "Left of the pane “notes”"));
    press(cx, "escape");
    assert!(shell.read_with(cx, |s, _| s.alone).is_some());
    let_go(at, &mut fake, cx);
    assert!(!header(5, cx));

    // Put there, it is one of two again, as it was painted.
    press_on(At::Header(1), &shell, &mut fake, cx);
    pull_to(At::Tab(1, 0.), &shell, &mut fake, cx);
    rest(550, &mut fake, cx);
    let at = pull_to(At::Edge(Side::Left, 40.), &shell, &mut fake, cx);
    let painted = seen(cx, "landing").unwrap();
    let_go(at, &mut fake, cx);
    assert!(header(1, cx) && header(5, cx) && shell.read_with(cx, |s, _| s.alone).is_none());
    let now = room(1, &shell, cx);
    assert_eq!(in_window(now, &shell, cx), painted);
}

/// The sign is on the tab of a terminal that a teammate can reach, whichever tab is in front.
#[gpui::test]
fn ac_10_the_tab_of_a_shared_terminal_has_its_sign(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    fake.log_in();
    assert!(seen(cx, "tab eye 0 open").is_none());
    fake.look.shares = vec![shared_out(4, "logs")];
    fake.show(cx);
    assert!(seen(cx, "tab eye 0 open").is_some() && seen(cx, "tab eye 1 open").is_none());
    go_to(5, &shell, &mut fake, cx);
    assert!(seen(cx, "tab eye 0 open").is_some());
    assert!(spoken(&shell, cx).to_string().contains("api, shared"), "it is said with the name of the tab");
    // It goes with the pane to a tab of its own.
    go_to(4, &shell, &mut fake, cx);
    run(&shell, &mut fake, cx, Command::OwnTab);
    assert!(seen(cx, "tab eye 1 open").is_some() && seen(cx, "tab eye 0 open").is_none());
}

// ---- with the keyboard ----

const CARRY: &str = "ctrl-shift-y";

fn keys(cx: &mut VisualTestContext, fake: &mut Fake, keys: &[&'static str]) {
    for key in keys {
        press(cx, key);
    }
    fake.run(cx);
}

/// The words about the place, as a screen reader hears them.
fn place_told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    let tree = spoken(shell, cx);
    let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
    let told = nodes.filter(|aria| aria["role"] == "Status").filter_map(|aria| aria["label"].as_str());
    // Not the line about the move before.
    let mut told = told.filter(|words| !words.contains("was moved"));
    told.next().expect("nothing is held").to_owned()
}

fn is_held(cx: &mut VisualTestContext) -> bool {
    seen(cx, "carried").is_some()
}

/// Every layout that a landing in any tab would save, as the model knows them.
fn results(what: Panes, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Layout> {
    shell.update_in(cx, |s, window, _| {
        let held = s.over_panes(what, Some(window)).unwrap();
        let layout = held.layout;
        let panes = layout.tabs.iter().flat_map(|tab| tab.root.leaves()).map(|(pane, _)| Panes::One(pane));
        let all = panes
            .chain(layout.tabs.iter().map(|tab| Panes::Tab(tab.focus)))
            .flat_map(|of| [Side::Left, Side::Right, Side::Up, Side::Down].map(|side| Place::Beside(side, of)));
        let mut out: Vec<Layout> = Vec::new();
        for place in all.chain((0..=layout.tabs.len()).map(Place::Row)) {
            if let Ok(landing) = held.landing(place)
                && !out.iter().any(|one| same(one, &landing.layout))
            {
                out.push(landing.layout);
            }
        }
        out
    })
}

/// A pane by its key and a whole tab by its command: with the arrows and the page keys each place is
/// reached, and Enter puts it where it was painted.
#[gpui::test]
fn ac_8_the_arrows_reach_every_place(cx: &mut TestAppContext) {
    for whole in [false, true] {
        let (mut fake, shell, cx) = wide(cx);
        let start = fake.layout(API).clone();
        let what = if whole { Panes::Tab(start.tabs[0].focus) } else { Panes::One(start.tabs[0].focus) };
        let mut missing = results(what, &shell, cx);
        assert!(missing.len() >= if whole { 5 } else { 12 }, "{whole}: {}", missing.len());
        // Each way there from where it was taken, the shortest first; places are known by their words.
        let mut ways: Vec<Vec<&'static str>> = vec![Vec::new()];
        let mut known: Vec<String> = Vec::new();
        let mut next = 0;
        while let Some(way) = ways.get(next).cloned() {
            next += 1;
            let before = sent(&fake);
            if whole {
                run(&shell, &mut fake, cx, Command::CarryTab);
            } else {
                keys(cx, &mut fake, &[CARRY]);
            }
            keys(cx, &mut fake, &way);
            let place = place_told(&shell, cx);
            assert_eq!(sent(&fake), before, "{way:?}");
            let painted = seen(cx, "landing");
            keys(cx, &mut fake, &["enter"]);
            // A tab that is looked at itself is where it is.
            let here = place == "It is here already";
            assert_eq!(is_held(cx), here, "{way:?}");
            if here {
                keys(cx, &mut fake, &["escape"]);
            }
            // Some arrows lead nowhere from where it was taken.
            if here || place.starts_with("The arrows") {
                assert!(same(fake.layout(API), &start) && sent(&fake) == before, "put down where it was: {way:?}");
            } else {
                assert_eq!(saves(&fake), before.0 + 1, "{way:?}");
                missing.retain(|one| !same(one, fake.layout(API)));
                assert!(told(&shell, cx).last().unwrap().contains(&place), "{way:?}: {place}");
                if let Some(painted) = painted
                    && !whole
                {
                    let now = room(1, &shell, cx);
                    assert_eq!(in_window(now, &shell, cx), painted, "{way:?}");
                }
                run(&shell, &mut fake, cx, Command::TakeBack);
                assert!(same(fake.layout(API), &start), "{way:?}");
            }
            if known.contains(&place) {
                continue;
            }
            known.push(place);
            for key in ["left", "right", "up", "down", "pageup", "pagedown"] {
                ways.push([way.as_slice(), &[key]].concat());
            }
        }
        assert!(missing.is_empty(), "whole tab: {whole}, not reached: {:?}", missing.iter().map(tabs).collect::<Vec<_>>());
    }
}

/// Whether a terminal or a field has the keyboard: a word that is put together does not come as a
/// key, so that no other way keeps it off.
fn takes_text(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.update_in(cx, |s, window, cx| {
        s.views.values().any(|(view, _)| view.read(cx).focus.is_focused(window)) || s.finding(window, cx)
    })
}

/// While it is held no key gets anywhere, whoever had the keyboard, and then all of them do again.
#[gpui::test]
fn ac_8_other_keys_reach_nobody(cx: &mut TestAppContext) {
    for from in ["terminal", "field", "list"] {
        let (mut fake, shell, cx) = wide(cx);
        match from {
            "field" => run(&shell, &mut fake, cx, Command::Find),
            "list" => run(&shell, &mut fake, cx, Command::FocusTree),
            _ => {}
        }
        keys(cx, &mut fake, &[CARRY, "right"]);
        let (before, layout, alone) = (sent(&fake), shown(&shell, cx), shell.read_with(cx, |s, _| s.alone));
        let asked = fake.count(|_| true);
        let others = [
            "x",
            "7",
            "space",
            "tab",
            "shift-tab",
            "backspace",
            "delete",
            "home",
            "end",
            "f1",
            "f5",
            "menu",
            "shift-f10",
            "ctrl-c",
            "ctrl-v",
            "ctrl-y",
            "ctrl-tab",
            "ctrl-2",
            "ctrl-shift-t",
            "ctrl-shift-w",
            "ctrl-shift-z",
            "ctrl-shift-y",
            "ctrl-shift-p",
            "ctrl-shift-pageup",
            "ctrl-alt-left",
            "ctrl-alt-shift-left",
            "alt-up",
            "shift-left",
            "ctrl-enter",
            "shift-enter",
            "alt-f4",
            "ctrl-,",
            "ctrl-=",
        ];
        for key in others {
            keys(cx, &mut fake, &[key]);
            assert!(says(cx, "Right of the pane “logs”"), "{from}, {key}");
        }
        cx.simulate_input("ls");
        // What a keyboard types with AltGr.
        let keystroke = gpui::Keystroke::parse("ctrl-alt-q").unwrap();
        cx.simulate_event(gpui::KeyDownEvent { keystroke, is_held: false, prefer_character_input: true });
        fake.run(cx);
        assert_eq!([1, 2, 4].map(|n| fake.typed(n)), ["", "", ""], "{from}");
        assert_eq!((sent(&fake), shown(&shell, cx), fake.count(|_| true)), (before, layout, asked), "{from}");
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none() && s.alone == alone));
        assert!(!takes_text(&shell, cx), "{from}");
        keys(cx, &mut fake, &["escape"]);
        assert!(!is_held(cx));
        shell.update_in(cx, |s, window, cx| {
            let of_terminal = s.views[&id(1)].0.read(cx).focus.is_focused(window);
            let has = (of_terminal, s.finding(window, cx), s.tree_focus.is_focused(window));
            assert_eq!(has, (from == "terminal", from == "field", from == "list"), "{from}");
        });
        if from != "list" {
            cx.simulate_input("ok");
            fake.run(cx);
            assert_eq!(fake.typed(1), if from == "terminal" { "ok" } else { "" });
        }
    }
}

/// Another tab is only looked at, also with these keys, and the terminal in it is attached once
/// something was put there.
#[gpui::test]
fn ac_8_page_down_shows_another_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    let before = sent(&fake);
    keys(cx, &mut fake, &[CARRY, "pagedown"]);
    assert!(header(5, cx) && says(cx, "Right of the pane “notes”"));
    assert_eq!(chosen_tab(&shell, cx), "notes");
    assert_eq!((sent(&fake), fake.layout(API).active_tab), (before, 0));
    keys(cx, &mut fake, &["escape"]);
    assert!(!header(5, cx) && header(1, cx));
    keys(cx, &mut fake, &[CARRY, "pageup", "enter"]);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(4)], vec![id(5), id(1)]]);
    let (saved, attached, _) = sent(&fake);
    assert_eq!((saved, attached, fake.sizes_of(5).len()), (before.0 + 1, before.1 + 1, 1));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x");
}

/// Enter says why not and keeps it; the next arrow goes on from there. An Enter that is held down
/// since it chose "Move…" puts nothing down.
#[gpui::test]
fn ac_8_enter_keeps_what_has_no_room(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let top = corner(&shell, cx).y;
    cx.simulate_resize(size(px(900.), top + px(2. * LEAST_PANE.1 - 10.)));
    fake.run(cx);
    let before = sent(&fake);
    keys(cx, &mut fake, &[CARRY]);
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    assert!(is_held(cx));
    keys(cx, &mut fake, &["right", "down"]);
    assert!(seen(cx, "no room").is_some() && says(cx, "Below the pane “tests”: Not enough room here"));
    keys(cx, &mut fake, &["enter"]);
    assert!(seen(cx, "no room").is_some() && says(cx, "Not enough room here. Choose another place or press Esc."));
    assert_eq!(sent(&fake), before);
    keys(cx, &mut fake, &["right"]);
    assert!(says(cx, "Right of the pane “tests”"));
    keys(cx, &mut fake, &["enter"]);
    assert_eq!(tabs(fake.layout(API)), [[id(2), id(1)]]);
}

/// The mouse ends it: on a landing it puts down there, elsewhere it leaves.
#[gpui::test]
fn ac_8_a_press_of_the_mouse_ends_it(cx: &mut TestAppContext) {
    for (at, button, lands) in [
        (At::Pane(4, 0.1, 0.5), MouseButton::Left, true),
        (At::Pane(1, 0.5, 0.5), MouseButton::Left, false),
        (At::List(2), MouseButton::Left, false),
        (At::Pane(4, 0.1, 0.5), MouseButton::Right, false),
    ] {
        let (mut fake, shell, cx) = wide(cx);
        let before = sent(&fake);
        keys(cx, &mut fake, &[CARRY, "right"]);
        let to = point_of(at, &shell, cx);
        // To move it does nothing, with a button that was let go outside too.
        cx.simulate_mouse_move(to, None, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        assert!(says(cx, "Right of the pane “logs”"));
        cx.simulate_mouse_down(to, button, Modifiers::default());
        cx.simulate_mouse_up(to, button, Modifiers::default());
        fake.run(cx);
        assert!(!is_held(cx) && shell.read_with(cx, |s, _| s.overlay.is_none()));
        assert_eq!(saves(&fake), before.0 + usize::from(lands), "{at:?} {button:?}");
        let front = if lands { vec![id(2), id(1), id(4)] } else { vec![id(1), id(2), id(4)] };
        assert_eq!(tabs(fake.layout(API))[0], front);
        cx.simulate_input("x");
        fake.run(cx);
        assert_eq!(fake.typed(1), "x", "{at:?}: nobody else got the keyboard");
    }
}

/// From both menus and, for the pane and for its tab, from the list of commands.
#[gpui::test]
fn ac_8_it_is_taken_from_the_menus_and_the_list_of_commands(cx: &mut TestAppContext) {
    for (from, name) in [("header", "logs"), ("row", "logs"), ("tab", "api"), ("move the pane", "api"), ("move the tab", "api")] {
        let (mut fake, shell, cx) = wide(cx);
        match from {
            "header" | "row" => right_click(cx, &format!("{from} {}", id(4))),
            "tab" => right_click(cx, "tab 0"),
            typed => {
                shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
                cx.simulate_input(typed);
                let first = shell.read_with(cx, |s, cx| s.palette_items(typed, cx).first().map(|item| item.act.clone()));
                let command = if typed == "move the pane" { Command::CarryPane } else { Command::CarryTab };
                assert_eq!(first, Some(Act::Run(command)));
                press(cx, "enter");
            }
        }
        if matches!(from, "header" | "row" | "tab") {
            click_row(cx, "Move…");
        }
        fake.run(cx);
        assert!(is_held(cx) && seen(cx, &format!("cut {name}")).is_some(), "{from}");
        // A pane goes into the row, a whole tab over the one beside it.
        keys(cx, &mut fake, &["pagedown", "enter"]);
        let after = match (from, name) {
            ("tab" | "move the tab", _) => vec![vec![id(5), id(1), id(2), id(4)]],
            (_, "logs") => vec![vec![id(1), id(2)], vec![id(5), id(4)]],
            _ => vec![vec![id(2), id(4)], vec![id(5), id(1)]],
        };
        assert_eq!(tabs(fake.layout(API)), after, "{from}");
        cx.simulate_input("x");
        fake.run(cx);
        assert_eq!(fake.typed(if name == "logs" { 4 } else { 1 }), "x", "{from}");
    }
}

/// Where there is no other place it is in no menu, and its key does nothing.
#[gpui::test]
fn ac_9_what_can_go_nowhere_is_not_taken(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let layout = &mut fake.layouts[0].1;
        let (_, tests) = panes::tab_of(layout, &id(2)).unwrap();
        layout.close(tests);
    });
    assert!(offered(1, &shell, cx).is_empty());
    for command in [Command::CarryPane, Command::CarryTab] {
        assert!(!possible(&shell, cx, command));
    }
    keys(cx, &mut fake, &[CARRY]);
    assert!(!is_held(cx));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x");
}

/// The pane beside which it would go is closed elsewhere: there is no such place any more, and the
/// arrows go on from the others.
#[gpui::test]
fn ac_7_the_place_that_the_keys_chose_is_gone(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    keys(cx, &mut fake, &[CARRY, "right"]);
    let mut layout = fake.layout(API).clone();
    let pane = panes::tab_of(&layout, &id(4)).unwrap().1;
    layout.close(pane);
    stored_elsewhere(&shell, &mut fake, cx, layout);
    let before = sent(&fake);
    assert!(seen(cx, "landing").is_none() && is_held(cx) && !takes_text(&shell, cx));
    keys(cx, &mut fake, &["enter"]);
    assert!(is_held(cx) && says(cx, "It cannot be put here. Choose another place or press Esc."));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!((sent(&fake), fake.typed(1).as_str()), (before, ""));
    keys(cx, &mut fake, &["right", "enter"]);
    assert_eq!(tabs(fake.layout(API)), [vec![id(2), id(1)], vec![id(5)]]);
}

/// Everything is as it was, and whoever had the keyboard has it.
#[gpui::test]
fn ac_4_it_goes_back_from_the_keys_too(cx: &mut TestAppContext) {
    for way in ["escape", "focus", "window", "closed"] {
        let (mut fake, shell, cx) = wide(cx);
        let before = sent(&fake);
        keys(cx, &mut fake, &[CARRY, "pagedown"]);
        match way {
            "escape" => press(cx, "escape"),
            "focus" => {
                cx.deactivate_window();
                cx.update(|window, _| window.activate_window());
            }
            // Another one opens by itself, and has the keyboard.
            "window" => shell.update_in(cx, |s, window, cx| s.open_settings(window, cx)),
            _ => {
                let mut layout = fake.layout(API).clone();
                let pane = panes::tab_of(&layout, &id(1)).unwrap().1;
                layout.close(pane);
                stored_elsewhere(&shell, &mut fake, cx, layout);
            }
        }
        fake.run(cx);
        assert!(!is_held(cx) && !header(5, cx), "{way}");
        assert_eq!((saves(&fake), fake.attached.len()), (before.0, before.1), "{way}");
        if way == "window" {
            press(cx, "escape");
            assert!(shell.read_with(cx, |s, _| s.overlay.is_none()));
        }
        cx.simulate_input("x");
        fake.run(cx);
        let typed = [1, 2, 4, 5].map(|n| fake.typed(n)).concat();
        // After its terminal was closed nobody gets the rest of a line.
        assert_eq!(typed, if way == "closed" { "" } else { "x" }, "{way}");
    }
}

/// A field that had the keyboard has it after a landing too.
#[gpui::test]
fn a_field_keeps_the_keyboard_after_the_keys(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    run(&shell, &mut fake, cx, Command::Find);
    keys(cx, &mut fake, &[CARRY, "right", "enter"]);
    assert_eq!(tabs(fake.layout(API))[0], [id(2), id(4), id(1)]);
    assert!(shell.update_in(cx, |s, window, cx| s.finding(window, cx)));
}

/// It is in hand by its name, each place is told once it is reached, and why one is none.
#[gpui::test]
fn ac_14_a_screen_reader_follows_the_keys(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    fake.log_in();
    fake.look.shares = vec![shared_out(1, "api")];
    fake.show(cx);
    let asked = |fake: &Fake| fake.count(|r| !matches!(r, Request::SaveLayout { .. }));
    let hears = |cx: &mut VisualTestContext, words: &str| {
        let tree = spoken(&shell, cx);
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| node["aria"].to_string());
        nodes.filter(|aria| aria.contains("Status")).any(|aria| aria.contains(words))
    };
    keys(cx, &mut fake, &[CARRY]);
    let tree = spoken(&shell, cx).to_string();
    assert!(tree.contains("Moving api"), "the part with the keyboard has a name");
    // The sign of a shared terminal is beside its name (`AC-10`).
    assert!(hears(cx, "The arrows choose the place") && seen(cx, "carried eye").is_some());
    let before = asked(&fake);
    for (key, words) in [
        ("right", "Right of the pane “logs”"),
        ("up", "Above the pane “logs”"),
        ("up", "Above the pane “tests”"),
        ("left", "Left of the pane “tests”"),
        ("down", "Below the pane “tests”"),
        ("down", "Below the pane “logs”"),
        ("down", "Below all panes"),
        ("pagedown", "Right of the pane “notes”"),
        ("up", "Above the pane “notes”"),
        ("up", "A tab of its own, at place 3"),
    ] {
        keys(cx, &mut fake, &[key]);
        assert!(hears(cx, words), "{key}: {words}");
        assert!(seen(cx, "carried eye").is_some());
    }
    keys(cx, &mut fake, &["enter"]);
    assert!(hears(cx, "api was moved: A tab of its own, at place 3."));
    assert_eq!(asked(&fake), before, "nothing is said to the service about a share");
    keys(cx, &mut fake, &[CARRY, "left", "escape"]);
    assert!(hears(cx, "api is back in its place."));
}

/// What is taken, each place, the reason and the result.
#[gpui::test]
fn ac_14_a_screen_reader_hears_all_of_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = wide(cx);
    let hears = |cx: &mut VisualTestContext, words: &str| {
        let tree = spoken(&shell, cx);
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| node["aria"].to_string());
        nodes.filter(|aria| aria.contains("Status")).any(|aria| aria.contains(words))
    };
    press_on(At::Header(1), &shell, &mut fake, cx);
    assert!(!hears(cx, "Moving api"));
    for (to, words) in [
        (At::Pane(2, 0.9, 0.5), "Right of the pane “tests”"),
        (At::Tab(1, 20.), "A tab of its own, at place 3"),
        (At::Pane(1, 0.5, 0.5), "It is here already"),
        (At::List(3), "It cannot go to another workspace"),
    ] {
        pull_to(to, &shell, &mut fake, cx);
        assert!(hears(cx, "Moving api") && hears(cx, words), "{words}");
    }
    press(cx, "escape");
    assert!(hears(cx, "api is back in its place.") && !hears(cx, "Moving api"));
    press_on(At::Header(1), &shell, &mut fake, cx);
    assert!(!hears(cx, "api is back in its place."));
    let at = pull_to(At::Pane(2, 0.9, 0.5), &shell, &mut fake, cx);
    let_go(at, &mut fake, cx);
    assert!(hears(cx, "api was moved: Right of the pane “tests”."));
}
