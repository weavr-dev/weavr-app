//! Panes that go to another place from the menus and the list of commands, and back again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::closing::TAKE_BACK;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::palette::Act;
use weavr_app::ui::shell::Shell;
use weavr_app_model::drop_place::LEAST_PANE;
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::panes;
use weavr_client::Request;
use weavr_types::{Layout, Rect, SessionId, SplitDir};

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
            MenuItem::For(command @ (Command::OwnTab | Command::MovePane(_)), of) if *of == id(n) => Some(*command),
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
    assert_eq!(offered(1, &shell, cx), [Command::OwnTab, RIGHT, UP, DOWN]);
    assert_eq!(offered(4, &shell, cx), [Command::OwnTab, LEFT, RIGHT, UP, DOWN]);
    for command in [Command::OwnTab, LEFT, RIGHT, UP, DOWN] {
        assert_eq!(possible(&shell, cx, command), command != LEFT, "{command:?}");
    }
    // Alone in its tab there is nothing beside it.
    go_to(5, &shell, &mut fake, cx);
    assert!(offered(5, &shell, cx).is_empty());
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
    assert_eq!(offered(1, &shell, cx), [Command::OwnTab, RIGHT, UP, DOWN]);
    // One below the other, both would be lower than the least size.
    let rest = cx.update(|window, _| window.viewport_size().height) - gpui::px(f32::from(room(1, &shell, cx).height));
    let low = rest + gpui::px(2. * LEAST_PANE.1 - 4.);
    let width = cx.update(|window, _| window.viewport_size().width);
    cx.simulate_resize(gpui::size(width, low));
    fake.run(cx);
    assert_eq!(offered(1, &shell, cx), [Command::OwnTab, RIGHT]);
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
    assert_eq!(offered(1, &shell, cx), [Command::OwnTab]);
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
    assert_eq!(offered(2, &shell, cx), [Command::OwnTab, LEFT, UP, DOWN]);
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
