//! The eye of a shared terminal says what happens there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::eye::Eye;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};

/// "api" is shared with the team.
fn shared(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.log_in();
    let ends = weavr_types::iso8601_utc(now_ms() + 600_000);
    let share = json!({"id": "grt_1", "session_id": id(1), "session_alias": "api", "grantee": "elif", "team": "Shop",
        "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
    fake.look.shares = vec![serde_json::from_value(share).unwrap()];
    fake.show(cx);
    (fake, shell, cx)
}

/// The list, the head of the pane and its tab, the first one, say the same.
fn is_seen(cx: &mut VisualTestContext, n: u8, state: &str) -> bool {
    cx.run_until_parked();
    let [list, head] = ["eye", "head eye"].map(|place| cx.debug_bounds(format!("{place} {} {state}", id(n)).leak()).is_some());
    let tab = cx.debug_bounds(format!("tab eye 0 {state}").leak()).is_some();
    assert_eq!((list, list), (head, tab));
    list
}

fn eye(shell: &Entity<Shell>, cx: &mut VisualTestContext, n: u8) -> Option<Eye> {
    shell.read_with(cx, |s, _| s.eye_of(&id(n)))
}

fn said(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.eye_words(&s.eye_of(&id(1)).unwrap(), cx).to_string())
}

fn click_eye(cx: &mut VisualTestContext, state: &str) {
    let bounds = cx.debug_bounds(format!("eye {} {state}", id(1)).leak()).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn it_is_still_while_nobody_is_there(cx: &mut TestAppContext) {
    let (_, shell, cx) = shared(cx);
    assert!(is_seen(cx, 1, "open"));
    assert_eq!((eye(&shell, cx, 2), said(&shell, cx)), (None, "shared".to_owned()));
    click_eye(cx, "open");
    shell.read_with(cx, |s, _| {
        assert!(matches!(&s.overlay, Some(Overlay::Share(_))));
    });
}

#[gpui::test]
fn a_question_that_waits_leaves_its_mark_and_opens(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx);
    fake.question(|q| q["question"] = json!("Which table\nholds refunds?"));
    fake.show(cx);
    assert!(is_seen(cx, 1, "asks") && !is_seen(cx, 1, "open"));
    assert_eq!(said(&shell, cx), "@elif asks: Which table holds refunds?");
    click_eye(cx, "asks");
    shell.read_with(cx, |s, _| {
        assert!(matches!(&s.overlay, Some(Overlay::Questions(panel)) if panel.chosen.as_deref() == Some("req_1")));
    });
}

#[gpui::test]
fn it_looks_around_while_an_agent_reads_and_stops_with_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx);
    fake.question(|q| q["status"] = json!("running"));
    fake.show(cx);
    assert!(is_seen(cx, 1, "reads"));
    assert_eq!(said(&shell, cx), "@elif is reading");
    // The agent does something else first: nobody reads yet.
    fake.question(|q| {
        q["status"] = json!("running");
        q["queued"] = json!(true);
    });
    fake.show(cx);
    assert!(is_seen(cx, 1, "open"));
    fake.question(|q| q["status"] = json!("answered"));
    fake.show(cx);
    assert!(is_seen(cx, 1, "open") && !is_seen(cx, 1, "reads"));
}

/// With reduced motion another sign stands for it.
#[gpui::test]
fn nothing_moves_for_whoever_wants_that(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = shared(cx);
    fake.question(|q| q["status"] = json!("running"));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    fake.show(cx);
    assert!(is_seen(cx, 1, "reads") && cx.debug_bounds("still eye").is_some());
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.refresh().unwrap();
    assert!(is_seen(cx, 1, "reads") && cx.debug_bounds("still eye").is_none());
}

/// The row is not chosen by a click on its eye.
#[gpui::test]
fn the_eye_is_not_the_row(cx: &mut TestAppContext) {
    let (_, shell, cx) = shared(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
    cx.run_until_parked();
    click_eye(cx, "open");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.current(), Some(id(2)));
        assert!(matches!(&s.overlay, Some(Overlay::Share(_))));
    });
}
