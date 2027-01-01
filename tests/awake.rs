//! `session-17`: the switch that keeps the computer awake while an agent works. It is the service's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_client::Request;

const SWITCH: &str = "switch Keep the computer awake while agents work";
const NOW: &str = "words It is being kept awake now, because an agent works or finished a few minutes ago.";
const NOT_POSSIBLE: &str = "words This system does not let Weavr do it: the computer goes to sleep as usual.";
const OLD: &str = "words The service that is running is older and does not know this. Restart Weavr.";

fn page(awake: Option<(bool, bool, bool)>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.awake = awake;
        if awake.is_none() {
            fake.look.contract = 30;
        }
    });
    cx.simulate_resize(size(px(1400.), px(1000.)));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Terminals, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn sees(cx: &mut VisualTestContext, what: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what).is_some()
}

fn press(fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(SWITCH).expect("the switch").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
}

#[gpui::test]
fn the_switch_says_how_it_stands_and_is_turned(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = page(Some((true, true, true)), cx);
    assert!(sees(cx, NOW) && !sees(cx, NOT_POSSIBLE));
    press(&mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AwakeSet { on: false })), 1);
    assert!(!sees(cx, NOW), "off");
}

#[gpui::test]
fn what_the_system_refuses_and_an_older_service_are_said(cx: &mut TestAppContext) {
    for (awake, says) in [(Some((true, false, false)), NOT_POSSIBLE), (None, OLD)] {
        let mut cx = cx.clone();
        let (fake, _, cx) = page(awake, &mut cx);
        assert!(sees(cx, says), "{awake:?}");
        if awake.is_none() {
            assert_eq!(fake.count(|r| matches!(r, Request::Awake | Request::AwakeSet { .. })), 0);
        }
    }
}

#[gpui::test]
fn a_switch_that_was_not_kept_stays_and_says_so(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(Some((true, false, true)), cx);
    fake.refuse_awake = Some("awake_not_saved");
    press(&mut fake, cx);
    assert!(shell.read_with(cx, |s, _| s.awake.is_some_and(|a| a.on)));
}
