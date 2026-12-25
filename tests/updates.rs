//! The page of the settings about new versions: one button that says the next step, and the
//! restart that puts an installed version into use.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_client::{Request, UpdateView};
use weavr_types::Stage;

const LOOK: &str = "Check for updates";
const INSTALL: &str = "Download and install";
const RESTART: &str = "Restart Weavr now";
const AGAIN: &str = "Restart…";

fn page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    fake.run(cx);
}

/// The buttons for a next step that are there.
fn steps(cx: &mut VisualTestContext) -> Vec<&'static str> {
    cx.run_until_parked();
    let there = |label: &&str| cx.debug_bounds(format!("button {label}").leak()).is_some();
    [LOOK, INSTALL, RESTART, "Reopen Weavr"].into_iter().filter(there).collect()
}

fn newer(automatic: bool) -> UpdateView {
    UpdateView { automatic, running: "1.0.1+aaaaaaa".into(), ..UpdateView::default() }
}

fn installed(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    fake.newer = UpdateView { installed: Some("1.0.2+bbbbbbb".into()), ..newer(false) };
    page(fake, shell, cx);
}

fn stopped(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::StopDaemon))
}

fn asks(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Restart(_))))
}

#[gpui::test]
fn there_is_one_button_and_it_says_the_next_step(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = newer(false);
    page(&mut fake, &shell, cx);
    assert!(matches!(fake.asked.last(), Some(Request::UpdateStatus { look: false })), "opening the page asks nobody outside");
    assert_eq!(steps(cx), [LOOK]);

    fake.newer.available = Some("1.0.2+bbbbbbb".into());
    fake.newer.checked_at_ms = now_ms();
    assert!(click_seen(cx, LOOK));
    cx.run_until_parked();
    assert_eq!(steps(cx), [""; 0], "while it looks there is nothing to press");
    fake.run(cx);
    assert!(matches!(fake.asked.last(), Some(Request::UpdateStatus { look: true })));
    assert_eq!((steps(cx), fake.count(|r| matches!(r, Request::UpdateNow))), (vec![INSTALL], 0));
    // Two quick clicks on "Check for updates" do not install anything.
    assert!(click(cx, INSTALL));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::UpdateNow)), 0);

    assert!(click_seen(cx, INSTALL));
    fake.newer.available = None;
    fake.newer.installed = Some("1.0.2+bbbbbbb".into());
    fake.run(cx);
    assert_eq!((steps(cx), fake.count(|r| matches!(r, Request::UpdateNow))), (vec![RESTART], 1));
}

#[gpui::test]
fn with_automatic_updates_a_check_installs_what_it_finds(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = newer(true);
    page(&mut fake, &shell, cx);
    fake.newer.installed = Some("1.0.2+bbbbbbb".into());
    assert!(click_seen(cx, LOOK));
    fake.run(cx);
    assert_eq!((steps(cx), fake.count(|r| matches!(r, Request::UpdateNow))), (vec![RESTART], 1));
}

/// The service is up to date and the app is not.
#[gpui::test]
fn a_newer_app_alone_can_be_installed(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = UpdateView { app_available: Some("1.0.3+ccccccc".into()), checked_at_ms: now_ms(), ..newer(false) };
    page(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [LOOK], "only a look says so");
    assert!(click_seen(cx, LOOK));
    fake.run(cx);
    assert_eq!(steps(cx), [INSTALL]);
    assert!(cx.debug_bounds("words There is a newer app: 1.0.3").is_some());
}

/// Nothing ends for that, so nothing is asked.
#[gpui::test]
fn a_new_app_alone_only_opens_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.going = Some(vec![(1, "Claude Code", Some(Stage::Working))]);
    let started = Rc::new(Cell::new(0));
    let count = started.clone();
    fake.newer = newer(false);
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(move || {
            count.set(count.get() + 1);
            true
        }));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
        s.updates.aside = true;
    });
    page(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [RESTART]);
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    assert_eq!((started.get(), cx.windows().len(), stopped(&fake)), (1, 0, 0));
}

#[gpui::test]
fn a_restart_names_what_goes_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.going = Some(vec![(1, "Claude Code", Some(Stage::Working)), (3, "OpenCode", Some(Stage::Waiting))]);
    installed(&mut fake, &shell, cx);
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    for words in ["Restart Weavr?", "api: Claude Code is working.", "cart: OpenCode waits for your answer."] {
        assert!(cx.debug_bounds(format!("words {words}").leak()).is_some(), "{words}");
    }
    // The keyboard is on "Later", and that leads back.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((stopped(&fake), steps(cx)), (0, vec![RESTART]));

    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    assert!(click_seen(cx, "Restart now"));
    fake.run(cx);
    assert_eq!((stopped(&fake), steps(cx)), (1, vec![]));
}

#[gpui::test]
fn what_cannot_be_told_is_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.going = None;
    installed(&mut fake, &shell, cx);
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    assert!(asks(&shell, cx) && stopped(&fake) == 0);
}

/// The service is started again here, although it was stopped on purpose.
#[gpui::test]
fn the_new_service_comes_and_the_workspace_with_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    installed(&mut fake, &shell, cx);
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    assert_eq!((stopped(&fake), asks(&shell, cx)), (1, false), "nothing goes on: nothing is asked");
    // The old one still answers once.
    fake.show(cx);
    shell.read_with(cx, |s, _| assert!(s.is_restarting()));
    while fake.ends.wake.try_recv().is_ok() {}
    for _ in 0..2 {
        fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
        fake.run(cx);
        assert!(cx.debug_bounds("words Weavr is starting again…").is_some());
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
        assert_eq!(fake.ends.wake.try_recv(), Ok(true), "it may be started");
    }
    fake.newer = UpdateView { running: "1.0.2+bbbbbbb".into(), ..newer(false) };
    let opened = fake.count(|r| matches!(r, Request::OpenWorkspace { .. }));
    fake.show(cx);
    shell.read_with(cx, |s, _| assert!(!s.is_restarting()));
    assert!(fake.count(|r| matches!(r, Request::OpenWorkspace { .. })) > opened);
    assert_eq!(steps(cx), [LOOK]);
}

/// The new app starts the new service, once the old one has gone.
#[gpui::test]
fn a_new_app_comes_with_the_new_service(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let started = Rc::new(Cell::new(0));
    let count = started.clone();
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(move || {
            count.set(count.get() + 1);
            true
        }));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    installed(&mut fake, &shell, cx);
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    assert_eq!((stopped(&fake), started.get()), (1, 0));
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    cx.run_until_parked();
    assert_eq!((started.get(), cx.windows().len()), (1, 0));
}

#[gpui::test]
fn a_service_that_does_not_stop_says_why(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    installed(&mut fake, &shell, cx);
    fake.refuse = Some("caller_unverified");
    assert!(click_seen(cx, RESTART));
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(s.messages[0].failure && !s.is_restarting()));
    assert_eq!(steps(cx), [RESTART]);
}

/// There are other reasons to start the service again than a new version (#56).
#[gpui::test]
fn the_service_can_be_started_again_without_a_new_version(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.going = Some(vec![(1, "Claude Code", Some(Stage::Working))]);
    fake.newer = newer(false);
    page(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [LOOK], "the next step stays the one for new versions");
    assert!(click_seen(cx, AGAIN));
    fake.run(cx);
    assert!(asks(&shell, cx) && stopped(&fake) == 0, "what goes on is named first");
    assert!(cx.debug_bounds("words api: Claude Code is working.").is_some());
    assert!(click_seen(cx, "Restart now"));
    fake.run(cx);
    assert_eq!((stopped(&fake), steps(cx)), (1, vec![]));
    assert!(cx.debug_bounds(format!("button {AGAIN}").leak()).is_none(), "it is on its way");
}

/// Where somebody else renews Weavr there is no next step, and starting it again works all the same.
#[gpui::test]
fn a_copy_that_others_renew_can_be_started_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = UpdateView { problem: Some("update_managed".into()), ..newer(false) };
    page(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [""; 0]);
    assert!(cx.debug_bounds(format!("button {AGAIN}").leak()).is_some());
}

/// One button for one thing: with a version that waits, the next step is that restart.
#[gpui::test]
fn a_version_that_waits_has_the_only_restart(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    installed(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [RESTART]);
    assert!(cx.debug_bounds(format!("button {AGAIN}").leak()).is_none());
}
