//! Pinned lines and copied text on the bar beside a terminal, and the same by keyboard and menu
//! (`marks-1`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::link::End;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::palette::Act;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::terminal::TerminalView;
use weavr_app_model::keymap::Command;
use weavr_app_model::marks::{COPIES, Kind};
use weavr_app_model::text::Lang;

type Window<'a> = (Fake, Entity<Shell>, &'a mut VisualTestContext);

/// Output, drawn, and long enough after it that the places were looked for again.
fn print(fake: &Fake, n: u8, text: &str, cx: &mut VisualTestContext) {
    piece(fake, n, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
    cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
    cx.run_until_parked();
}

fn orders(range: std::ops::Range<usize>) -> String {
    range.map(|n| format!("order {n} was sent\r\n")).collect()
}

/// A shell in api with a long output; nobody's agent is there.
fn printed(lines: usize, cx: &mut TestAppContext) -> Window<'_> {
    printed_in(Lang::En, lines, cx)
}

fn printed_in(lang: Lang, lines: usize, cx: &mut TestAppContext) -> Window<'_> {
    let (fake, shell, cx) = at_work_in(lang, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    print(&fake, 1, &orders(0..lines), cx);
    (fake, shell, cx)
}

fn view<R>(shell: &Entity<Shell>, cx: &mut VisualTestContext, read: impl FnOnce(&TerminalView) -> R) -> R {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| read(s.views[&id(1)].0.read(cx)))
}

fn marks(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(Kind, usize, Bounds<Pixels>)> {
    view(shell, cx, TerminalView::marks)
}

fn kinds(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(Kind, usize)> {
    marks(shell, cx).into_iter().map(|(kind, row, _)| (kind, row)).collect()
}

fn first(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    view(shell, cx, |view| view.screen().screen().rows(0, view.grid.0).next().unwrap().trim_end().to_owned())
}

/// The middle of a cell in sight.
fn cell(row: u16, col: u16, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let (from, one) = view(shell, cx, TerminalView::place);
    from + point(one.width * (f32::from(col) + 0.5), one.height * (f32::from(row) + 0.5))
}

/// The row of the terminal that is the first in sight.
fn top(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    view(shell, cx, |view| {
        let up = view.scrolled();
        view.screen.gone() + view.screen().screen().scrollback_len() - up
    })
}

fn mouse(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, button, Modifiers::default());
    cx.simulate_mouse_up(at, button, Modifiers::default());
    cx.run_until_parked();
}

fn select(from: (u16, u16), to: (u16, u16), shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let (from, to) = (cell(from.0, from.1, shell, cx), cell(to.0, to.1, shell, cx));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn run(command: Command, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    cx.run_until_parked();
}

fn scroll_up(by: usize, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |s, cx| {
        s.views[&id(1)].0.update(cx, |view, cx| {
            view.screen().screen_mut().set_scrollback(by);
            view.scrolled_away(cx);
        })
    });
    cx.run_until_parked();
}

/// What the list of commands calls this one, if it is offered.
fn offered(command: Command, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    let all = shell.read_with(cx, |s, cx| s.palette_items("", cx));
    all.into_iter().find(|item| item.act == Act::Run(command)).map(|item| item.label.to_string())
}

fn items(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<MenuItem> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { items, .. }) => items.clone(),
        _ => Vec::new(),
    })
}

/// Clicks a row of the menu that is open.
fn choose(words: &str, cx: &mut VisualTestContext) {
    let row = cx.debug_bounds(format!("cut {words}").leak()).expect("a row of the menu");
    cx.simulate_click(row.center(), Modifiers::default());
    cx.run_until_parked();
}

fn text_of(kind: Kind, row: usize, shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    run(Command::Places, shell, cx);
    let all = items(shell, cx);
    press(cx, "escape");
    let found = all.into_iter().find_map(|item| match item {
        MenuItem::Place(_, k, r, text) if (k, r) == (kind, row) => Some(text.to_string()),
        _ => None,
    });
    found.expect("a row in the list")
}

/// AC-1: by the menu over a line, and on its mark.
#[gpui::test]
fn ac_1_a_line_is_pinned_and_unpinned_with_the_mouse(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = printed(300, cx);
    scroll_up(100, &shell, cx);
    let row = top(&shell, cx) + 7;
    let at = cell(7, 3, &shell, cx);
    mouse(cx, at, MouseButton::Right);
    assert!(items(&shell, cx).contains(&MenuItem::PinLine(id(1), row)));
    choose("Pin this line", cx);
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, row)]);
    // An agent comes and goes.
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    fake.stage(&[]);
    fake.show(cx);
    let place = marks(&shell, cx)[0].2;
    scroll_up(0, &shell, cx);
    mouse(cx, place.center(), MouseButton::Left);
    assert_eq!(first(&shell, cx), format!("order {row} was sent"));
    mouse(cx, place.center(), MouseButton::Right);
    assert_eq!(items(&shell, cx), [MenuItem::PinLine(id(1), row)]);
    choose("Unpin this line", cx);
    assert_eq!(kinds(&shell, cx), []);
    // And in the menu over the line itself.
    for (words, count) in [("Pin this line", 1), ("Unpin this line", 0)] {
        let at = cell(4, 60, &shell, cx);
        mouse(cx, at, MouseButton::Right);
        choose(words, cx);
        assert_eq!(kinds(&shell, cx).len(), count);
    }
}

/// AC-1: the selected line, or the first in sight, or the mark somebody went to.
#[gpui::test]
fn ac_1_a_line_is_pinned_and_unpinned_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = printed(300, cx);
    fake.typed(1);
    let end = top(&shell, cx);
    select((9, 2), (11, 5), &shell, cx);
    press(cx, "ctrl-shift-h");
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, end + 9)]);
    assert_eq!(offered(Command::PinLine, &shell, cx).as_deref(), Some("Unpin this line"));
    press(cx, "ctrl-shift-h");
    assert_eq!(kinds(&shell, cx), []);
    select((9, 2), (11, 5), &shell, cx);
    press(cx, "ctrl-shift-h");
    scroll_up(120, &shell, cx);
    assert_eq!(offered(Command::PinLine, &shell, cx).as_deref(), Some("Pin this line"));
    let up = top(&shell, cx);
    press(cx, "ctrl-shift-h");
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, up), (Kind::Pin, end + 9)]);
    // The second in the list stands in the middle of the last page. Gone to, it is the one meant.
    run(Command::Places, &shell, cx);
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(top(&shell, cx), end);
    press(cx, "ctrl-shift-h");
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, up)]);
    assert_eq!(fake.typed(1), "", "the program hears nothing");
}

/// AC-2.
#[gpui::test]
fn ac_2_a_line_without_words_gives_the_next_one(cx: &mut TestAppContext) {
    let (fake, shell, cx) = printed(0, cx);
    assert_eq!(offered(Command::PinLine, &shell, cx), None);
    press(cx, "ctrl-shift-h");
    let at = cell(3, 3, &shell, cx);
    mouse(cx, at, MouseButton::Right);
    assert!(!items(&shell, cx).iter().any(|item| matches!(item, MenuItem::PinLine(..) | MenuItem::Places(..))));
    press(cx, "escape");
    print(&fake, 1, "\r\n────\r\none\r\n\r\n────\r\n", cx);
    for row in [0, 1, 2, 4, 9] {
        let at = cell(row, 3, &shell, cx);
        mouse(cx, at, MouseButton::Right);
        assert!(items(&shell, cx).contains(&MenuItem::PinLine(id(1), 2)), "row {row}");
        press(cx, "escape");
    }
}

/// AC-3: with the right button, by key and by command.
#[gpui::test]
fn ac_3_every_way_of_copying_leaves_a_mark(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = printed(300, cx);
    let end = top(&shell, cx);
    select((3, 6), (3, 8), &shell, cx);
    let at = cell(3, 7, &shell, cx);
    mouse(cx, at, MouseButton::Right);
    select((5, 0), (6, 4), &shell, cx);
    press(cx, "ctrl-shift-c");
    select((8, 0), (8, 4), &shell, cx);
    run(Command::Copy, &shell, cx);
    assert_eq!(kinds(&shell, cx), [3, 5, 8].map(|row| (Kind::Copy, end + row)));
    assert_eq!(text_of(Kind::Copy, end + 3, &shell, cx), (end + 3).to_string());
    assert_eq!(text_of(Kind::Copy, end + 5, &shell, cx), format!("order {} was sent order", end + 5));
    for row in 10..15 {
        select((row, 0), (row, 4), &shell, cx);
        run(Command::Copy, &shell, cx);
    }
    assert_eq!(kinds(&shell, cx).len(), COPIES);
    // Turned off they go, and none come; pins stay.
    run(Command::PinLine, &shell, cx);
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |settings| settings.copy_marks = false));
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, end)]);
    select((5, 0), (6, 4), &shell, cx);
    run(Command::Copy, &shell, cx);
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, end)]);
    fake.show(cx);
    assert!(!fake.kept().copy_marks);
}

/// AC-4: the window is made smaller and larger, and much is printed.
#[gpui::test]
fn ac_4_marks_lead_to_their_lines_in_windows_of_every_size(cx: &mut TestAppContext) {
    let (fake, shell, cx) = printed(300, cx);
    let end = top(&shell, cx);
    run(Command::PinLine, &shell, cx);
    select((5, 0), (5, 4), &shell, cx);
    run(Command::Copy, &shell, cx);
    scroll_up(200, &shell, cx);
    run(Command::PinLine, &shell, cx);
    let rows = [end - 200, end, end + 5];
    for (n, (wide, high)) in [(1400., 420.), (1000., 640.), (1900., 1000.), (1400., 800.)].into_iter().enumerate() {
        cx.simulate_resize(size(px(wide), px(high)));
        cx.run_until_parked();
        print(&fake, 1, &orders(300 + n * 100..400 + n * 100), cx);
        let all = marks(&shell, cx);
        assert_eq!(all.iter().map(|(_, row, _)| *row).collect::<Vec<_>>(), rows, "{wide}x{high}");
        let pane = view(&shell, cx, |view| view.bounds);
        for (kind, row, place) in all {
            assert!(place.left() >= pane.right() && place.top() >= pane.top() && place.bottom() <= pane.bottom());
            let name = if kind == Kind::Pin { "pin" } else { "copy" };
            let drawn = cx.debug_bounds(format!("{name} {row}").leak()).expect("a mark");
            assert!((drawn.top() - place.top()).abs() < px(1.) && drawn.left() == place.left(), "{wide}x{high}");
            mouse(cx, place.center(), MouseButton::Left);
            assert_eq!(first(&shell, cx), format!("order {row} was sent"), "{wide}x{high}");
        }
        scroll_up(0, &shell, cx);
    }
}

/// `marks-1` 3.3: they wait while another tab or another workspace is in front.
#[gpui::test]
fn they_are_there_again_when_the_terminal_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_as(Lang::En, cx, |fake| {
        let mut api = tab_with(1);
        let pane = api.new_tab("");
        api.assign(pane, weavr_types::SessionId::parse(&id(2)).unwrap());
        api.active_tab = 0;
        fake.layouts[0].1 = api;
    });
    print(&fake, 1, &orders(0..300), cx);
    run(Command::PinLine, &shell, cx);
    select((5, 0), (5, 4), &shell, cx);
    run(Command::Copy, &shell, cx);
    let before = kinds(&shell, cx);
    assert_eq!(before.len(), 2);
    for other in [2, 3] {
        for to in [other, 1] {
            shell.update_in(cx, |s, window, cx| s.go_to(&id(to), window, cx));
            fake.show(cx);
            assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(to)));
        }
        assert_eq!(kinds(&shell, cx), before, "after {other}");
    }
}

/// AC-6.
#[gpui::test]
fn ac_6_a_program_that_fills_the_screen_hides_them_until_it_goes(cx: &mut TestAppContext) {
    let (fake, shell, cx) = printed(300, cx);
    run(Command::PinLine, &shell, cx);
    let before = kinds(&shell, cx);
    print(&fake, 1, "\x1b[?1049h\x1b[Hfull of words", cx);
    assert_eq!(kinds(&shell, cx), []);
    assert_eq!((offered(Command::PinLine, &shell, cx), offered(Command::Places, &shell, cx)), (None, None));
    select((0, 0), (0, 3), &shell, cx);
    run(Command::Copy, &shell, cx);
    press(cx, "ctrl-shift-h");
    print(&fake, 1, "\x1b[?1049l", cx);
    assert_eq!(kinds(&shell, cx), before);
    print(&fake, 1, "\x1b[2J\x1b[3J\x1b[H", cx);
    assert_eq!(kinds(&shell, cx), [], "the history was thrown away");
}

/// AC-7: a low pane.
#[gpui::test]
fn ac_7_every_pin_has_a_mark_that_can_be_pressed(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = printed(1000, cx);
    cx.simulate_resize(size(px(1000.), px(420.)));
    let room = view(&shell, cx, |view| (f32::from(view.bounds.size.height) / 6.) as usize);
    let pins = room - 2;
    for n in 0..pins {
        scroll_up(300 + n, &shell, cx);
        run(Command::PinLine, &shell, cx);
    }
    scroll_up(0, &shell, cx);
    let end = top(&shell, cx);
    for row in 0..4 {
        select((row, 0), (row, 4), &shell, cx);
        run(Command::Copy, &shell, cx);
    }
    let all = marks(&shell, cx);
    let count = |kind| all.iter().filter(|mark| mark.0 == kind).count();
    assert_eq!((count(Kind::Pin), count(Kind::Copy)), (pins, 2));
    for (_, row, place) in &all {
        assert!(place.size.height >= px(5.9), "{place:?}");
        mouse(cx, place.center(), MouseButton::Left);
        // Those on the last page cannot be brought further up.
        assert_eq!(top(&shell, cx), *row.min(&end));
    }
    run(Command::Places, &shell, cx);
    assert_eq!(items(&shell, cx).len(), pins + 4, "the list has all of them");
}

/// AC-9: before anything went by there is no bar, and the press is still nobody else's.
#[gpui::test]
fn ac_9_a_short_terminal_shows_its_pins_beside_the_lines(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = printed(9, cx);
    piece(&fake, 1, "\x1b[?1000h\x1b[?1006h");
    assert_eq!(cx.debug_bounds("history"), None);
    let at = cell(5, 3, &shell, cx);
    mouse(cx, at, MouseButton::Right);
    choose("Pin this line", cx);
    let (_, row, place) = marks(&shell, cx)[0];
    let line = cell(5, 0, &shell, cx).y;
    assert!(cx.debug_bounds("edge pin 5").is_some(), "the thumb does not touch it");
    assert!(row == 5 && (place.center().y - line).abs() < px(12.), "{place:?} beside {line:?}");
    fake.typed(1);
    shell.update_in(cx, |s, window, cx| window.focus(&s.views[&id(2)].0.read(cx).focus.clone(), cx));
    mouse(cx, place.center(), MouseButton::Left);
    assert_eq!(fake.typed(1), "", "the program asked for the mouse");
    assert!(shell.update_in(cx, |s, window, cx| s.views[&id(2)].0.read(cx).focus.is_focused(window)));
    mouse(cx, place.center(), MouseButton::Right);
    assert_eq!(items(&shell, cx), [MenuItem::PinLine(id(1), 5)]);
}

/// AC-9.
#[gpui::test]
fn ac_9_card_list_and_screen_reader_say_what_it_is(cx: &mut TestAppContext) {
    let both = [
        (Lang::En, ["Pinned line", "Copied text"], "Pins and copies…", "Marks for copied text"),
        (Lang::Tr, ["İşaretli satır", "Kopyalanan metin"], "İşaretler ve kopyalar…", "Kopyalanan metin için işaret"),
    ];
    for (lang, names, list, setting) in both {
        let (_fake, shell, cx) = printed_in(lang, 300, cx);
        assert_eq!(offered(Command::Places, &shell, cx), None, "there are none");
        let end = top(&shell, cx);
        run(Command::PinLine, &shell, cx);
        select((8, 0), (8, 4), &shell, cx);
        run(Command::PinLine, &shell, cx);
        for row in [6, 4] {
            select((row, 0), (row, 4), &shell, cx);
            run(Command::Copy, &shell, cx);
        }
        for (kind, row, place) in marks(&shell, cx) {
            let (card, name) = if kind == Kind::Pin { ("pin card", names[0]) } else { ("copy card", names[1]) };
            assert_eq!(cx.debug_bounds(card), None);
            cx.simulate_mouse_move(place.center(), None, Modifiers::default());
            cx.run_until_parked();
            let seen = cx.debug_bounds(card).expect("a card");
            assert!(seen.right() <= place.left(), "{seen:?}");
            let text = if kind == Kind::Pin { format!("order {row} was sent") } else { "order".to_owned() };
            assert_eq!(text_of(kind, row, &shell, cx), text);
            cx.simulate_mouse_move(point(px(500.), px(300.)), None, Modifiers::default());
            cx.simulate_accessibility_activation();
            for _ in 0..2 {
                shell.update(cx, |_, cx| cx.notify());
                cx.run_until_parked();
            }
            let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("no tree");
            assert!(tree.contains(&format!("{name}: {text}")), "{name}: {text}");
        }
        // Pins from top to bottom, then the newest copy.
        assert!(offered(Command::Places, &shell, cx).as_deref() == Some(list));
        run(Command::Places, &shell, cx);
        let rows = items(&shell, cx).into_iter().map(|item| match item {
            MenuItem::Place(_, kind, row, _) => (kind, row),
            other => panic!("{other:?}"),
        });
        let rows = rows.collect::<Vec<_>>();
        assert_eq!(rows, [(Kind::Pin, end), (Kind::Pin, end + 8), (Kind::Copy, end + 4), (Kind::Copy, end + 6)]);
        press(cx, "escape");
        shell.update_in(cx, |s, window, cx| s.open_settings_page(weavr_app::ui::overlay::Page::Terminals, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(format!("words {setting}").leak()).is_some(), "{setting}");
    }
}

/// What a program that ended left behind can be pinned as well.
#[gpui::test]
fn a_line_of_a_program_that_ended_can_be_pinned(cx: &mut TestAppContext) {
    let (fake, shell, cx) = printed(300, cx);
    end(&fake, 1, End::Exited(Some(1)));
    cx.run_until_parked();
    scroll_up(100, &shell, cx);
    let row = top(&shell, cx);
    press(cx, "ctrl-shift-h");
    assert_eq!(kinds(&shell, cx), [(Kind::Pin, row)]);
}
