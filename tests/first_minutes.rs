//! What somebody meets in the first minutes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app_model::text::Lang;
use weavr_client::Request;

fn click_at(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_click(point(px(x), px(y)), Modifiers::default());
    cx.run_until_parked();
}

/// The title bar is pressed all the time, to move the window. Whoever types on must be heard.
#[gpui::test]
fn a_press_on_an_empty_place_leaves_the_keyboard_where_it_is(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let typing =
        |cx: &mut VisualTestContext| shell.update_in(cx, |s, window, cx| s.views[&id(1)].0.read(cx).focus.is_focused(window));
    assert!(typing(cx));
    for (x, y) in [(900., 20.), (120., 600.)] {
        click_at(cx, x, y);
        assert!(typing(cx), "after a press at {x}, {y}");
    }
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");
}

#[gpui::test]
fn on_the_first_page_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window_in(Lang::En, cx);
    fake.show(cx);
    click_at(cx, 900., 20.);
    click_at(cx, 900., 700.);
    shell.update_in(cx, |s, window, cx| {
        assert!(s.first.as_ref().unwrap().field.read(cx).focus.is_focused(window));
    });
}

/// Enter on half a name says what is there, and takes it the second time.
#[gpui::test]
fn half_a_name_is_met_with_the_folders_that_fit(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window_in(Lang::En, cx);
    fake.show(cx);
    let root = std::env::temp_dir().join(format!("weavr-app-first-{}", std::process::id()));
    for name in ["shop-api", "shop-web"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
    }
    shell.update(cx, |s, cx| {
        let field = s.first.as_ref().unwrap().field.clone();
        field.update(cx, |f, cx| f.set(&root.join("sho").display().to_string(), cx));
    });
    cx.run_until_parked();
    let opened = |fake: &Fake| fake.count(|r| matches!(r, Request::OpenWorkspace { .. }));
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(opened(&fake), 0);
    shell.read_with(cx, |s, _| assert_eq!(s.first.as_ref().unwrap().at, Some(0)));
    assert!(cx.debug_bounds("words No folder has this name. Is it one of these?").is_some());
    press(cx, "enter");
    fake.run(cx);
    std::fs::remove_dir_all(&root).unwrap();
    let wanted = root.join("shop-api");
    assert!(fake.asked.iter().any(|r| matches!(r, Request::OpenWorkspace { path, .. } if *path == wanted)));
}

/// The rows are in the order of the tabs; a number beside each would only be more to read.
#[gpui::test]
fn the_column_tells_a_terminal_without_a_tab_and_counts_no_tabs(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    assert!(cx.debug_bounds("words tab 1").is_none());
    shell.update_in(cx, |s, window, cx| s.run(weavr_app_model::keymap::Command::NewShellTab, window, cx));
    fake.run(cx);
    assert!(cx.debug_bounds("words tab 1").or(cx.debug_bounds("words tab 2")).is_none());
    shell.update_in(cx, |s, window, cx| s.run(weavr_app_model::keymap::Command::ToBackground, window, cx));
    fake.run(cx);
    assert!(cx.debug_bounds("cut no tab").is_some());
}

/// "Shell" says nothing to many people, and the list says where things will run.
#[gpui::test]
fn the_list_says_what_starts_and_where(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        // Not what the computer that runs the tests happens to have.
        s.finds = |tool| (tool == weavr_types::Provider::ClaudeCode).then(|| "/bin/claude".into());
        s.open.as_mut().unwrap().layout.new_tab("2");
        s.focus_terminal(window, cx);
    });
    fake.run(cx);
    assert!(cx.debug_bounds("cut Command line (shell)").is_some());
    let place = format!("words In {API}. An agent uses the account and the settings you gave that tool.");
    assert!(cx.debug_bounds(place.leak()).is_some());
}

/// A small window, or large text: the folders found leave the button its place.
#[gpui::test]
fn the_first_page_fits_with_many_folders(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window_in(Lang::Tr, cx);
    fake.show(cx);
    let root = std::env::temp_dir().join(format!("weavr-app-many-{}", std::process::id()));
    for n in 1..=9 {
        std::fs::create_dir_all(root.join(format!("shop-{n}"))).unwrap();
    }
    for (high, fewest) in [(900., 7), (534., 3), (480., 2)] {
        cx.simulate_resize(gpui::size(px(854.), px(high)));
        for typed in ["", "sho"] {
            shell.update(cx, |s, cx| {
                let field = s.first.as_ref().unwrap().field.clone();
                field.update(cx, |f, cx| f.set(&root.join(typed).display().to_string(), cx));
            });
            cx.run_until_parked();
        }
        press(cx, "enter");
        assert!(shell.read_with(cx, |s, _| s.first.as_ref().unwrap().found.len()) >= fewest);
        let button = cx.debug_bounds("button Aç").unwrap();
        assert!(button.bottom() < px(high), "{button:?} in {high}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// A list beside a terminal: after a press on it the digits choose there.
#[gpui::test]
fn a_press_on_an_empty_pane_gives_it_the_keyboard(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| {
        let layout = &mut s.open.as_mut().unwrap().layout;
        let left = layout.tabs[0].focus;
        layout.split(left, weavr_types::SplitDir::Stacked).unwrap();
        layout.tabs[0].focus = left;
        s.focus_terminal(window, cx);
    });
    cx.run_until_parked();
    let title = cx.debug_bounds("words Start something").or(cx.debug_bounds("cut Command line (shell)")).unwrap();
    click_at(cx, f32::from(title.left()) - 30., f32::from(title.top()) - 12.);
    cx.simulate_input("1");
    fake.run(cx);
    assert_eq!(fake.typed(1), "");
    assert_eq!(fake.count(|r| matches!(r, Request::StartSession { .. })), 1);
}
