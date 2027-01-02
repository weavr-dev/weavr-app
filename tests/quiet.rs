//! What much output costs, and what nothing at all does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use gpui::{TestAppContext, WindowVisibility};
use support::*;
use weavr_app::ui::terminal::{DRAW_EVERY, DRAW_IN_USE};

const PIECE: Duration = Duration::from_millis(1);

/// Counts how often a terminal asks to be drawn.
fn drawn(n: u8, shell: &gpui::Entity<weavr_app::ui::shell::Shell>, cx: &mut gpui::VisualTestContext) -> Rc<Cell<u32>> {
    let count = Rc::new(Cell::new(0));
    let view = shell.read_with(cx, |s, _| s.views[&id(n)].0.clone());
    let counted = count.clone();
    cx.update(|_, cx| cx.observe(&view, move |_, _| counted.set(counted.get() + 1)).detach());
    count
}

/// A program that prints without a pause leaves the computer to others: it is drawn ten times
/// a second, not for each piece.
#[gpui::test]
fn a_flood_is_drawn_now_and_then(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let (one, two) = (drawn(1, &shell, cx), drawn(2, &shell, cx));
    piece(&fake, 1, "first");
    cx.run_until_parked();
    assert_eq!(one.get(), 1, "the first one at once");
    for _ in 0..330 {
        piece(&fake, 1, "more\r\n");
        piece(&fake, 2, "more\r\n");
        cx.executor().advance_clock(PIECE);
        cx.run_until_parked();
    }
    for count in [&one, &two] {
        assert!((3..=5).contains(&count.get()), "{} times in 330 ms", count.get());
    }
    piece(&fake, 1, "the end");
    let before = one.get();
    cx.executor().advance_clock(DRAW_EVERY);
    cx.run_until_parked();
    assert!(one.get() > before, "the last piece is seen");
}

/// Where somebody types or turns the wheel it is drawn thirty times a second for a while, also if that
/// begins while output waits.
#[gpui::test]
fn a_terminal_in_use_is_drawn_more_often(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let one = drawn(1, &shell, cx);
    let flood = |ms: u32, cx: &mut gpui::VisualTestContext| {
        let before = one.get();
        for _ in 0..ms {
            piece(&fake, 1, "more\r\n");
            cx.executor().advance_clock(PIECE);
            cx.run_until_parked();
        }
        one.get() - before
    };
    assert!((3..=5).contains(&flood(330, cx)));
    // The program takes the mouse, as those of agents do.
    piece(&fake, 1, "\x1b[?1000h\x1b[?1006h");
    flood(110, cx);
    let place = shell.read_with(cx, |s, cx| s.views[&id(1)].0.read(cx).place().0);
    let delta = gpui::ScrollDelta::Lines(gpui::point(0., 1.));
    let position = place + gpui::point(gpui::px(20.), gpui::px(20.));
    piece(&fake, 1, "it waits");
    cx.run_until_parked();
    cx.simulate_event(gpui::ScrollEvent { position, delta, ..Default::default() });
    let before = one.get();
    cx.executor().advance_clock(DRAW_IN_USE);
    cx.run_until_parked();
    assert!(one.get() > before, "it does not wait for the rest");
    // The first tenth is left out: a view may be drawn for the wheel itself.
    flood(100, cx);
    let often = flood(330, cx);
    assert!((9..=12).contains(&often), "{often} times in 330 ms");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!((3..=5).contains(&flood(330, cx)));
}

/// What somebody types is seen at once, whatever another terminal prints.
#[gpui::test]
fn typing_is_never_held_up(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let one = drawn(1, &shell, cx);
    for letter in ["l", "s"] {
        piece(&fake, 2, "more\r\n");
        cx.run_until_parked();
        cx.simulate_input(letter);
        let before = one.get();
        piece(&fake, 1, letter);
        cx.run_until_parked();
        assert!(one.get() > before);
    }
}

/// A window that is not in front is drawn seldom, and whatever came while it was not is drawn at
/// once when it is.
#[gpui::test]
fn a_window_that_is_not_in_front_is_drawn_seldom(cx: &mut TestAppContext) {
    let (fake, shell, cx) = at_work(cx);
    let one = drawn(1, &shell, cx);
    piece(&fake, 1, "the first one sets the clock");
    cx.run_until_parked();
    cx.deactivate_window();
    cx.run_until_parked();
    let before = one.get();
    for _ in 0..330 {
        piece(&fake, 1, "more\r\n");
        cx.executor().advance_clock(PIECE);
        cx.run_until_parked();
    }
    assert_eq!(one.get(), before, "nobody has the window in front of them");
    cx.update(|window, _| window.activate_window());
    cx.executor().advance_clock(DRAW_IN_USE);
    cx.run_until_parked();
    assert!(one.get() > before, "what came is drawn at once");
}

/// Nobody sees a minimised window: nothing is drawn, the service is asked less often, and all of
/// it is there when the window comes back.
#[gpui::test]
fn a_hidden_window_rests(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.update(|_, cx| cx.set_app_identity("test", "Test"));
    let pace = fake.ends.pace.clone();
    let pace = move || Duration::from_millis(pace.load(Relaxed));
    assert_eq!(pace(), Duration::from_secs(1));
    let one = drawn(1, &shell, cx);
    while fake.ends.wake.try_recv().is_ok() {}
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.run_until_parked();
    assert_eq!(pace(), Duration::from_secs(5));
    assert_eq!(fake.ends.wake.try_recv(), Ok(false), "it stops counting as one that shows the sign now");
    let before = one.get();
    piece(&fake, 1, "news");
    cx.executor().advance_clock(DRAW_EVERY);
    cx.run_until_parked();
    assert_eq!(one.get(), before);
    // Windows is asked to tell that an agent waits, though the toolkit still calls the window active.
    assert!(cx.update(|window, _| window.is_window_active()));
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    fake.stage(&[(1, "waiting")]);
    fake.show(cx);
    fake.show(cx);
    let told: Vec<String> = cx.shown_system_notifications().iter().map(|n| n.tag.to_string()).collect();
    assert_eq!(told, [id(1)]);
    shell.read_with(cx, |s, _| assert!(s.terminals.iter().any(|t| t.mark == Some(weavr_app_model::watch::Mark::Waiting))));
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.run_until_parked();
    assert!(cx.dismissed_system_notifications().iter().any(|tag| *tag == id(1)), "seen now");
    assert_eq!(pace(), Duration::from_secs(1));
    assert_eq!(fake.ends.wake.try_recv(), Ok(false), "looks at once, and starts no service that was stopped");
    cx.deactivate_window();
    cx.run_until_parked();
    assert_eq!(pace(), Duration::from_secs(2));
}
