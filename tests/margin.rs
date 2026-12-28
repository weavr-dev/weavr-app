//! The margin at the left of a terminal, with a sign beside each pinned line and each prompt, and
//! the light on the line somebody went to (`marks-1` 3.6, 3.7).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::ui::margin::WIDTH;
use weavr_app::ui::overlay::{MenuItem, Overlay};
use weavr_app::ui::shell::Shell;
use weavr_app::ui::terminal::TerminalView;
use weavr_app_model::keymap::Command;
use weavr_app_model::marks::Kind;
use weavr_app_model::text::Lang;

/// How somebody goes to a place.
type Way<'a> = &'a dyn Fn(&mut VisualTestContext);

const PROMPT: &str = "look at the refunds table";

fn print(fake: &Fake, text: &str, cx: &mut VisualTestContext) {
    piece(fake, 1, text);
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    cx.run_until_parked();
    cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
    cx.run_until_parked();
}

fn orders(range: std::ops::Range<usize>) -> String {
    range.map(|n| format!("order {n} was sent\r\n")).collect()
}

fn sent(text: &str) -> String {
    format!("\x1b[48;5;237m❯ {text}\x1b[K\x1b[m\r\n")
}

/// An agent whose prompt stands in row 100, with much before and after it.
fn asked(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_in(Lang::En, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.stage(&[(1, "working")]);
    fake.look.agents.as_mut().unwrap()[0].name = "Claude Code".into();
    fake.show(cx);
    print(&fake, &(orders(0..100) + &sent(PROMPT) + &orders(101..300)), cx);
    (fake, shell, cx)
}

fn view<R>(shell: &Entity<Shell>, cx: &mut VisualTestContext, read: impl FnOnce(&TerminalView) -> R) -> R {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| read(s.views[&id(1)].0.read(cx)))
}

fn signs(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(Kind, usize)> {
    view(shell, cx, TerminalView::signs)
}

fn light(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(Kind, usize)> {
    cx.run_until_parked();
    let now = cx.executor().now();
    view(shell, cx, |view| view.light(now, false).map(|(kind, row, _)| (kind, row)))
}

fn top(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    view(shell, cx, |view| {
        let up = view.scrolled();
        view.screen.gone() + view.screen().screen().scrollback_len() - up
    })
}

/// Scrolls so that `row` is the first in sight.
fn scroll_to(row: usize, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let up = view(shell, cx, |view| view.screen.gone() + view.screen().screen().scrollback_len()) - row;
    shell.update(cx, |s, cx| {
        s.views[&id(1)].0.update(cx, |view, cx| {
            view.screen().screen_mut().set_scrollback(up);
            view.scrolled_away(cx);
        })
    });
    cx.run_until_parked();
}

fn run(command: Command, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(command, window, cx));
    cx.run_until_parked();
}

fn press_at(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, button, Modifiers::default());
    cx.simulate_mouse_up(at, button, Modifiers::default());
    cx.run_until_parked();
}

fn drawn(kind: &str, row: usize, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(format!("sign {kind} {row}").leak())
}

fn items(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<MenuItem> {
    shell.read_with(cx, |s, _| match &s.overlay {
        Some(Overlay::Menu { items, .. }) => items.clone(),
        _ => Vec::new(),
    })
}

/// AC-11: a terminal without an agent and without marks has it, too, and keeps its width.
#[gpui::test]
fn ac_11_text_begins_behind_the_margin_and_never_moves(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_in(Lang::En, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    cx.run_until_parked();
    let edge = cx.debug_bounds("column").expect("the list").right();
    let measure = |cx: &mut VisualTestContext| view(&shell, cx, |view| (view.bounds, view.grid));
    let before = measure(cx);
    let margin = before.0.left() - edge;
    assert!((WIDTH..=WIDTH + px(2.)).contains(&margin), "{margin:?}, with a line between them");
    print(&fake, &orders(0..100), cx);
    run(Command::PinLine, &shell, cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    assert_eq!(measure(cx), before);
    // The first letter is where it is drawn, and a press beside it means the first column.
    let (from, one) = view(&shell, cx, TerminalView::place);
    for x in [2., f32::from(WIDTH) + 1.] {
        let start = point(from.x - WIDTH + px(x), from.y + one.height * 2.5);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + point(one.width * 4.5, one.height * 2.5), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(from + point(one.width * 4.5, one.height * 2.5), MouseButton::Left, Modifiers::default());
        run(Command::Copy, &shell, cx);
        assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("order"), "{x}");
    }
}

/// AC-12: beside their lines, wherever these are in sight.
#[gpui::test]
fn ac_12_pins_and_prompts_have_a_sign_beside_their_line(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    assert_eq!(signs(&shell, cx), [], "both are out of sight");
    scroll_to(103, &shell, cx);
    run(Command::PinLine, &shell, cx);
    for (wide, high) in [(1400., 800.), (1000., 500.), (1700., 900.)] {
        cx.simulate_resize(size(px(wide), px(high)));
        // The prompts are read again, at most twice a second.
        cx.run_until_parked();
        cx.executor().advance_clock(weavr_app::earlier::AGAIN_AFTER);
        for first in [95, 100, 98] {
            scroll_to(first, &shell, cx);
            assert_eq!(signs(&shell, cx), [(Kind::Prompt, 100), (Kind::Pin, 103)], "{wide}x{high} from {first}");
            let (from, one) = view(&shell, cx, TerminalView::place);
            for (kind, row) in [("prompt", 100), ("pin", 103)] {
                let sign = drawn(kind, row, cx).expect("a sign");
                let line = from.y + one.height * ((row - first) as f32 + 0.5);
                assert!((sign.center().y - line).abs() < px(1.), "{kind}: {sign:?} beside {line:?}");
                assert!(sign.right() <= from.x && sign.left() >= from.x - WIDTH, "{kind}: {sign:?}");
            }
        }
        scroll_to(101, &shell, cx);
        assert_eq!(signs(&shell, cx), [(Kind::Pin, 103)], "{wide}x{high}");
        assert_eq!(drawn("prompt", 100, cx), None);
    }
}

/// AC-12: a prompt that was pinned has the pin; the menu of a sign takes it away and puts it back.
#[gpui::test]
fn ac_12_a_sign_opens_the_menu_of_its_mark(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    piece(&fake, 1, "\x1b[?1000h\x1b[?1006h");
    scroll_to(98, &shell, cx);
    fake.typed(1);
    for (button, before, after, words) in
        [(MouseButton::Left, "prompt", Kind::Pin, "Pin this line"), (MouseButton::Right, "pin", Kind::Prompt, "Unpin this line")]
    {
        let at = drawn(before, 100, cx).expect("a sign").center();
        press_at(cx, at, button);
        assert_eq!(items(&shell, cx), [MenuItem::PinLine(id(1), 100)]);
        let row = cx.debug_bounds(format!("cut {words}").leak()).expect("a row of the menu");
        cx.simulate_click(row.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(signs(&shell, cx), [(after, 100)]);
    }
    assert_eq!(fake.typed(1), "", "the program asked for the mouse");
}

/// AC-12, D-2: the agent draws its screen anew, and the app has not looked again yet.
#[gpui::test]
fn ac_12_none_stands_beside_other_words(cx: &mut TestAppContext) {
    let (fake, shell, cx) = asked(cx);
    print(&fake, &sent("which index is missing"), cx);
    let end = top(&shell, cx);
    let rows = signs(&shell, cx);
    let (Kind::Prompt, prompt) = rows[0] else { panic!("{rows:?}") };
    scroll_to(end, &shell, cx);
    run(Command::PinLine, &shell, cx);
    assert_eq!(signs(&shell, cx), [(Kind::Pin, end), (Kind::Prompt, prompt)]);
    piece(&fake, 1, "\x1b[H\x1b[Jother words\r\nand more of them\r\n");
    cx.executor().advance_clock(weavr_app::ui::terminal::DRAW_EVERY);
    assert_eq!(signs(&shell, cx), []);
    print(&fake, "\x1b[?1049h\x1b[Hfull of words", cx);
    assert_eq!(signs(&shell, cx), []);
}

/// AC-13: by mark, by key and from the list.
#[gpui::test]
fn ac_13_the_line_somebody_went_to_lights_up_once(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = asked(cx);
    scroll_to(150, &shell, cx);
    run(Command::PinLine, &shell, cx);
    scroll_to(250, &shell, cx);
    assert_eq!(light(&shell, cx), None, "scrolling and pinning light nothing");
    let marks = view(&shell, cx, TerminalView::marks);
    let place = |kind| marks.iter().find(|mark| mark.0 == kind).unwrap().2.center();
    let ways: [(Way<'_>, (Kind, usize)); 4] = [
        (&|cx| press_at(cx, place(Kind::Pin), MouseButton::Left), (Kind::Pin, 150)),
        (&|cx| press_at(cx, place(Kind::Prompt), MouseButton::Left), (Kind::Prompt, 100)),
        (&|cx| run(Command::EarlierPrompt, &shell, cx), (Kind::Prompt, 100)),
        (
            &|cx| {
                run(Command::Places, &shell, cx);
                press(cx, "enter");
            },
            (Kind::Pin, 150),
        ),
    ];
    for (way, line) in ways {
        way(cx);
        assert_eq!(light(&shell, cx), Some(line));
        // It stays on its line.
        scroll_to(line.1 - 5, &shell, cx);
        assert_eq!(light(&shell, cx), Some(line));
        cx.executor().advance_clock(Duration::from_secs(2));
        assert_eq!(light(&shell, cx), None);
        scroll_to(250, &shell, cx);
        assert_eq!(light(&shell, cx), None, "not again");
    }
}
