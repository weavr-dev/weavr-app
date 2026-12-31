//! The page of the settings about new versions: one button that says the next step, and the
//! restart that puts an installed version into use.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext, WindowVisibility};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_client::{Request, Response, UpdateView};
use weavr_types::Stage;

const LOOK: &str = "Check for updates";
const INSTALL: &str = "Download and install";
const RESTART: &str = "Restart Weavr now";
const AGAIN: &str = "Restart…";
const HELD_BACK: &str = "Update not installed";
const WHAT_TO_DO: &str = "What to do";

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
    // It takes as long as the download, so it does not say that it only looks.
    assert!(says(
        cx,
        "words",
        "Looking for a new version. If there is one, it is downloaded and installed. You can go on working."
    ));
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

/// A version that waits may be a day old. The newest one is fetched first, so that one restart does.
#[gpui::test]
fn a_restart_fetches_the_newest_first(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = UpdateView { installed: Some("1.0.2+bbbbbbb".into()), ..newer(true) };
    page(&mut fake, &shell, cx);
    fake.newer.installed = Some("1.0.9+ccccccc".into());
    assert!(click_seen(cx, RESTART));
    cx.run_until_parked();
    assert_eq!(steps(cx), [""; 0], "while it downloads there is nothing to press");
    fake.run(cx);
    let asked = |wanted: fn(&Request) -> bool| fake.asked.iter().position(wanted);
    let fetched = asked(|r| matches!(r, Request::UpdateNow)).expect("the newest is fetched");
    assert!(fetched < asked(|r| matches!(r, Request::StopDaemon)).expect("then it restarts"));
}

/// Whoever left the page meanwhile is not surprised by a restart.
#[gpui::test]
fn a_page_that_was_closed_restarts_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = UpdateView { installed: Some("1.0.2+bbbbbbb".into()), ..newer(true) };
    page(&mut fake, &shell, cx);
    assert!(click_seen(cx, RESTART));
    press(cx, "escape");
    fake.run(cx);
    assert_eq!((fake.count(|r| matches!(r, Request::UpdateNow)), stopped(&fake)), (1, 0));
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

/// weavr.dev and GitHub name different files for a newer version (`update-3`). The service keeps
/// saying so until a look ends well.
fn differ(fake: &mut Fake) {
    fake.newer = UpdateView { problem: Some("update_sources_differ".into()), checked_at_ms: now_ms(), ..newer(true) };
}

fn says(cx: &mut VisualTestContext, how: &str, words: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(format!("{how} {words}").leak()).is_some()
}

fn band(cx: &mut VisualTestContext) -> bool {
    says(cx, "cut", HELD_BACK)
}

/// So long until the service was surely asked again.
fn a_minute(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(61));
    fake.run(cx);
}

fn glances(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::UpdateStatus { look: false }))
}

/// `update-3` AC-3: nobody has to open a page for it, and nothing else is disturbed.
#[gpui::test]
fn that_the_two_places_differ_is_said_by_itself(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, differ);
    a_minute(&mut fake, cx);
    assert!(band(cx));
    fake.typed(1);
    cx.simulate_input("y");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.typed(1), "y\r", "the keyboard stays in the terminal");
    assert_eq!(fake.count(|r| matches!(r, Request::UpdateStatus { look: true } | Request::UpdateNow)), 0);

    assert!(click_seen(cx, WHAT_TO_DO));
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Updates)))));
    assert!(says(cx, "words", HELD_BACK));
    assert!(!says(cx, "words", "Weavr is up to date."));
    assert_eq!(steps(cx), [LOOK]);
    assert!(click_seen(cx, "Look on GitHub"));
    assert_eq!(cx.opened_url().as_deref(), Some("https://github.com/weavr-dev/weavr/issues"));

    // It is cleared up, whoever looked.
    fake.newer = UpdateView { checked_at_ms: now_ms(), ..newer(true) };
    a_minute(&mut fake, cx);
    assert!(!says(cx, "words", HELD_BACK) && says(cx, "words", "Weavr is up to date."));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(!band(cx));
}

/// The page moves when that comes or goes: a click then was meant for something else.
#[gpui::test]
fn a_page_that_moves_by_itself_takes_no_click(cx: &mut TestAppContext) {
    // A service from before the daily count: both places are in sight without scrolling.
    let (mut fake, shell, cx) = at_work_after(cx, |fake| fake.look.contract = 16);
    fake.newer = newer(true);
    page(&mut fake, &shell, cx);
    let changes = |fake: &Fake| fake.count(|r| matches!(r, Request::UpdateNow | Request::UpdateAutomatic { .. }));
    let both = |fake: &mut Fake, cx: &mut VisualTestContext| {
        assert!(click(cx, LOOK));
        let switch = cx.debug_bounds("switch Update automatically").unwrap();
        cx.simulate_click(switch.center(), Default::default());
        fake.run(cx);
    };
    differ(&mut fake);
    a_minute(&mut fake, cx);
    assert!(says(cx, "words", HELD_BACK));
    both(&mut fake, cx);
    assert_eq!(changes(&fake), 0);
    read_it(cx);
    both(&mut fake, cx);
    assert!(changes(&fake) > 0);
}

/// What was installed before was confirmed, so it can still be used; it does not hide the rest.
#[gpui::test]
fn that_the_two_places_differ_stands_beside_a_version_that_waits(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        differ(fake);
        fake.newer.installed = Some("1.0.2+bbbbbbb".into());
    });
    page(&mut fake, &shell, cx);
    assert!(says(cx, "words", HELD_BACK) && says(cx, "words", "Version 1.0.2 is installed"));
    assert_eq!(steps(cx), [RESTART]);
    // Nor does the band about a new app.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    assert!(band(cx) && steps(cx).is_empty());
}

#[gpui::test]
fn the_line_can_be_put_aside_and_the_page_still_says_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, differ);
    a_minute(&mut fake, cx);
    assert!(band(cx) && click(cx, "Later"));
    assert!(band(cx), "that click was meant for what stood there before");
    assert!(click_seen(cx, "Later"));
    a_minute(&mut fake, cx);
    assert!(!band(cx));
    page(&mut fake, &shell, cx);
    assert!(says(cx, "words", HELD_BACK));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    // It was cleared up, and happens again.
    fake.newer.problem = None;
    a_minute(&mut fake, cx);
    differ(&mut fake);
    a_minute(&mut fake, cx);
    assert!(band(cx));
}

/// Neither is a reason to worry: whoever opens the page reads it there.
#[gpui::test]
fn what_github_did_not_confirm_yet_is_said_on_the_page_only(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    for (code, words) in
        [("update_github_unreachable", "GitHub gave no answer"), ("update_not_at_github", "GitHub does not have yet")]
    {
        fake.newer = UpdateView { problem: Some(code.into()), checked_at_ms: now_ms(), ..newer(true) };
        a_minute(&mut fake, cx);
        assert!(!band(cx));
        shell.read_with(cx, |s, cx| {
            let said = weavr_app::ui::shell::refusal(code, cx);
            assert!(s.messages.is_empty() && said.contains(words), "{said}");
        });
        page(&mut fake, &shell, cx);
        assert!(!says(cx, "words", HELD_BACK) && !says(cx, "words", "Weavr is up to date."));
        assert_eq!(steps(cx), [LOOK]);
        shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    }
}

/// A service from before does not know the question, or not this answer to it. Nobody is told.
#[gpui::test]
fn an_older_service_is_asked_without_a_word(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    for code in ["invalid_request", "unsupported_request"] {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(61));
        let held = fake.hold(|r| matches!(r, Request::UpdateStatus { .. }), cx);
        assert_eq!(held.len(), 1);
        held.into_iter().for_each(|one| one.answer(Response::Error { code: code.into() }, cx));
        assert!(!band(cx));
        shell.read_with(cx, |s, _| assert!(s.messages.is_empty() && s.updates.known.is_none()));
    }
    fake.newer = newer(true);
    page(&mut fake, &shell, cx);
    assert_eq!(steps(cx), [LOOK]);
}

/// It is a question to the service on this computer, and even that only while somebody can see the
/// answer. What the person asked for themselves goes on undisturbed.
#[gpui::test]
fn the_service_is_asked_now_and_then(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.newer = UpdateView { available: Some("1.0.2+bbbbbbb".into()), checked_at_ms: now_ms(), ..newer(false) };
    page(&mut fake, &shell, cx);
    assert!(click_seen(cx, LOOK));
    let asked = glances(&fake);
    a_minute(&mut fake, cx);
    assert_eq!(glances(&fake), asked, "a look is on its way");
    a_minute(&mut fake, cx);
    assert_eq!((glances(&fake), steps(cx)), (asked + 1, vec![INSTALL]), "what the look found stays");

    cx.simulate_visibility_change(WindowVisibility::Hidden);
    a_minute(&mut fake, cx);
    assert_eq!(glances(&fake), asked + 1, "nobody sees a hidden window");
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    cx.simulate_visibility_change(WindowVisibility::Visible);
    a_minute(&mut fake, cx);
    assert_eq!(glances(&fake), asked + 1, "nor is a service that has gone");
}
