//! What this window does for notices on its owner's phones (`notify-1`): it says when somebody uses
//! it, and it has the switch. With a made-up service; the time is the test's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{
    Entity, Modifiers, MouseMoveEvent, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
    WindowVisibility, point, px,
};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::here::WANTS_TO_KNOW;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::here::EVERY;
use weavr_app_model::text::Lang;
use weavr_client::{RemoteStatus, Request};

fn told(fake: &mut Fake, cx: &mut VisualTestContext) -> usize {
    fake.run(cx);
    let before = fake.count(|r| matches!(r, Request::PersonHere));
    fake.asked.retain(|r| !matches!(r, Request::PersonHere));
    before
}

type Act = fn(&mut VisualTestContext);

fn at(x: f32) -> Point<Pixels> {
    point(px(x), px(400.))
}

/// The system says where the pointer is.
fn pointer(cx: &mut VisualTestContext, x: f32) {
    cx.simulate_event(MouseMoveEvent { position: at(x), pressed_button: None, modifiers: Modifiers::default() });
}

/// At work for a while, with the pointer at 700; what was said until then is forgotten.
fn quiet(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    pointer(cx, 700.);
    cx.executor().advance_clock(EVERY);
    told(&mut fake, cx);
    (fake, shell, cx)
}

#[gpui::test]
fn every_use_of_the_window_is_told(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = quiet(cx);
    let uses: [(&str, Act); 5] = [
        ("a key", |cx| cx.simulate_keystrokes("a")),
        ("a command", |cx| cx.simulate_keystrokes("f1")),
        ("the pointer", |cx| pointer(cx, 500.)),
        ("a click", |cx| cx.simulate_click(at(500.), Modifiers::default())),
        ("the wheel", |cx| {
            let delta = ScrollDelta::Lines(point(0., 1.));
            cx.simulate_event(ScrollEvent { position: at(500.), delta, ..Default::default() });
        }),
    ];
    for (what, act) in uses {
        act(cx);
        assert_eq!(told(&mut fake, cx), 1, "{what}");
        cx.executor().advance_clock(EVERY);
    }
    // Also over something that lies over the whole window.
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    told(&mut fake, cx);
    pointer(cx, 600.);
    assert_eq!(told(&mut fake, cx), 1);
}

#[gpui::test]
fn it_is_told_at_most_every_twenty_seconds_and_not_by_a_timer(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    let mut all = 0;
    for second in 0..60 {
        cx.simulate_keystrokes("a");
        pointer(cx, 300. + second as f32);
        all += told(&mut fake, cx);
        cx.executor().advance_clock(Duration::from_secs(1));
    }
    assert_eq!(all, 3);
    for _ in 0..30 {
        cx.executor().advance_clock(EVERY);
        assert_eq!(told(&mut fake, cx), 0, "nobody did anything");
    }
}

/// The desk without its owner: agents write, the window is drawn again, and Windows repeats where
/// the pointer is.
#[gpui::test]
fn a_window_that_only_shows_something_says_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = quiet(cx);
    for n in 0..5 {
        fake.attached[0].screen.feed(b"more\r\n");
        let _ = fake.attached[0].dirty.send(());
        fake.stage(&[(1, if n % 2 == 0 { "working" } else { "waiting" })]);
        fake.show(cx);
        shell.update(cx, |_, cx| cx.notify());
        pointer(cx, 700.);
        cx.executor().advance_clock(EVERY);
    }
    assert_eq!(told(&mut fake, cx), 0);
}

#[gpui::test]
fn only_the_window_in_front_says_it_and_so_does_coming_there(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    cx.deactivate_window();
    pointer(cx, 500.);
    assert_eq!(told(&mut fake, cx), 0, "the pointer only passes over it");
    cx.executor().advance_clock(EVERY);
    cx.update(|window, _| window.activate_window());
    assert_eq!(told(&mut fake, cx), 1, "it came to the front");
    cx.executor().advance_clock(EVERY);
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    pointer(cx, 400.);
    assert_eq!(told(&mut fake, cx), 0, "minimised");
}

#[gpui::test]
fn an_older_service_and_one_that_is_gone_are_not_told(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    fake.look.contract = WANTS_TO_KNOW - 1;
    fake.show(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 0);
    fake.look.contract = WANTS_TO_KNOW;
    fake.show(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 1);
    cx.executor().advance_clock(EVERY);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 0);
}

const SWITCH: &str = "switch Tell my phones when an agent has finished";

fn page(notices: Option<bool>, on: bool, cx: &mut TestAppContext) -> (Fake, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { on, notices, ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    fake.run(cx);
    (fake, cx)
}

fn flip(fake: &mut Fake, cx: &mut VisualTestContext) {
    read_it(cx);
    let place = cx.debug_bounds(SWITCH).expect("the switch").center();
    // The second one was not meant for what the first one led to.
    for _ in 0..2 {
        cx.simulate_click(place, Modifiers::default());
        fake.run(cx);
        fake.show(cx);
    }
}

fn changes(fake: &Fake) -> Vec<bool> {
    let one = |r: &Request| if let Request::RemoteNotices { on } = r { Some(*on) } else { None };
    fake.asked.iter().filter_map(one).collect()
}

/// It does not depend on remote access, and is not there for a service from before it.
#[gpui::test]
fn the_switch_is_on_the_page_about_remote_access(cx: &mut TestAppContext) {
    for remote in [false, true] {
        let (mut fake, cx) = page(Some(true), remote, cx);
        flip(&mut fake, cx);
        assert_eq!(changes(&fake), [false]);
        flip(&mut fake, cx);
        assert_eq!(changes(&fake), [false, true]);
    }
    let (_, cx) = page(None, true, cx);
    assert!(cx.debug_bounds(SWITCH).is_none());
}

#[gpui::test]
fn what_was_not_saved_is_said_in_words(cx: &mut TestAppContext) {
    let said = [
        ("remote_notices_failed", "Nothing was changed, for it could not be saved. Check the free disk space and try again."),
        (
            "remote_notices_not_saved",
            "Your phones hear nothing now, but this could not be saved: after a restart they may hear again.",
        ),
    ];
    for (code, words) in said {
        let (mut fake, cx) = page(Some(true), true, cx);
        fake.refuse = Some(code);
        flip(&mut fake, cx);
        assert!(cx.debug_bounds(format!("words {words}").leak()).is_some(), "{code}");
    }
}

#[gpui::test]
fn the_switch_is_there_in_turkish_too(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work_as(Lang::Tr, cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { notices: Some(false), ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("switch Bir ajan bitince telefonlarıma haber ver").is_some());
}
