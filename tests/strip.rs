//! The left column while it is small, and the looks at it (`arrange-1`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::mac::{MAC, beside_strip};
use weavr_app_model::settings::{Settings, Strip};
use weavr_client::SessionView;
use weavr_types::{Child, Kind, SessionId, SessionState};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"))
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn press_on(cx: &mut VisualTestContext, selector: &str) {
    let at = bounds(cx, selector).center();
    cx.simulate_click(at, NONE);
    cx.run_until_parked();
}

fn toggle(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::ToggleColumn, window, cx));
    cx.run_until_parked();
}

fn small(strip: Strip) -> Settings {
    Settings { column: false, strip, ..Settings::default() }
}

/// A row of every kind: pinned (3), an agent that waits and is shared (1), one that works (2), a
/// helper of the first one that failed (4), work in the background, and a terminal of a teammate.
fn every_kind(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { pinned: vec![id(3)], ..settings };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        let layout = &mut fake.layouts[0].1;
        let pane = layout.new_tab("checker");
        layout.assign(pane, SessionId::parse(&id(4)).unwrap());
        layout.active_tab = 0;
        let (state, started_by) = (SessionState::Exited, Some(id(1)));
        fake.ended.push(SessionView { state, exit_code: Some(3), started_by, ..session(4, "checker", API) });
        fake.shared = json!([{"session_id": "ses_far", "owner": "elif", "alias": "payments", "device": "laptop",
            "provider": "some-tool", "state": "idle", "capabilities": ["ask"]}]);
        let ends = weavr_types::iso8601_utc(now_ms() + 600_000);
        let share = json!({"id": "grt_1", "session_id": id(1), "session_alias": "api", "grantee": "elif", "team": "Shop",
            "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
        fake.look.shares = vec![serde_json::from_value(share).unwrap()];
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.stage(&[(1, "waiting"), (2, "working")]);
    let search = Child::new(Kind::Subagent, Some("Refunds".into()));
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![search]);
    fake.show(cx);
    (fake, shell, cx)
}

/// Where each row begins and ends, by names that the strip and the open column share.
fn heights(cx: &mut VisualTestContext) -> Vec<(String, Pixels, Pixels)> {
    let row = |n: u8| format!("row {}", id(n));
    let rows = ["pinned".into(), row(3), "workspace shop-api".into(), row(1), row(2), row(4), "work Refunds".into()];
    let more = ["workspace shop-web", "team shares", "theirs ses_far"].map(String::from);
    let one = |row: String| {
        let b = bounds(cx, &row);
        (row, b.top(), b.bottom())
    };
    rows.into_iter().chain(more).map(one).collect()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let tree: Value = serde_json::from_str(&cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()).unwrap();
    let rows = tree["nodes"].as_object().unwrap().values().filter(|n| n["aria"]["role"] == "TreeItem");
    let mut rows: Vec<String> = rows.map(|n| n["aria"]["label"].as_str().unwrap_or_default().to_owned()).collect();
    rows.sort();
    rows
}

// ---- small and open ----

#[gpui::test]
fn ac_1_it_becomes_small_by_its_button_by_the_command_and_in_the_settings(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    assert!(there(cx, "column") && !there(cx, "strip"));
    press_on(cx, "hide column");
    assert!(!there(cx, "column"));
    assert_eq!(bounds(cx, "strip").size.width, px(46.));
    assert_eq!((fake.kept().column, fake.kept().strip), (false, Strip::Icons));
    shell.update_in(cx, |s, window, _| assert_eq!(s.main_width(window), 1354.));
    toggle(&shell, cx);
    assert!(there(cx, "column") && !there(cx, "strip"));
    toggle(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    press_on(cx, "choice Names");
    assert_eq!(fake.kept().strip, Strip::Names);
    assert_eq!(bounds(cx, "strip").size.width, px(112.));
    press_on(cx, "choice Hidden");
    assert!(!there(cx, "strip") && !there(cx, "column"));
    shell.update_in(cx, |s, window, _| assert_eq!(s.main_width(window), 1400.));
    fake.run(cx);
}

#[gpui::test]
fn ac_1_after_a_restart_it_is_as_it_was(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = at_work_with(Settings::read(&small(Strip::Names).write()), cx, |_| {});
    cx.simulate_resize(size(px(1400.), px(800.)));
    assert_eq!(bounds(cx, "strip").size.width, px(112.));
    // Too narrow for the column: nothing of it is seen, as before there were strips.
    cx.simulate_resize(size(px(800.), px(600.)));
    assert!(!there(cx, "strip") && there(cx, "show column"));
}

#[gpui::test]
fn ac_2_every_row_is_as_high_in_the_window_as_in_the_open_column(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = every_kind(Settings::default(), cx);
    for high in [800., 330.] {
        cx.simulate_resize(size(px(1400.), px(high)));
        let scrolled = shell.read_with(cx, |s, _| s.tree_scroll.max_offset().y);
        assert_eq!(scrolled > px(20.), high < 400., "{high}: {scrolled:?}");
        shell.update(cx, |s, cx| {
            s.tree_scroll.set_offset(point(px(0.), -scrolled.min(px(30.))));
            cx.notify();
        });
        let open = heights(cx);
        for strip in [Strip::Icons, Strip::Names] {
            shell.update(cx, |s, _| s.settings.strip = strip);
            toggle(&shell, cx);
            assert!(there(cx, "strip"));
            assert_eq!(heights(cx), open, "{strip:?} in {high}");
            toggle(&shell, cx);
            assert_eq!(heights(cx), open, "{high}");
        }
    }
}

#[gpui::test]
fn ac_3_one_that_waits_is_told_by_a_sign_and_by_words(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = every_kind(Settings::default(), cx);
    let open = told(&shell, cx);
    assert!(open.iter().any(|row| row.contains("api") && row.contains("waiting for you")), "{open:?}");
    for strip in [Strip::Icons, Strip::Names] {
        shell.update(cx, |s, _| (s.settings.column, s.settings.strip) = (false, strip));
        assert_eq!(told(&shell, cx), open, "the same words in the strip");
        let (waits, works) = (format!("state {} stage.waiting", id(1)), format!("state {} stage.working", id(2)));
        assert!(there(cx, &waits) && there(cx, &works), "{strip:?}");
        assert!(there(cx, "waiting 1"), "how many, above the list");
        assert!(there(cx, &format!("sign {} failed", id(4))));
        // A press on the number goes to the first of them.
        shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
        press_on(cx, "waiting 1");
        assert_eq!(shell.read_with(cx, |s, _| s.current()), Some(id(1)));
    }
}

#[gpui::test]
fn ac_9_what_is_shared_and_what_is_somebody_elses_are_told_apart(cx: &mut TestAppContext) {
    for strip in [Strip::Icons, Strip::Names] {
        let mut cx = cx.clone();
        let (_fake, _shell, cx) = every_kind(small(strip), &mut cx);
        let row = bounds(cx, &format!("row {}", id(1)));
        let eye = bounds(cx, &format!("eye {} open", id(1)));
        assert!(row.contains(&eye.origin) && row.contains(&eye.bottom_right()), "{eye:?} in {row:?}");
        let row = bounds(cx, "theirs ses_far");
        let mark = bounds(cx, "not own ses_far");
        assert!(row.contains(&mark.origin) && row.contains(&mark.bottom_right()), "{mark:?} in {row:?}");
        assert!(!there(cx, "eye ses_far open"));
    }
}

// ---- what stands beside it ----

#[gpui::test]
fn ac_6_borders_and_marks_are_where_they_are_drawn(cx: &mut TestAppContext) {
    for strip in [Strip::Icons, Strip::Names, Strip::Hidden] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_work_with(small(strip), &mut cx, |_| {});
        cx.simulate_resize(size(px(1400.), px(800.)));
        let side = shell.update_in(cx, |s, window, _| s.side_width(window));
        assert_eq!(side, [46., 112., 0.][strip as usize]);
        // Between the panes of api and tests.
        let half = px(side) + px(1400. - side) / 2.;
        let hold = |cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>| {
            cx.simulate_mouse_down(from, MouseButton::Left, NONE);
            cx.simulate_mouse_move(from + point(px(8.), px(8.)), MouseButton::Left, NONE);
            cx.simulate_mouse_move(to, MouseButton::Left, NONE);
            cx.run_until_parked();
        };
        hold(cx, point(half, px(400.)), point(px(500.), px(400.)));
        cx.simulate_mouse_up(point(px(500.), px(400.)), MouseButton::Left, NONE);
        fake.run(cx);
        let wide = shell.update_in(cx, |s, window, _| s.places(window)[0].1.width);
        assert!((f32::from(wide) - (500. - side)).abs() <= 2., "{strip:?}: {wide} beside {side}");
        if strip == Strip::Hidden {
            continue;
        }
        // A workspace is carried to another place in the strip.
        let (from, to) = (bounds(cx, "workspace shop-web").center(), bounds(cx, "workspace shop-api").center());
        hold(cx, from, to - point(px(0.), px(8.)));
        let (mark, strip) = (bounds(cx, "drop mark"), bounds(cx, "strip"));
        assert!(mark.left() >= strip.left() && mark.right() <= strip.right() && mark.size.width > px(20.), "{mark:?}");
        // Farther away it belongs nowhere.
        cx.simulate_mouse_move(point(px(200.), to.y), MouseButton::Left, NONE);
        assert!(!there(cx, "drop mark"));
        cx.simulate_mouse_up(point(px(200.), to.y), MouseButton::Left, NONE);
    }
}

/// On a Mac the window's own buttons are wider than the strip.
#[gpui::test]
fn the_title_bar_begins_beside_the_strip(cx: &mut TestAppContext) {
    let (_fake, _shell, cx) = at_work_with(small(Strip::Icons), cx, |_| {});
    cx.simulate_resize(size(px(1400.), px(800.)));
    assert_eq!(bounds(cx, "new tab").left(), px(46. + beside_strip(MAC, false, 46.)));
    assert!(!there(cx, "show column"));
}
