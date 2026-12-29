//! The one kind request for a star at GitHub (`arrange-7`): when it comes, that it comes once, and what
//! its buttons do. Nothing depends on it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app::ui::star::{file_beside, today};
use weavr_app_model::settings::Settings;
use weavr_app_model::star::Star;
use weavr_app_model::text::Lang;
use weavr_client::{COUNT_QUESTION, CountView};

const ASKS: &str = "words If Weavr has been of use to you, a star on GitHub helps others find it too.";
const ADDRESS: &str = "https://github.com/weavr-dev/weavr";

/// What happens, and how it is done.
type Way<T> = (&'static str, fn(&mut T));

fn part(cx: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn there(cx: &mut VisualTestContext) -> bool {
    part(cx, ASKS).is_some()
}

/// So much later that whatever waited for quiet has come.
fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(3));
        fake.run(cx);
    }
}

/// Weavr was used on `days` days before this one.
fn used(days: u8, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |s, _| s.star.kept = Star { days, last_day: Some(today() - 1), shown: false });
}

/// At work on the third day.
fn third_day(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    used(2, &shell, cx);
    fake.show(cx);
    (fake, shell, cx)
}

fn front(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

/// The agent in terminal 1 finishes while another program is in front, and the person comes back to it.
fn finished_elsewhere(fake: &mut Fake, cx: &mut VisualTestContext) {
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    cx.deactivate_window();
    cx.run_until_parked();
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    front(cx);
}

fn asked(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = third_day(cx);
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    assert!(there(cx));
    (fake, shell, cx)
}

/// As it is in the file.
fn written(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Star {
    let file = shell.read_with(cx, |s, _| file_beside(&s.settings_file));
    Star::read(std::fs::read_to_string(file).ok().as_deref())
}

fn press_cross(cx: &mut VisualTestContext) {
    let at = part(cx, "close star").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
}

// ---- when it comes ----

#[gpui::test]
fn it_comes_when_somebody_looks_at_what_an_agent_finished_without_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    later(&mut fake, cx);
    assert!(!there(cx), "nothing was of use yet");
    finished_elsewhere(&mut fake, cx);
    assert!(!there(cx), "they have only just come back");
    later(&mut fake, cx);
    assert!(there(cx));
    assert!(written(&shell, cx).shown, "written down when it comes, not when it is answered");
    let [band, tab] = ["band", "tab 0"].map(|one| part(cx, one).unwrap());
    let pane = part(cx, &format!("header {}", id(1))).unwrap();
    assert!(band.top() >= tab.bottom() && pane.top() >= band.bottom() - px(1.), "{tab:?} {band:?} {pane:?}");
}

/// The same for one in another tab, while Weavr was in front all the time.
#[gpui::test]
fn a_tab_that_is_opened_to_see_what_finished_counts_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    fake.stage(&[(3, "working")]);
    fake.show(cx);
    fake.stage(&[(3, "idle")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(!there(cx), "nobody looked");
    shell.update_in(cx, |s, window, cx| s.go_to(&id(3), window, cx));
    fake.run(cx);
    later(&mut fake, cx);
    assert!(there(cx));
}

#[gpui::test]
fn what_finishes_before_ones_eyes_is_no_reason(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = third_day(cx);
    fake.stage(&[(1, "working")]);
    fake.show(cx);
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(!there(cx));
}

#[gpui::test]
fn it_does_not_come_before_the_third_day(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    assert_eq!(written(&shell, cx), Star { days: 1, last_day: Some(today()), shown: false }, "the first day");
    for days in [0, 1] {
        used(days, &shell, cx);
        fake.show(cx);
        assert_eq!(written(&shell, cx).days, days + 1);
        finished_elsewhere(&mut fake, cx);
        later(&mut fake, cx);
        assert!(!there(cx) && !written(&shell, cx).shown, "day {}", days + 1);
    }
}

/// A window that only stands open behind others is not used.
#[gpui::test]
fn a_day_without_a_look_at_weavr_does_not_count(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    used(1, &shell, cx);
    cx.deactivate_window();
    fake.show(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.star.kept.days), 1);
    front(cx);
    fake.show(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.star.kept.days), 2);
}

/// Then Weavr was not just of use any more; the next time comes.
#[gpui::test]
fn a_moment_that_passed_is_not_made_up_for(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = third_day(cx);
    finished_elsewhere(&mut fake, cx);
    for _ in 0..70 {
        cx.simulate_keystrokes("a");
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
        assert!(!there(cx), "somebody types");
    }
    later(&mut fake, cx);
    assert!(!there(cx));
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    assert!(there(cx));
}

// ---- once ----

/// The next window reads the same file.
#[gpui::test]
fn it_comes_once_whatever_became_of_it(cx: &mut TestAppContext) {
    let ways: [Way<VisualTestContext>; 4] = [
        ("star", |cx| assert!(click_seen(cx, "Give a star"))),
        ("never", |cx| assert!(click_seen(cx, "Don't ask again"))),
        ("cross", |cx| {
            read_it(cx);
            press_cross(cx);
        }),
        ("nothing", |_| {}),
    ];
    for (way, answer) in ways {
        let mut next = cx.clone();
        let (mut fake, shell, cx) = asked(cx);
        answer(cx);
        assert_eq!(there(cx), way == "nothing", "{way}");
        if way != "nothing" {
            finished_elsewhere(&mut fake, cx);
            later(&mut fake, cx);
            assert!(!there(cx), "{way}: again in the same window");
        }
        let file = shell.read_with(cx, |s, _| s.settings_file.clone());
        let (mut fake, shell, cx) = at_work(&mut next);
        assert_eq!(shell.read_with(cx, |s, _| s.settings_file.clone()), file);
        assert!(shell.read_with(cx, |s, _| s.star.kept.shown), "{way}");
        fake.show(cx);
        finished_elsewhere(&mut fake, cx);
        later(&mut fake, cx);
        assert!(!there(cx), "{way}: in the next window");
    }
}

/// Else it would come again after the next start.
#[gpui::test]
fn it_does_not_come_where_that_cannot_be_written_down(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    let file = shell.read_with(cx, |s, _| file_beside(&s.settings_file));
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    let came = there(cx);
    std::fs::remove_dir(&file).unwrap();
    assert!(!came && shell.read_with(cx, |s, _| s.messages.is_empty()));
}

// ---- never in the way ----

#[gpui::test]
fn it_does_not_come_while_an_agent_waits(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = third_day(cx);
    fake.stage(&[(1, "working"), (3, "working")]);
    fake.show(cx);
    cx.deactivate_window();
    fake.stage(&[(1, "idle"), (3, "waiting")]);
    fake.show(cx);
    front(cx);
    later(&mut fake, cx);
    assert!(!there(cx));
    fake.stage(&[(1, "idle"), (3, "working")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(there(cx), "it was only that");
}

#[gpui::test]
fn it_does_not_come_over_a_window_nor_while_somebody_is_elsewhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    finished_elsewhere(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    later(&mut fake, cx);
    assert!(!there(cx) && !written(&shell, cx).shown, "something is open");
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    cx.deactivate_window();
    later(&mut fake, cx);
    assert!(!there(cx) && !written(&shell, cx).shown, "another program is in front");
    front(cx);
    later(&mut fake, cx);
    assert!(there(cx));
}

#[gpui::test]
fn it_does_not_come_on_the_page_of_the_first_start(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = window(cx);
    used(2, &shell, cx);
    fake.show(cx);
    shell.update(cx, |s, _| s.star.was_of_use(s.shown.now()));
    later(&mut fake, cx);
    assert!(part(cx, "band").is_none() && !written(&shell, cx).shown);
}

/// A new app, the skill, a question of a teammate: whichever is there, it is alone.
#[gpui::test]
fn it_never_stands_beside_another_line(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    let new_app = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.update(cx, |s, cx| {
            s.start_again = Some(Rc::new(|| false));
            s.app_replaced("9.9.9+bbbbbbb".into(), cx);
        });
    };
    new_app(&shell, cx);
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    assert!(!there(cx) && part(cx, "button Later").is_some());
    assert!(click_seen(cx, "Later"));
    later(&mut fake, cx);
    assert!(there(cx));
    new_app(&shell, cx);
    assert!(!there(cx) && click_seen(cx, "Later"));
    later(&mut fake, cx);
    assert!(!there(cx) && part(cx, "band").is_none(), "it does not come back");
}

#[gpui::test]
fn it_does_not_come_while_the_skill_is_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    shell.update(cx, |s, _| {
        let missing = r#"[{"tools": ["antigravity"], "state": "missing"}]"#;
        s.teaching.weavr = Some(Arc::new(move |_: &[&str]| Some(missing.into())));
    });
    let name = |fake: &mut Fake| fake.look.agents.iter_mut().flatten().for_each(|agent| agent.name = "Antigravity".into());
    fake.stage(&[(1, "working")]);
    name(&mut fake);
    fake.show(cx);
    cx.deactivate_window();
    fake.stage(&[(1, "idle")]);
    name(&mut fake);
    fake.show(cx);
    front(cx);
    later(&mut fake, cx);
    assert!(!there(cx) && part(cx, "button Install").is_some());
}

/// Whichever of the two is there first, the other one waits.
#[gpui::test]
fn the_question_about_the_count_and_this_never_stand_together(cx: &mut TestAppContext) {
    let open = || CountView { off_because: Some("not_answered".into()), question: COUNT_QUESTION, ..CountView::default() };
    let question = "words May Weavr count this computer?";
    let first = cx.clone();
    for count_first in [true, false] {
        let mut cx = first.clone();
        let (mut fake, shell, cx) = at_work(&mut cx);
        used(2, &shell, cx);
        // Without it the service is too old to ask.
        let contract = std::mem::take(&mut fake.look.contract);
        if count_first {
            fake.look.contract = contract;
        }
        fake.count = Some(open());
        fake.show(cx);
        if count_first {
            later(&mut fake, cx);
            assert!(part(cx, question).is_some());
        }
        finished_elsewhere(&mut fake, cx);
        later(&mut fake, cx);
        assert_eq!((part(cx, question).is_some(), there(cx)), (count_first, !count_first));
        fake.look.contract = contract;
        fake.show(cx);
        later(&mut fake, cx);
        assert_eq!((part(cx, question).is_some(), there(cx)), (count_first, !count_first));
        if !count_first {
            assert!(click_seen(cx, "Don't ask again"));
            later(&mut fake, cx);
            assert!(part(cx, question).is_some() && !there(cx));
        }
    }
}

#[gpui::test]
fn it_does_not_come_beside_a_question_of_a_teammate(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = third_day(cx);
    fake.log_in();
    fake.question(|_| {});
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    assert!(!there(cx) && !written(&shell, cx).shown);
}

/// It was shown, so it does not come back either.
#[gpui::test]
fn it_goes_when_somebody_is_needed_elsewhere(cx: &mut TestAppContext) {
    let ways: [Way<Fake>; 3] = [
        ("an agent waits", |fake| fake.stage(&[(1, "idle"), (3, "waiting")])),
        ("a teammate asks", |fake| {
            fake.log_in();
            fake.question(|_| {});
        }),
        ("the service is gone", |fake| fake.updates.send(Update::Down(Trouble::Lost)).unwrap()),
    ];
    let first = cx.clone();
    for (why, happens) in ways {
        let mut cx = first.clone();
        let (mut fake, _, cx) = third_day(&mut cx);
        fake.stage(&[(1, "working"), (3, "working")]);
        fake.show(cx);
        cx.deactivate_window();
        fake.stage(&[(1, "idle"), (3, "working")]);
        fake.show(cx);
        front(cx);
        later(&mut fake, cx);
        assert!(there(cx));
        happens(&mut fake);
        if why == "the service is gone" {
            fake.run(cx)
        } else {
            fake.show(cx)
        }
        assert!(!there(cx), "{why}");
        fake.stage(&[(1, "idle"), (3, "working")]);
        fake.look.questions = Some(Vec::new());
        fake.show(cx);
        later(&mut fake, cx);
        assert!(!there(cx), "{why}: it came back");
    }
}

// ---- what its buttons do ----

/// The page opens in the browser, and that is all.
#[gpui::test]
fn the_star_is_given_at_github_and_nothing_else_happens(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    let asked_before = fake.asked.len();
    assert!(click_seen(cx, "Give a star"));
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some(ADDRESS));
    fake.run(cx);
    assert_eq!(fake.asked.len(), asked_before, "{:?}", &fake.asked[asked_before..]);
    assert!(!there(cx) && shell.read_with(cx, |s, _| s.messages.is_empty()));
    assert!(cx.shown_system_notifications().is_empty());
}

#[gpui::test]
fn the_other_two_only_close_it(cx: &mut TestAppContext) {
    let first = cx.clone();
    for cross in [true, false] {
        let mut cx = first.clone();
        let (_fake, shell, cx) = asked(&mut cx);
        read_it(cx);
        if cross {
            press_cross(cx)
        } else {
            assert!(click(cx, "Don't ask again"))
        }
        assert!(!there(cx) && cx.opened_url().is_none());
        assert!(shell.read_with(cx, |s, _| s.messages.is_empty()));
        assert!(cx.shown_system_notifications().is_empty());
    }
}

/// It comes by itself, over what somebody was about to click.
#[gpui::test]
fn a_click_that_was_meant_for_the_terminal_does_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = third_day(cx);
    finished_elsewhere(&mut fake, cx);
    let mut waited = 0;
    while !there(cx) {
        waited += 1;
        assert!(waited < 20, "it never came");
        // Less than the time in which a click is not yet meant for it.
        cx.executor().advance_clock(Duration::from_millis(400));
        fake.run(cx);
    }
    assert!(click(cx, "Give a star") && click(cx, "Don't ask again"));
    press_cross(cx);
    assert!(there(cx) && cx.opened_url().is_none());
}

#[gpui::test]
fn what_is_typed_goes_to_the_terminal(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    fake.typed(1);
    read_it(cx);
    for key in ["a", "enter", "space"] {
        press(cx, key);
    }
    assert_eq!(fake.typed(1), "a\r ");
    assert!(there(cx) && cx.opened_url().is_none());
}

#[gpui::test]
fn it_is_there_in_turkish(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |_| {});
    used(2, &shell, cx);
    fake.show(cx);
    finished_elsewhere(&mut fake, cx);
    later(&mut fake, cx);
    let words = "words Weavr işine yaradıysa GitHub'da bir yıldız, başkalarının da onu bulmasını sağlar.";
    for one in [words, "button Yıldız ver", "button Bir daha sorma", "close star"] {
        assert!(part(cx, one).is_some(), "{one}");
    }
}

// ---- the page About ----

#[gpui::test]
fn the_same_page_is_always_reached_from_about(cx: &mut TestAppContext) {
    let first = cx.clone();
    for (lang, words) in [(Lang::En, "Star it on GitHub"), (Lang::Tr, "GitHub'da yıldız ver")] {
        for shown in [false, true] {
            let mut cx = first.clone();
            let (mut fake, shell, cx) = at_work_in(lang, &mut cx);
            cx.simulate_resize(size(px(1000.), px(700.)));
            shell.update(cx, |s, _| s.star.kept.shown = shown);
            shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::About, window, cx));
            fake.run(cx);
            assert!(click(cx, words), "{words}, shown {shown}");
            assert_eq!(cx.opened_url().as_deref(), Some(ADDRESS));
        }
    }
}
