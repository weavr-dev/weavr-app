//! The eye of a shared terminal says what happens there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};
use serde_json::json;
use support::*;
use weavr_app::ui::eye::Eye;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::text::Lang;
use weavr_client::{RelayError, Request, Response};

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

/// Whoever hears the window is told in words, also where only the eye has room.
#[gpui::test]
fn it_is_said_where_its_word_has_no_room(cx: &mut TestAppContext) {
    for (lang, words) in [(Lang::En, "shared"), (Lang::Tr, "paylaşılıyor")] {
        let (mut fake, shell, cx) =
            at_work_as(lang, cx, |fake| fake.look.sessions.iter_mut().for_each(|s| s.alias = "refunds".repeat(6)));
        fake.look.shares = vec![shared_out(1, "refunds")];
        cx.simulate_resize(size(px(640.), px(600.)));
        shell.update_in(cx, |s, window, cx| s.follow_text_scale(2.25, window, cx));
        cx.simulate_accessibility_activation();
        fake.show(cx);
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let mut nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
        assert!(nodes.any(|aria| aria["role"] == "Button" && aria["label"] == words), "{words}");
    }
}

// ---- ending it from the menu (`arrange-2`, 3.6) ----

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn menu_of(cx: &mut VisualTestContext, selector: &str) {
    press(cx, "escape");
    cx.run_until_parked();
    let at = cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}")).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn choose(cx: &mut VisualTestContext, words: &str) {
    let at = cx.debug_bounds(format!("cut {words}").leak()).unwrap_or_else(|| panic!("no {words}")).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn is_end(r: &Request) -> bool {
    matches!(r, Request::Revoke { .. } | Request::RevokeSession { .. })
}

/// One share: of terminal `n`, or of the workspace of all of them.
fn share(grant: &str, n: Option<u8>, who: &str, project: &str) -> weavr_client::Held {
    let ends = weavr_types::iso8601_utc(now_ms() + 600_000);
    let scope = n.map_or(json!({"kind": "workspace", "id": "wsp_1"}), |n| json!({"kind": "session", "id": id(n)}));
    let share = json!({"id": grant, "scope": scope, "workspace": project, "session_alias": "api", "grantee": who, "team": "Shop",
        "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
    serde_json::from_value(share).unwrap()
}

/// AC-10: the menu of a shared terminal, from its header and from the list, and that of its tab end
/// the sharing in one choice, and nothing is asked first, as where a sharing is ended today.
#[gpui::test]
fn ac_10_the_menu_of_a_shared_terminal_ends_the_sharing(cx: &mut TestAppContext) {
    let (header, tab) = (format!("header {}", id(1)), "tab 0".to_owned());
    let list = format!("row {}", id(1));
    for (place, words) in [(header, "End sharing"), (list, "End sharing"), (tab, "End sharing: api")] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = shared(&mut cx);
        menu_of(cx, &place);
        choose(cx, words);
        assert!(shell.read_with(cx, |s, _| s.overlay.is_none()), "nothing is asked: {place}");
        let mut asked = fake.hold(is_end, cx);
        assert_eq!(asked.len(), 1, "{place}");
        let asked = asked.remove(0);
        assert!(matches!(&asked.request, Request::Revoke { grant_id, capability: None } if grant_id == "grt_1"));
        asked.answer(Response::Json { value: json!({"id": "grt_1"}) }, cx);
        assert!(there(cx, "words That share has ended. Answers already sent cannot be taken back."), "{place}");
        fake.look.shares.clear();
        fake.show(cx);
        assert!(!is_seen(cx, 1, "open"));
        menu_of(cx, &place);
        assert!(!there(cx, &format!("cut {words}")), "{place}");
    }
    // Nobody reaches the other one.
    let (_fake, _, cx) = shared(cx);
    menu_of(cx, &format!("header {}", id(2)));
    assert!(there(cx, "cut Share…") && !there(cx, "cut End sharing"));
}

/// A share of the whole folder is not ended from the menu of one terminal. Where both reach it, that
/// is said, and only its own one ends.
#[gpui::test]
fn only_the_share_of_that_very_terminal_ends(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx);
    let project = shell.read_with(cx, |s, _| s.terminal(&id(1)).unwrap().shared_with());
    let header = format!("header {}", id(1));
    fake.look.shares = vec![share("grt_all", None, "elif", &project)];
    fake.show(cx);
    assert!(is_seen(cx, 1, "open"));
    for place in [&header, "tab 0"] {
        menu_of(cx, place);
        assert!(there(cx, "cut Close the pane") || there(cx, "cut Close the tab"), "{place}");
        assert!(!there(cx, "cut End sharing") && !there(cx, "cut End sharing: api"), "{place}");
    }
    let own = [share("grt_1", Some(1), "elif", &project), share("grt_2", Some(1), "deniz", &project)];
    let other = share("grt_3", Some(2), "elif", &project);
    fake.look.shares.extend(own.into_iter().chain([other]));
    fake.show(cx);
    menu_of(cx, "tab 0");
    assert!(there(cx, "cut End sharing: api") && there(cx, "cut End sharing: tests"), "each by its name");
    menu_of(cx, &header);
    assert!(there(cx, "cut A wider share still reaches it"));
    choose(cx, "End sharing");
    let asked = fake.hold(is_end, cx);
    let of = |r: &Request| if let Request::Revoke { grant_id, .. } = r { grant_id.clone() } else { String::new() };
    assert_eq!(asked.iter().map(|one| of(&one.request)).collect::<Vec<_>>(), ["grt_1", "grt_2"]);
    let done = |s: &Shell| s.messages.iter().filter(|m| m.text.starts_with("That share has ended")).count();
    for (n, one) in asked.into_iter().enumerate() {
        one.answer(Response::Json { value: json!({"id": "grt_1"}) }, cx);
        assert_eq!(shell.read_with(cx, |s, _| done(s)), n, "said once, after the last");
    }
}

/// If one of several is refused, both are said: why, and what became of the others.
#[gpui::test]
fn what_ended_is_said_also_if_one_of_them_was_refused(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx);
    let project = shell.read_with(cx, |s, _| s.terminal(&id(1)).unwrap().shared_with());
    let refusal = "The server did not answer. Check the connection and try again.";
    let (one_other, others) = (
        "The other share has ended. Answers already sent cannot be taken back.",
        "The other 2 shares have ended. Answers already sent cannot be taken back.",
    );
    let cases: [(&[bool], &[&str]); 5] = [
        (&[true, false], &[refusal, one_other]),
        (&[false, true], &[refusal, one_other]),
        (&[true, false, true], &[refusal, others]),
        (&[false, false, true], &[refusal, refusal, one_other]),
        (&[false, false], &[refusal, refusal]),
    ];
    for (ends, wanted) in cases {
        let all = (0..ends.len()).map(|n| share(&format!("grt_{n}"), Some(1), "elif", &project));
        fake.look.shares = all.collect();
        fake.show(cx);
        shell.update(cx, |s, _| (s.messages.clear(), s.ending.clear()));
        menu_of(cx, &format!("header {}", id(1)));
        choose(cx, "End sharing");
        for (one, ends) in fake.hold(is_end, cx).into_iter().zip(ends) {
            let refused = Response::RelayRefused { error: RelayError::Unreachable(String::new()) };
            one.answer(if *ends { Response::Json { value: json!({}) } } else { refused }, cx);
        }
        let said = shell.read_with(cx, |s, _| s.messages.iter().rev().map(|m| m.text.to_string()).collect::<Vec<_>>());
        assert_eq!(said, wanted, "{ends:?}");
    }
}

/// What the menu was opened for is what ends: not one that began since, and nothing is sent about
/// one that is over.
#[gpui::test]
fn a_menu_ends_what_it_was_opened_for(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = shared(cx);
    let project = shell.read_with(cx, |s, _| s.terminal(&id(1)).unwrap().shared_with());
    menu_of(cx, &format!("header {}", id(1)));
    fake.look.shares = vec![share("grt_new", Some(1), "deniz", &project)];
    fake.show(cx);
    choose(cx, "End sharing");
    assert!(fake.hold(is_end, cx).is_empty());
    assert!(is_seen(cx, 1, "open"));

    // A refusal is said, and it can be tried again.
    for tried in 1..3 {
        menu_of(cx, &format!("header {}", id(1)));
        choose(cx, "End sharing");
        fake.hold(is_end, cx).remove(0).answer(Response::Error { code: "share_ended_here".into() }, cx);
        assert!(!there(cx, "words That share has ended. Answers already sent cannot be taken back."));
        assert_eq!(shell.read_with(cx, |s, _| s.messages.len()), tried);
    }
}
