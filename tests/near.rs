//! `remote-6`: whether paired devices may also come straight, in the same network.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app_model::settings::Settings;
use weavr_client::{RemoteNear, RemoteStatus, Request};

const SWITCH: &str = "switch Also straight, in the same network";

fn page(near: Option<RemoteNear>, on: bool, cx: &mut TestAppContext) -> (Fake, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { on, near, ..RemoteStatus::default() });
    });
    cx.simulate_resize(size(px(1400.), px(1000.)));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, cx)
}

fn sees(cx: &mut VisualTestContext, what: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what).is_some()
}

/// D-5: nothing of it is seen before the service offers it, nor without remote access.
#[gpui::test]
fn it_is_there_only_where_the_service_offers_it(cx: &mut TestAppContext) {
    assert!(!sees(page(None, true, &mut cx.clone()).1, SWITCH));
    let off = || Some(RemoteNear { on: false, at: None });
    assert!(!sees(page(off(), false, &mut cx.clone()).1, SWITCH));
    let (mut fake, cx) = page(off(), true, cx);
    let at = cx.debug_bounds(SWITCH).expect("the switch").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    fake.show(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::RemoteNear { on: true })), 1);
    assert!(sees(cx, "words Listening at 192.168.1.7:50123"));
}
