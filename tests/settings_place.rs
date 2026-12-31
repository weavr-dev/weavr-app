//! The settings where the terminals stand (`arrange-8`).
#![allow(clippy::unwrap_used)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;

fn open(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings(window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn ac_1_they_take_the_place_of_the_terminals_and_no_tab_is_seen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.run_until_parked();
    let list = cx.debug_bounds("column").unwrap();
    assert!(cx.debug_bounds("new tab").is_some() && cx.debug_bounds("whole tab 0").is_some());
    open(&shell, cx);
    assert!(cx.debug_bounds("new tab").is_none() && cx.debug_bounds("whole tab 0").is_none());
    let place = cx.debug_bounds("settings place").unwrap();
    assert!((place.left() - list.right()).abs() <= px(1.), "{place:?} {list:?}");
    assert_eq!((place.right(), place.bottom()), (px(1440.), px(900.)));
    assert_eq!(cx.debug_bounds("column"), Some(list), "the list stays");
    let back = cx.debug_bounds("settings back").unwrap();
    assert!(back.bottom() <= place.top(), "where the tabs were");
    cx.simulate_click(back.center(), Default::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("whole tab 0").is_some() && cx.debug_bounds("settings place").is_none());
    fake.typed(1);
    cx.simulate_input("ls");
    assert_eq!(fake.typed(1), "ls", "the keyboard is where it was");
}

#[gpui::test]
fn ac_2_no_terminal_gets_another_size(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    fake.run(cx);
    let before = (fake.sizes_of(1), fake.sizes_of(2));
    open(&shell, cx);
    fake.run(cx);
    press(cx, "escape");
    fake.run(cx);
    assert_eq!((fake.sizes_of(1), fake.sizes_of(2)), before);
}

#[gpui::test]
fn ac_4_a_terminal_in_the_list_leads_out_of_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    open(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(2), window, cx));
    fake.run(cx);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none() && s.current() == Some(id(2))));
}

/// In a narrow window the pages stand above the chosen one, and each can still be reached.
#[gpui::test]
fn ac_3_a_narrow_window_has_the_pages_above(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    open(&shell, cx);
    let places = |cx: &mut VisualTestContext| (cx.debug_bounds("pages").unwrap(), cx.debug_bounds("page").unwrap());
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.run_until_parked();
    let (pages, page) = places(cx);
    assert!(pages.right() <= page.left() && page.size.width > px(600.), "{pages:?} {page:?}");
    cx.simulate_resize(size(px(640.), px(420.)));
    cx.run_until_parked();
    let (pages, page) = places(cx);
    assert!(pages.bottom() <= page.top() && page.size.height > px(120.), "{pages:?} {page:?}");
    press(cx, "down");
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Settings(Page::Terminals)))));
}
