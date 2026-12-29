//! The switches for what starts when the owner of the computer signs in (`session-13`), with a
//! made-up system behind them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::sync::{Arc, Mutex};

use gpui::{Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::at_sign_in::{Here, System};
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::at_sign_in::{Found, Starts};
use weavr_app_model::text::{Lang, Texts};

const SERVICE: &str = "sign_in.service";
const WINDOW: &str = "sign_in.window";

struct Kept {
    /// `None`: it cannot be read.
    found: Option<Found>,
    /// It says nothing, and changes nothing.
    refuses: bool,
    written: Vec<Starts>,
}

/// It can be changed after the window has it, as another program does it.
#[derive(Clone)]
struct Made(Arc<Mutex<Kept>>);

impl Made {
    fn new(starts: Starts) -> Made {
        Made(Arc::new(Mutex::new(Kept { found: Some(Found { starts, off: false }), refuses: false, written: Vec::new() })))
    }

    fn change(&self, change: impl FnOnce(&mut Kept)) {
        change(&mut self.0.lock().unwrap());
    }

    fn written(&self) -> Vec<Starts> {
        self.0.lock().unwrap().written.clone()
    }
}

impl System for Made {
    fn read(&self) -> std::io::Result<Found> {
        self.0.lock().unwrap().found.ok_or_else(|| std::io::ErrorKind::PermissionDenied.into())
    }

    fn write(&self, starts: Starts) {
        let mut kept = self.0.lock().unwrap();
        kept.written.push(starts);
        if !kept.refuses
            && let Some(found) = &mut kept.found
        {
            found.starts = starts;
        }
    }
}

fn page_of(here: Here, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        s.sign_in.here = here;
        s.open_settings_page(Page::Terminals, window, cx);
    });
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn page<'a>(made: &Made, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    page_of(Here::Yes(Arc::new(made.clone())), cx)
}

fn is_there(what: &str, key: &str, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(format!("{what} {}", Texts::new(Lang::En).get(key)).leak()).is_some()
}

/// Whether both can be moved.
fn movable(cx: &mut VisualTestContext) -> (bool, bool) {
    [SERVICE, WINDOW]
        .map(|key| {
            let (can, cannot) = (is_there("switch", key, cx), is_there("fixed", key, cx));
            assert_ne!(can, cannot, "{key}");
            can
        })
        .into()
}

/// Whether both are on, as they are drawn.
fn on(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (bool, bool) {
    cx.run_until_parked();
    let shown = shell.read_with(cx, |s, _| s.sign_in.shown());
    (matches!(shown, Starts::Service | Starts::Window), shown == Starts::Window)
}

fn flip(key: &str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let name = Texts::new(Lang::En).get(key);
    // To the end of the page first: a press below what it shows would close the settings, and on a
    // Mac the texts are longer.
    let title = cx.debug_bounds(format!("words {}", Texts::new(Lang::En).get("sign_in.service")).leak()).expect("no page");
    let delta = ScrollDelta::Pixels(point(px(0.), px(-2000.)));
    cx.simulate_event(ScrollEvent { position: title.center(), delta, ..Default::default() });
    cx.run_until_parked();
    let place = ["switch", "fixed"].into_iter().find_map(|how| cx.debug_bounds(format!("{how} {name}").leak()));
    cx.simulate_click(place.expect("no switch").center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn ac_1_both_are_off_at_first_and_the_second_needs_the_first(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Nothing);
    let (_fake, shell, cx) = page(&made, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((false, false), (true, false)));
    flip(WINDOW, cx);
    assert_eq!(made.written(), []);
}

#[gpui::test]
fn ac_2_the_window_includes_the_service(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Nothing);
    let (_fake, shell, cx) = page(&made, cx);
    flip(SERVICE, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((true, false), (true, true)));
    flip(WINDOW, cx);
    assert_eq!(on(&shell, cx), (true, true));
    flip(WINDOW, cx);
    assert_eq!(on(&shell, cx), (true, false));
    flip(WINDOW, cx);
    flip(SERVICE, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((false, false), (true, false)));
    assert_eq!(made.written(), [Starts::Service, Starts::Window, Starts::Service, Starts::Window, Starts::Nothing]);
}

#[gpui::test]
fn ac_4_what_was_changed_elsewhere_is_seen(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Window);
    let (mut fake, shell, cx) = page(&made, cx);
    assert_eq!(on(&shell, cx), (true, true), "nothing of it is in our settings");
    made.change(|kept| kept.found = Some(Found::default()));
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    assert_eq!(on(&shell, cx), (false, false));
    // It turned under the pointer.
    flip(SERVICE, cx);
    assert_eq!(made.written(), []);
    read_it(cx);
    flip(SERVICE, cx);
    assert_eq!(made.written(), [Starts::Service]);
}

#[gpui::test]
fn ac_4_an_entry_for_another_copy_is_named_and_replaced(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Other);
    let (_fake, shell, cx) = page(&made, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((false, false), (true, false)));
    assert!(is_there("words", "sign_in.other", cx));
    flip(SERVICE, cx);
    assert_eq!((on(&shell, cx), made.written()), ((true, false), vec![Starts::Service]));
    assert!(!is_there("words", "sign_in.other", cx));
}

#[gpui::test]
fn ac_5_what_a_person_turned_off_in_windows_stays_off(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Window);
    made.change(|kept| kept.found = Some(Found { starts: Starts::Window, off: true }));
    let (mut fake, shell, cx) = page(&made, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((false, false), (false, false)));
    assert!(is_there("words", "sign_in.off", cx));
    flip(SERVICE, cx);
    flip(WINDOW, cx);
    assert_eq!(made.written(), []);
    assert!(click(cx, &Texts::new(Lang::En).get("sign_in.open_settings")));
    let settings = if cfg!(target_os = "macos") { "x-apple.systempreferences:" } else { "ms-settings:startupapps" };
    assert!(cx.opened_url().is_some_and(|url| url.starts_with(settings)));
    made.change(|kept| kept.found = Some(Found { starts: Starts::Window, off: false }));
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((true, true), (true, true)));
}

/// It was turned off there, and later the entry went: turning it on here says so at once.
#[gpui::test]
fn ac_5_turning_it_on_does_not_go_behind_the_back_of_windows(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Nothing);
    made.change(|kept| kept.found = Some(Found { starts: Starts::Nothing, off: true }));
    let (_fake, shell, cx) = page(&made, cx);
    assert!(!is_there("words", "sign_in.off", cx), "nothing is there to be off");
    flip(SERVICE, cx);
    assert_eq!((on(&shell, cx), movable(cx)), ((false, false), (false, false)));
    assert!(is_there("words", "sign_in.off", cx));
}

#[gpui::test]
fn ac_6_a_change_that_is_refused_goes_back_and_is_said(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Service);
    made.change(|kept| kept.refuses = true);
    let (_fake, shell, cx) = page(&made, cx);
    for (key, wanted) in [(WINDOW, Starts::Window), (SERVICE, Starts::Nothing)] {
        read_it(cx);
        flip(key, cx);
        assert_eq!((on(&shell, cx), made.written().last().copied()), ((true, false), Some(wanted)));
        assert!(is_there("words", "sign_in.failed", cx));
    }
    made.change(|kept| kept.refuses = false);
    read_it(cx);
    flip(WINDOW, cx);
    assert_eq!(on(&shell, cx), (true, true));
    assert!(!is_there("words", "sign_in.failed", cx));
}

#[gpui::test]
fn ac_6_what_cannot_be_read_cannot_be_changed(cx: &mut TestAppContext) {
    let made = Made::new(Starts::Nothing);
    made.change(|kept| kept.found = None);
    let (_fake, _, cx) = page(&made, cx);
    assert_eq!(movable(cx), (false, false));
    assert!(is_there("words", "sign_in.unreadable", cx));
    flip(SERVICE, cx);
    assert_eq!(made.written(), []);
}

#[gpui::test]
fn ac_7_a_copy_that_is_not_installed_says_why_it_cannot(cx: &mut TestAppContext) {
    let (_fake, _, cx) = page_of(Here::NotInstalled, cx);
    assert_eq!(movable(cx), (false, false));
    assert!(is_there("words", "sign_in.not_installed", cx));
}

#[gpui::test]
fn ac_9_where_the_system_has_no_such_entry_there_are_no_switches(cx: &mut TestAppContext) {
    let (_fake, _, cx) = page_of(Here::Nowhere, cx);
    for how in ["switch", "fixed"] {
        assert!(!is_there(how, SERVICE, cx) && !is_there(how, WINDOW, cx));
    }
}
