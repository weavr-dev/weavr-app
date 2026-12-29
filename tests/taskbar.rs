//! `arrange-7`: when the window tells the system what the icon of the app shows, and what.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::taskbar::Icon;
use weavr_app_model::mac::MAC;
use weavr_app_model::taskbar::{Look, Strip};
use weavr_app_model::text::Lang;

/// What the system was told since the last look.
type Heard = Rc<RefCell<Vec<Icon>>>;

fn listen(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Heard {
    let heard = Heard::default();
    let into = heard.clone();
    shell.update(cx, |s, _| s.taskbar.tell = Some(Rc::new(move |icon: &Icon| into.borrow_mut().push(icon.clone()))));
    heard
}

fn now(heard: &Heard) -> Vec<(Strip, usize)> {
    heard.borrow_mut().drain(..).map(|Icon { look: Look { strip, finished }, .. }| (strip, finished)).collect()
}

/// api (1) and tests (2) are in front in shop-api, cart (3) is in another workspace.
#[gpui::test]
fn ac_4_the_system_is_told_once_for_each_change(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let heard = listen(&shell, cx);
    fake.stage(&[(1, "working"), (3, "working")]);
    fake.show(cx);
    assert_eq!(now(&heard), [], "in front the window itself says it");
    cx.deactivate_window();
    cx.run_until_parked();
    assert_eq!(now(&heard), [(Strip::Working, 0)]);
    fake.show(cx);
    fake.show(cx);
    assert_eq!(now(&heard), [], "nothing has changed");
    fake.stage(&[(1, "waiting"), (3, "working")]);
    fake.show(cx);
    assert_eq!(now(&heard), [(Strip::Waiting, 0)]);
    fake.stage(&[(1, "working"), (3, "idle")]);
    fake.show(cx);
    assert_eq!(now(&heard).last(), Some(&(Strip::Working, 1)));
    fake.stage(&[(1, "idle"), (3, "idle")]);
    fake.show(cx);
    assert_eq!(now(&heard).last(), Some(&(Strip::None, 2)));
}

#[gpui::test]
fn ac_4_the_number_stays_until_the_terminals_were_looked_at(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let heard = listen(&shell, cx);
    cx.deactivate_window();
    fake.stage(&[(1, "working"), (2, "working"), (3, "working")]);
    fake.show(cx);
    fake.stage(&[(1, "idle"), (2, "working"), (3, "idle")]);
    fake.show(cx);
    assert_eq!(now(&heard).last(), Some(&(Strip::Working, 2)));
    // api is in the tab that is in front, cart is not.
    cx.update(|window, _| window.activate_window());
    fake.run(cx);
    assert_eq!(now(&heard), [(Strip::None, 1)]);
    shell.update_in(cx, |s, window, cx| s.go_to(&id(3), window, cx));
    fake.run(cx);
    assert_eq!(now(&heard), [(Strip::None, 0)], "at once, and not with the next look");
}

/// Nobody knows what goes on behind a service that does not answer.
#[gpui::test]
fn ac_4_without_the_service_nothing_is_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let heard = listen(&shell, cx);
    cx.deactivate_window();
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    assert_eq!(now(&heard), [(Strip::Working, 0)]);
    fake.updates.send(Update::Down(Trouble::NoCore)).unwrap();
    cx.run_until_parked();
    assert_eq!(now(&heard), [(Strip::None, 0)]);
    fake.show(cx);
    assert_eq!(now(&heard), [(Strip::Working, 0)], "it is back");
}

/// A shell and a terminal that is being closed are nothing to look for.
#[gpui::test]
fn ac_3_only_agents_in_the_list_count(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let heard = listen(&shell, cx);
    cx.deactivate_window();
    fake.show(cx);
    assert_eq!(now(&heard), []);
    fake.stage(&[(3, "working")]);
    fake.show(cx);
    fake.look.sessions.retain(|s| s.id != id(3));
    fake.show(cx);
    assert_eq!(now(&heard), [(Strip::Working, 0), (Strip::None, 0)]);
}

#[gpui::test]
fn ac_6_the_switches_act_at_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    cx.deactivate_window();
    fake.stage(&[(1, "working"), (3, "working")]);
    fake.show(cx);
    fake.stage(&[(1, "working"), (3, "idle")]);
    fake.show(cx);
    let heard = listen(&shell, cx);
    fake.show(cx);
    assert_eq!(now(&heard), [(Strip::Working, 1)]);
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.icon_works = false));
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.icon_finished = false));
    assert_eq!(now(&heard), [(Strip::None, 1), (Strip::None, 0)]);
}

#[gpui::test]
fn a_screen_reader_hears_the_number_in_both_languages(cx: &mut TestAppContext) {
    for (lang, words) in [(Lang::En, "Finished agents: 1"), (Lang::Tr, "İşini bitiren ajan: 1")] {
        let (mut fake, shell, cx) = at_work_in(lang, cx);
        let heard = listen(&shell, cx);
        cx.deactivate_window();
        for stage in ["working", "idle"] {
            fake.stage(&[(3, stage)]);
            fake.show(cx);
        }
        let said: Vec<_> = heard.borrow().iter().map(|icon| icon.words.to_string()).collect();
        assert_eq!(said, ["".to_owned(), words.to_owned()]);
    }
}

#[gpui::test]
fn ac_6_the_switches_stand_where_they_do_something(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Alerts, window, cx));
    cx.run_until_parked();
    let there = |words: &str, cx: &mut VisualTestContext| cx.debug_bounds(format!("switch {words}").leak()).is_some();
    let works = there("Show on the taskbar icon that agents work", cx);
    let finished = there("Show on the taskbar icon how many have finished", cx);
    let in_the_dock = there("Show on the Dock icon how many have finished", cx);
    assert_eq!((works, finished, in_the_dock), (cfg!(windows), cfg!(windows), MAC));
}
