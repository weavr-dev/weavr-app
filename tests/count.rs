//! The question about the daily count, its switch in the settings, and what the app says about
//! itself (`count-1`), with a made-up service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::rc::Rc;
use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::mods::store::Kept;
use weavr_app::ui::count::COUNTS;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_client::{COUNT_QUESTION, CountView, Request, Response};

const TITLE: &str = "May Weavr count this computer?";
const WHAT: &str = "What is sent";
const SWITCH: &str = "switch Daily count";
const FIXED: &str = "fixed Daily count";
const NO: &str = "Nothing is sent, and Weavr does not ask again.";
const YES: &str = "Thank you. You can change this in the settings at any time.";

fn open_question() -> CountView {
    CountView { off_because: Some("not_answered".into()), question: COUNT_QUESTION, ..CountView::default() }
}

fn off(why: &str) -> CountView {
    CountView { off_because: Some(why.into()), ..open_question() }
}

fn on() -> CountView {
    CountView { on: true, off_because: None, ..open_question() }
}

/// At work with a service that says this about the count; nothing was asked yet.
fn with(view: CountView, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| fake.count = Some(view))
}

/// So much later that whatever waited for quiet has come.
fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(3));
        fake.run(cx);
    }
}

fn asked(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = with(open_question(), cx);
    later(&mut fake, cx);
    assert!(there(cx));
    (fake, shell, cx)
}

fn part(cx: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak())
}

fn words(cx: &mut VisualTestContext, words: &str) -> bool {
    part(cx, &format!("words {words}")).is_some()
}

/// Whether the question is on the screen.
fn there(cx: &mut VisualTestContext) -> bool {
    let all = [format!("words {TITLE}"), "button Yes".into(), "button No".into()].map(|one| part(cx, &one).is_some());
    assert!(all == [true; 3] || all == [false; 3], "{all:?}");
    all[0]
}

fn asks(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::CountAsk))
}

fn answers(fake: &Fake) -> Vec<(u32, bool)> {
    let answer = |r: &Request| if let Request::CountAnswer { question, yes } = r { Some((*question, *yes)) } else { None };
    fake.asked.iter().filter_map(answer).collect()
}

fn about_count(request: &Request) -> bool {
    let answer = matches!(request, Request::CountAnswer { .. } | Request::CountApp { .. });
    answer || matches!(request, Request::CountStatus | Request::CountAsk)
}

fn told(fake: &Fake) -> Vec<(String, Vec<String>)> {
    let app =
        |r: &Request| if let Request::CountApp { version, mods } = r { Some((version.clone(), mods.clone())) } else { None };
    fake.asked.iter().filter_map(app).collect()
}

fn page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    fake.run(cx);
}

fn flip(fake: &mut Fake, cx: &mut VisualTestContext) {
    read_it(cx);
    let at = part(cx, SWITCH).expect("a switch that can be moved");
    cx.simulate_click(at.center(), Modifiers::default());
    fake.run(cx);
}

/// The service goes and comes back.
fn restart(fake: &mut Fake, cx: &mut VisualTestContext) {
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    fake.show(cx);
}

// ---- when it comes ----

#[gpui::test]
fn ac_5_the_question_comes_once_and_only_in_the_window_that_may_ask(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    fake.run(cx);
    assert!(!there(cx) && fake.count(about_count) == 0, "not while the window has just come");
    later(&mut fake, cx);
    assert!(there(cx));
    assert_eq!((asks(&fake), answers(&fake)), (1, vec![]));
    for _ in 0..3 {
        restart(&mut fake, cx);
        later(&mut fake, cx);
    }
    assert!(there(cx), "it stays until it is answered");
    assert_eq!(asks(&fake), 1);
}

/// Nor does one where updates by themselves are off (AC-6): the service says no in the same way.
#[gpui::test]
fn ac_5_the_second_window_and_the_next_start_do_not_ask(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    fake.question_shown = true;
    for _ in 0..4 {
        later(&mut fake, cx);
        assert!(!there(cx));
    }
    restart(&mut fake, cx);
    later(&mut fake, cx);
    assert!(!there(cx));
    assert_eq!(asks(&fake), 1, "it is not tried again");
}

/// To ask the service uses the question up, for every window and for good.
#[gpui::test]
fn ac_5_nobody_is_disturbed_and_the_question_is_not_used_up(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(open_question(), cx);
    cx.deactivate_window();
    later(&mut fake, cx);
    assert_eq!(fake.count(about_count), 0, "another window is in front");
    cx.update(|window, _| window.activate_window());

    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    later(&mut fake, cx);
    assert_eq!(asks(&fake), 0, "something is open");
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));

    for _ in 0..12 {
        cx.simulate_keystrokes("a");
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
    }
    assert_eq!(asks(&fake), 0, "somebody types");
    for _ in 0..12 {
        cx.simulate_click(point(px(700.), px(400.)), Modifiers::default());
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
    }
    assert_eq!(asks(&fake), 0, "somebody clicks");

    fake.log_in();
    fake.question(|_| {});
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(asks(&fake), 0, "a teammate's question waits");
    fake.look.questions = Some(Vec::new());
    fake.show(cx);
    assert!(!there(cx));
    later(&mut fake, cx);
    assert!(there(cx) && asks(&fake) == 1);
}

/// Between the two requests: the first one uses nothing up.
#[gpui::test]
fn ac_5_somebody_who_begins_to_type_meanwhile_is_asked_later(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    let mut held = fake.hold(|r| matches!(r, Request::CountStatus), cx);
    cx.simulate_keystrokes("a");
    held.remove(0).go_on(&mut fake, cx);
    assert_eq!(asks(&fake), 0);
    later(&mut fake, cx);
    assert!(there(cx) && asks(&fake) == 1);
}

#[gpui::test]
fn ac_5_a_question_that_is_this_windows_waits_until_nobody_is_disturbed(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    let mut held = fake.hold(|r| matches!(r, Request::CountAsk), cx);
    cx.simulate_keystrokes("a");
    held.remove(0).go_on(&mut fake, cx);
    assert!(!there(cx), "never over somebody who types");
    later(&mut fake, cx);
    assert!(there(cx));
    assert_eq!(asks(&fake), 1);
}

#[gpui::test]
fn ac_6_nothing_is_asked_where_nothing_would_be_sent(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(off("not_a_release"), cx);
    for why in ["not_a_release", "other_folder", "environment", "said_no", "a_later_reason"] {
        fake.count = Some(off(why));
        later(&mut fake, cx);
        assert!(!there(cx) && asks(&fake) == 0, "{why}");
    }
    assert_eq!(fake.count(about_count), 1, "it was looked once, and that was all");
}

#[gpui::test]
fn ac_6_whoever_said_yes_is_not_asked(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(on(), cx);
    later(&mut fake, cx);
    assert!(!there(cx) && asks(&fake) == 0);
}

/// A refusal, as inside a terminal of Weavr: no word, and no second try.
#[gpui::test]
fn a_service_that_refuses_is_not_asked_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(open_question(), cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    let mut held = fake.hold(|r| matches!(r, Request::CountAsk), cx);
    held.remove(0).answer(Response::Error { code: "refused_from_session".into() }, cx);
    later(&mut fake, cx);
    assert!(!there(cx) && asks(&fake) == 1);
    assert!(shell.read_with(cx, |s, _| s.messages.is_empty()));
}

// ---- how it stands there ----

#[gpui::test]
fn ac_7_what_is_typed_goes_to_the_terminal_and_answers_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    fake.typed(1);
    read_it(cx);
    for key in ["a", "enter", "space", "escape", "y", "n", "tab"] {
        press(cx, key);
    }
    fake.run(cx);
    assert_eq!(fake.typed(1), "a\r \u{1b}yn\t");
    assert!(there(cx) && answers(&fake).is_empty());
}

/// Where Tab leaves the terminal, because the program in it has ended, the first stop of the band
/// is neither yes nor no.
#[gpui::test]
fn ac_7_the_first_stop_of_the_keyboard_is_no_answer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    let stops = shell.read_with(cx, |_, _| ["count-sent", "count-yes", "count-no"]);
    let mut seen = Vec::new();
    end(&fake, 1, weavr_app::link::End::Exited(Some(0)));
    a_while_later(cx);
    for _ in 0..40 {
        press(cx, "tab");
        cx.run_until_parked();
        let on =
            cx.update(|window, cx| stops.into_iter().find(|id| cx.global::<weavr_app::ui::stops::Stops>().is_on(id, window)));
        seen.extend(on);
    }
    assert_eq!(seen.first(), Some(&"count-sent"), "{seen:?}");
    fake.run(cx);
    assert!(answers(&fake).is_empty());
}

#[gpui::test]
fn ac_7_yes_and_no_are_the_same_and_neither_is_chosen(cx: &mut TestAppContext) {
    let (_, _, cx) = asked(cx);
    let [yes, no] = ["button Yes", "button No"].map(|one| part(cx, one).unwrap());
    assert_eq!((yes.size, yes.top()), (no.size, no.top()));
    let on =
        |id, cx: &mut VisualTestContext| cx.update(|window, cx| cx.global::<weavr_app::ui::stops::Stops>().is_on(id, window));
    assert!(!on("count-yes", cx) && !on("count-no", cx));
}

/// It comes by itself, over what somebody was about to click.
#[gpui::test]
fn ac_7_a_click_that_was_meant_for_the_terminal_answers_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    fake.run(cx);
    assert!(there(cx));
    for button in ["Yes", "No", WHAT] {
        assert!(click(cx, button));
    }
    fake.run(cx);
    assert!(there(cx) && answers(&fake).is_empty());
    assert!(!words(cx, "Daily count"));
}

/// It comes back as it came: not over somebody who types while the other one goes.
#[gpui::test]
fn another_band_stands_there_first_and_the_question_comes_back_after_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    assert!(!there(cx) && click_seen(cx, "Later"));
    assert!(!there(cx), "somebody clicked just now");
    later(&mut fake, cx);
    assert!(there(cx));

    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    assert!(!there(cx));
    fake.show(cx);
    for _ in 0..8 {
        cx.simulate_keystrokes("a");
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
        assert!(!there(cx), "the service came back while somebody typed");
    }
    let mut waited = 0;
    while !there(cx) {
        waited += 1;
        assert!(waited < 20, "it never came back");
        // Less than the time in which a click is not yet meant for it.
        cx.executor().advance_clock(Duration::from_millis(400));
        fake.run(cx);
    }
    assert!(click(cx, "Yes"), "it stands there again just now");
    fake.run(cx);
    assert_eq!((answers(&fake), asks(&fake)), (vec![], 1));
}

#[gpui::test]
fn it_does_not_come_while_another_band_is_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(open_question(), cx);
    shell.update(cx, |s, cx| {
        s.start_again = Some(Rc::new(|| false));
        s.app_replaced("9.9.9+bbbbbbb".into(), cx);
    });
    later(&mut fake, cx);
    assert_eq!(asks(&fake), 0);
    assert!(click_seen(cx, "Later"));
    later(&mut fake, cx);
    assert!(there(cx));
}

#[gpui::test]
fn where_it_would_take_too_much_room_it_is_not_asked(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(open_question(), cx);
    cx.simulate_resize(size(px(640.), px(240.)));
    later(&mut fake, cx);
    assert_eq!(asks(&fake), 0);
    cx.simulate_resize(size(px(1000.), px(700.)));
    later(&mut fake, cx);
    assert!(there(cx));
    // Smaller afterwards: its text is scrolled, and the buttons stay where they can be pressed.
    cx.simulate_resize(size(px(640.), px(240.)));
    let no = part(cx, "button No").unwrap();
    assert!(no.bottom() < px(44. + 98.) && click_seen(cx, "No"), "{no:?}");
    fake.run(cx);
    assert_eq!(answers(&fake), [(COUNT_QUESTION, false)]);
}

// ---- the answer ----

#[gpui::test]
fn a_yes_is_sent_once_with_the_number_of_the_question(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    assert!(click_seen(cx, "Yes"));
    let held = fake.hold(|r| matches!(r, Request::CountAnswer { .. }), cx);
    assert!(click(cx, "Yes") && click(cx, "No"), "it stands there until the service took the yes");
    held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
    fake.run(cx);
    assert_eq!(answers(&fake), [(COUNT_QUESTION, true)]);
    assert!(!there(cx) && words(cx, YES));
    later(&mut fake, cx);
    assert!(!there(cx) && asks(&fake) == 1);
}

#[gpui::test]
fn after_a_no_the_band_goes_at_once(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    assert!(click_seen(cx, "No"));
    let held = fake.hold(|r| matches!(r, Request::CountAnswer { .. }), cx);
    assert!(!there(cx) && !words(cx, NO));
    held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
    assert_eq!(answers(&fake), [(COUNT_QUESTION, false)]);
    assert!(words(cx, NO));
}

#[gpui::test]
fn a_yes_where_nothing_is_sent_says_so(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    fake.count = Some(off("environment"));
    assert!(click_seen(cx, "Yes"));
    fake.run(cx);
    let why = "Your yes is written down, but nothing is sent. Off for this computer: WEAVR_NO_COUNT is set.";
    assert!(!there(cx) && words(cx, why));
}

#[gpui::test]
fn after_a_refused_yes_the_question_stays(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    for (code, why) in [
        ("count_not_saved", "Your answer could not be written down. Check that the disk has room, then try again."),
        ("refused_from_session", "Only a person can do this, not a program in a terminal."),
    ] {
        fake.refuse_answer = Some(code);
        assert!(click_seen(cx, "Yes"));
        fake.run(cx);
        assert!(there(cx) && words(cx, why), "{code}");
    }
    fake.refuse_answer = Some("count_other_question");
    assert!(click_seen(cx, "Yes"));
    fake.run(cx);
    let why = "Your answer was not taken: this window is not of the same version as the local service. Restart Weavr, then choose again.";
    assert!(!there(cx) && words(cx, why), "nothing can be answered here");
}

#[gpui::test]
fn a_no_that_nobody_heard_can_be_said_again(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = asked(cx);
    assert!(click_seen(cx, "No"));
    drop(fake.hold(|r| matches!(r, Request::CountAnswer { .. }), cx));
    fake.run(cx);
    assert!(there(cx));
}

// ---- the settings ----

#[gpui::test]
fn ac_10_an_answer_in_the_settings_is_the_same_as_one_in_the_band(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = asked(cx);
    page(&mut fake, &shell, cx);
    flip(&mut fake, cx);
    assert_eq!(answers(&fake), [(COUNT_QUESTION, true)]);
    assert!(words(cx, "On.") && words(cx, YES));
    flip(&mut fake, cx);
    assert_eq!(answers(&fake), [(COUNT_QUESTION, true), (COUNT_QUESTION, false)], "without a question back");
    assert!(words(cx, "Off, because you said no.") && words(cx, NO));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(!there(cx));
}

#[gpui::test]
fn ac_10_an_answer_from_elsewhere_takes_the_question_away(cx: &mut TestAppContext) {
    for back in [false, true] {
        for view in [on(), off("said_no")] {
            let mut cx = cx.clone();
            let (mut fake, _, cx) = asked(&mut cx);
            fake.count = Some(view);
            if back {
                restart(&mut fake, cx);
            } else {
                cx.deactivate_window();
                cx.update(|window, _| window.activate_window());
            }
            fake.run(cx);
            assert!(!there(cx));
        }
    }
}

#[gpui::test]
fn the_page_says_why_it_is_off_and_moves_only_what_can_be_moved(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    let other = "This window is not of the same version as the local service. Restart Weavr to choose here.";
    let next = |view: CountView| CountView { question: COUNT_QUESTION + 1, ..view };
    for (view, says, moves) in [
        (off("not_answered"), "Off. Nothing is sent until you say yes.", true),
        (off("said_no"), "Off, because you said no.", true),
        (off("environment"), "Off for this computer: WEAVR_NO_COUNT is set.", false),
        (off("not_a_release"), "This Weavr was built by hand and is not counted.", false),
        (off("other_folder"), "This Weavr keeps its data in another folder and is not counted.", false),
        (off("a_later_reason"), other, false),
        (next(off("not_answered")), other, false),
        (next(off("said_no")), other, false),
        (on(), "On.", true),
        (next(on()), "On.", true),
    ] {
        fake.count = Some(view.clone());
        page(&mut fake, &shell, cx);
        assert!(words(cx, says), "{view:?}");
        assert_eq!((part(cx, SWITCH).is_some(), part(cx, FIXED).is_some()), (moves, !moves), "{view:?}");
        assert!(!words(cx, "a_later_reason"));
    }
    fake.count = Some(CountView { last_day: Some("2026-12-25".into()), ..on() });
    page(&mut fake, &shell, cx);
    assert!(words(cx, "Last sent on 2026-12-25 (UTC)."));
}

#[gpui::test]
fn until_the_service_answered_there_is_no_switch(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(on(), cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Updates, window, cx));
    let held = fake.hold(|r| matches!(r, Request::CountStatus), cx);
    assert!(words(cx, "Daily count") && part(cx, SWITCH).is_none() && part(cx, FIXED).is_none());
    held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
    assert!(part(cx, SWITCH).is_some());
}

#[gpui::test]
fn ac_13_the_lines_are_those_of_the_service(cx: &mut TestAppContext) {
    let lines = [
        r#"{"format":1,"of":"weavr","version":"1.0.44","system":"windows"}"#,
        r#"{"format":1,"of":"mod","mod":"weavr-dev/mod-to-do"}"#,
        r#"{"format":1,"of":"app","version":"1.0.22","system":"windows"}"#,
    ];
    let view = CountView { messages: lines.map(str::to_owned).to_vec(), ..open_question() };
    let (mut fake, shell, cx) = with(view, cx);
    later(&mut fake, cx);
    assert!(click_seen(cx, WHAT));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Updates)))));
    assert!(words(cx, "This would be sent today:"));
    let tops = lines.map(|line| part(cx, &format!("words {line}")).unwrap_or_else(|| panic!("{line}")).top());
    assert!(tops.is_sorted(), "in its order");
    assert!(click_seen(cx, "Copy"));
    let copied = cx.update(|_, cx| cx.read_from_clipboard()).unwrap().text().unwrap();
    assert_eq!(copied, lines.join("\n"));

    fake.count.as_mut().unwrap().on = true;
    page(&mut fake, &shell, cx);
    assert!(words(cx, "What belongs to today:"));
    // Closed again by the same button; the question is still there behind the page.
    fake.count = Some(open_question());
    page(&mut fake, &shell, cx);
    assert!(click_seen(cx, WHAT) && !words(cx, "This would be sent today:"));
}

/// Q-3: from the band to the very lines, in a window in which the page has to be scrolled.
#[gpui::test]
fn what_is_sent_leads_to_the_lines_and_the_question_waits(cx: &mut TestAppContext) {
    let line = r#"{"format":1,"of":"weavr","version":"1.0.44","system":"windows"}"#;
    let (mut fake, shell, cx) = with(CountView { messages: vec![line.into()], ..open_question() }, cx);
    fake.newer.automatic = true;
    later(&mut fake, cx);
    cx.simulate_resize(size(px(1000.), px(420.)));
    cx.run_until_parked();
    assert!(click_seen(cx, WHAT));
    fake.run(cx);
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    let page = cx.update(|_, cx| cx.global::<weavr_app::ui::stops::Stops>().scroll.bounds());
    let top = part(cx, "words Daily count").unwrap().top();
    assert!(top >= page.top() && top < page.top() + px(60.), "{top:?} in {page:?}");
    assert!(answers(&fake).is_empty());
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    assert!(there(cx));
}

// ---- other versions ----

/// Those from 16 on may know the questions, but take no yes.
#[gpui::test]
fn ac_14_an_older_service_is_asked_nothing_and_nothing_is_drawn(cx: &mut TestAppContext) {
    for contract in [15, 16, 17, COUNTS - 1] {
        let (mut fake, shell, cx) = at_work_after(cx, |fake| {
            fake.count = Some(open_question());
            fake.look.contract = contract;
        });
        shell.update(cx, |s, _| s.count.app = Some("1.0.22".into()));
        later(&mut fake, cx);
        page(&mut fake, &shell, cx);
        later(&mut fake, cx);
        assert!(!there(cx) && !words(cx, "Daily count"), "{contract}");
        assert_eq!(fake.count(about_count), 0, "{contract}");
    }
}

#[gpui::test]
fn ac_14_a_question_that_this_app_has_no_text_of_is_not_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(CountView { question: COUNT_QUESTION + 1, ..open_question() }, cx);
    later(&mut fake, cx);
    assert!(!there(cx) && asks(&fake) == 0);
    shell.update_in(cx, |s, window, cx| s.answer_count(true, window, cx));
    fake.run(cx);
    assert!(answers(&fake).is_empty(), "never a yes to it");
    fake.count.as_mut().unwrap().on = true;
    page(&mut fake, &shell, cx);
    flip(&mut fake, cx);
    assert_eq!(answers(&fake), [(COUNT_QUESTION, false)], "a no is always taken");
}

// ---- what the app says ----

#[gpui::test]
fn the_app_says_its_version_and_mods_without_a_word_on_the_screen(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(off("said_no"), cx);
    shell.update(cx, |s, _| s.count.app = Some("1.0.22".into()));
    later(&mut fake, cx);
    let first = ("1.0.22".to_owned(), Vec::new());
    assert_eq!(told(&fake), std::slice::from_ref(&first), "also without a yes: it stays on this computer");
    for _ in 0..10 {
        later(&mut fake, cx);
    }
    assert_eq!(told(&fake).len(), 1);
    cx.executor().advance_clock(Duration::from_secs(3600));
    fake.run(cx);
    assert_eq!(told(&fake), [first.clone(), first.clone()], "a new day may have begun");
    restart(&mut fake, cx);
    later(&mut fake, cx);
    assert_eq!(told(&fake).len(), 3, "the service starts anew");
    // A mod whose folder is not there is not on, whatever is noted.
    let noted = Kept { on: true, from: "elif/clock".into(), listed: Some(true), ..Kept::default() };
    shell.update(cx, |s, _| s.mods.decided.mods.insert("clock".into(), noted));
    later(&mut fake, cx);
    assert_eq!(told(&fake).len(), 3);
    fake.count = None;
    restart(&mut fake, cx);
    later(&mut fake, cx);
    assert!(shell.read_with(cx, |s, _| s.messages.is_empty()), "an error is no word either");
    assert_eq!(told(&fake).len(), 4, "and no second try");
}

#[gpui::test]
fn an_app_that_was_built_by_hand_says_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(on(), cx);
    later(&mut fake, cx);
    cx.executor().advance_clock(Duration::from_secs(3700));
    fake.run(cx);
    assert_eq!(told(&fake), []);
}
