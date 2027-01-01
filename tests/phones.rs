//! What this window does for notices on its owner's phones (`notify-1`): it says when somebody uses
//! it, and it has the switch. With a made-up service; the time is the test's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{
    Entity, Modifiers, MouseMoveEvent, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
    WindowVisibility, point, px,
};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::here::WANTS_TO_KNOW;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_app_model::here::EVERY;
use weavr_app_model::text::Lang;
use weavr_client::{PairCode, PairState, RemoteBrowser, RemoteStatus, Request, Response};

fn told(fake: &mut Fake, cx: &mut VisualTestContext) -> usize {
    fake.run(cx);
    let before = fake.count(|r| matches!(r, Request::PersonHere));
    fake.asked.retain(|r| !matches!(r, Request::PersonHere));
    before
}

type Act = fn(&mut VisualTestContext);

fn at(x: f32) -> Point<Pixels> {
    point(px(x), px(400.))
}

/// The system says where the pointer is.
fn pointer(cx: &mut VisualTestContext, x: f32) {
    cx.simulate_event(MouseMoveEvent { position: at(x), pressed_button: None, modifiers: Modifiers::default() });
}

/// At work for a while, with the pointer at 700; what was said until then is forgotten.
fn quiet(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work(cx);
    pointer(cx, 700.);
    cx.executor().advance_clock(EVERY);
    told(&mut fake, cx);
    (fake, shell, cx)
}

#[gpui::test]
fn every_use_of_the_window_is_told(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = quiet(cx);
    let uses: [(&str, Act); 5] = [
        ("a key", |cx| cx.simulate_keystrokes("a")),
        ("a command", |cx| cx.simulate_keystrokes("f1")),
        ("the pointer", |cx| pointer(cx, 500.)),
        ("a click", |cx| cx.simulate_click(at(500.), Modifiers::default())),
        ("the wheel", |cx| {
            let delta = ScrollDelta::Lines(point(0., 1.));
            cx.simulate_event(ScrollEvent { position: at(500.), delta, ..Default::default() });
        }),
    ];
    for (what, act) in uses {
        act(cx);
        assert_eq!(told(&mut fake, cx), 1, "{what}");
        cx.executor().advance_clock(EVERY);
    }
    // Also over something that lies over the whole window.
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    told(&mut fake, cx);
    pointer(cx, 600.);
    assert_eq!(told(&mut fake, cx), 1);
}

#[gpui::test]
fn it_is_told_at_most_every_twenty_seconds_and_not_by_a_timer(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    let mut all = 0;
    for second in 0..60 {
        cx.simulate_keystrokes("a");
        pointer(cx, 300. + second as f32);
        all += told(&mut fake, cx);
        cx.executor().advance_clock(Duration::from_secs(1));
    }
    assert_eq!(all, 3);
    for _ in 0..30 {
        cx.executor().advance_clock(EVERY);
        assert_eq!(told(&mut fake, cx), 0, "nobody did anything");
    }
}

/// The desk without its owner: agents write, the window is drawn again, and Windows repeats where
/// the pointer is.
#[gpui::test]
fn a_window_that_only_shows_something_says_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = quiet(cx);
    for n in 0..5 {
        fake.attached[0].screen.feed(b"more\r\n");
        let _ = fake.attached[0].dirty.send(());
        fake.stage(&[(1, if n % 2 == 0 { "working" } else { "waiting" })]);
        fake.show(cx);
        shell.update(cx, |_, cx| cx.notify());
        pointer(cx, 700.);
        cx.executor().advance_clock(EVERY);
    }
    assert_eq!(told(&mut fake, cx), 0);
}

#[gpui::test]
fn only_the_window_in_front_says_it_and_so_does_coming_there(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    cx.deactivate_window();
    pointer(cx, 500.);
    assert_eq!(told(&mut fake, cx), 0, "the pointer only passes over it");
    cx.executor().advance_clock(EVERY);
    cx.update(|window, _| window.activate_window());
    assert_eq!(told(&mut fake, cx), 1, "it came to the front");
    cx.executor().advance_clock(EVERY);
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    pointer(cx, 400.);
    assert_eq!(told(&mut fake, cx), 0, "minimised");
}

#[gpui::test]
fn an_older_service_and_one_that_is_gone_are_not_told(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = quiet(cx);
    fake.look.contract = WANTS_TO_KNOW - 1;
    fake.show(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 0);
    fake.look.contract = WANTS_TO_KNOW;
    fake.show(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 1);
    cx.executor().advance_clock(EVERY);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(told(&mut fake, cx), 0);
}

const SWITCH: &str = "switch Tell my phones when an agent has finished";

fn page(notices: Option<bool>, on: bool, cx: &mut TestAppContext) -> (Fake, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { on, notices, ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    fake.run(cx);
    (fake, cx)
}

fn flip(fake: &mut Fake, cx: &mut VisualTestContext) {
    read_it(cx);
    let place = cx.debug_bounds(SWITCH).expect("the switch").center();
    // The second one was not meant for what the first one led to.
    for _ in 0..2 {
        cx.simulate_click(place, Modifiers::default());
        fake.run(cx);
        fake.show(cx);
    }
}

fn changes(fake: &Fake) -> Vec<bool> {
    let one = |r: &Request| if let Request::RemoteNotices { on } = r { Some(*on) } else { None };
    fake.asked.iter().filter_map(one).collect()
}

/// It does not depend on remote access, and is not there for a service from before it.
#[gpui::test]
fn the_switch_is_on_the_page_about_remote_access(cx: &mut TestAppContext) {
    for remote in [false, true] {
        let (mut fake, cx) = page(Some(true), remote, cx);
        flip(&mut fake, cx);
        assert_eq!(changes(&fake), [false]);
        flip(&mut fake, cx);
        assert_eq!(changes(&fake), [false, true]);
    }
    let (_, cx) = page(None, true, cx);
    assert!(cx.debug_bounds(SWITCH).is_none());
}

#[gpui::test]
fn what_was_not_saved_is_said_in_words(cx: &mut TestAppContext) {
    let said = [
        ("remote_notices_failed", "Nothing was changed, for it could not be saved. Check the free disk space and try again."),
        (
            "remote_notices_not_saved",
            "Your phones hear nothing now, but this could not be saved: after a restart they may hear again.",
        ),
    ];
    for (code, words) in said {
        let (mut fake, cx) = page(Some(true), true, cx);
        fake.refuse = Some(code);
        flip(&mut fake, cx);
        assert!(cx.debug_bounds(format!("words {words}").leak()).is_some(), "{code}");
    }
}

#[gpui::test]
fn the_switch_is_there_in_turkish_too(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work_as(Lang::Tr, cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { notices: Some(false), ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("switch Bir ajan bitince telefonlarıma haber ver").is_some());
}

// ---- messages of the team on a phone (`conversation-9`) ----

const PHONE: &str = "Weavr app on Pixel 8";
const NAME: &str = "Pixel 8";
const YES: &str = "Let it read and write";
const TEXT: [&str; 3] = [
    "you will be able to read the messages of your teams that are kept on this computer, and to write in your name",
    "So can whoever holds that device",
    "an agent that runs here could use it to write to people",
];

fn device(id: &str, label: &str, messages: Option<bool>) -> RemoteBrowser {
    RemoteBrowser {
        app: Some(true),
        id: id.into(),
        label: label.into(),
        paired_at_ms: 1,
        last_used_at_ms: 1,
        remote_approval: None,
        remote_messages: messages,
    }
}

/// The page with these devices, of somebody who has a team.
fn devices(browsers: Vec<RemoteBrowser>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "hello")]);
        fake.look.remote = Some(RemoteStatus { on: true, browsers, ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| !s.desk.teams().is_empty()));
    (fake, shell, cx)
}

/// Its owner sees what each one is and since when, and can call it what they like.
#[gpui::test]
fn a_device_says_what_it_is_and_can_be_named(cx: &mut TestAppContext) {
    let mut browser = device("rbr_2", "Firefox · Linux", None);
    (browser.app, browser.paired_at_ms) = (Some(false), 1_767_225_600_000);
    let mut old = device("rbr_3", "Chrome", None);
    old.app = None;
    let (mut fake, shell, cx) = devices(vec![device("rbr_1", PHONE, None), browser, old], cx);
    assert!(is_there("words Phone app · paired 1 January 1970", cx));
    assert!(is_there("words Browser · paired 1 January 2026", cx));
    assert!(is_there("words paired 1 January 1970", cx), "of a service from before");
    let page =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Remote))));
    let rename = |cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_rename_device("rbr_1", PHONE, window, cx));
        cx.run_until_parked();
    };
    rename(cx);
    cx.simulate_keystrokes("escape");
    assert!(page(cx), "back to where it was");
    rename(cx);
    shell.update_in(cx, |s, window, cx| {
        let field = s.dialog_mut().unwrap().field.clone();
        field.update(cx, |field, cx| field.set("Işıl'ın telefonu", cx));
        s.finish_dialog(window, cx);
    });
    fake.run(cx);
    let named =
        |r: &&Request| matches!(r, Request::RemoteRename { browser, name } if browser == "rbr_1" && name == "Işıl'ın telefonu");
    assert_eq!(fake.asked.iter().filter(named).count(), 1);
    assert!(page(cx));
}

fn lets(fake: &Fake) -> Vec<(bool, Option<String>)> {
    let one = |r: &Request| {
        if let Request::RemoteMessages { on, browser } = r { Some((*on, browser.clone())) } else { None }
    };
    fake.asked.iter().filter_map(one).collect()
}

/// Presses it at once, whether or not somebody can have read what is there.
fn press_on(what: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let place = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(place, Modifiers::default());
    fake.run(cx);
    fake.show(cx);
}

fn is_there(what: &str, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

/// The words of the text before a yes, as the window has them.
fn text_is_there(cx: &mut VisualTestContext) -> bool {
    is_there(&format!("button {YES}"), cx)
}

#[gpui::test]
fn a_device_gets_the_messages_only_after_its_text_and_a_yes(cx: &mut TestAppContext) {
    let two = vec![device("web_1", PHONE, Some(false)), device("web_2", "Safari", Some(false))];
    let (mut fake, shell, cx) = devices(two, cx);
    let switch = format!("switch Read and write messages of my teams on {NAME}");
    assert!(!text_is_there(cx));
    read_it(cx);
    press_on(&switch, &mut fake, cx);
    assert!(text_is_there(cx));
    assert_eq!(lets(&fake), [], "the text comes first");
    let said = shell.read_with(cx, |_, cx| {
        let of = |key| weavr_app::ui::style::t(cx, key).to_string();
        ["remote.messages_can", "remote.messages_who", "remote.messages_not_here"].map(of)
    });
    for (text, said) in TEXT.iter().zip(said) {
        assert!(said.contains(text), "{text}: {said}");
        let said = said.replace("{browser}", NAME);
        assert!(is_there(&format!("words {said}"), cx), "{said}");
    }
    // Not yet, and then after all.
    read_it(cx);
    press_on("button Not now", &mut fake, cx);
    assert!(!text_is_there(cx));
    read_it(cx);
    press_on(&switch, &mut fake, cx);
    read_it(cx);
    press_on(&switch, &mut fake, cx);
    assert!(!text_is_there(cx), "the switch takes it away, too");
    read_it(cx);
    press_on(&switch, &mut fake, cx);
    // It has just come: this press was meant for what was there before.
    press_on(&format!("button {YES}"), &mut fake, cx);
    assert_eq!(lets(&fake), []);
    read_it(cx);
    press_on(&format!("button {YES}"), &mut fake, cx);
    assert_eq!(lets(&fake), [(true, Some("web_1".into()))]);
    assert!(!text_is_there(cx));
    // To take it back needs no text.
    read_it(cx);
    press_on(&switch, &mut fake, cx);
    assert_eq!(lets(&fake)[1..], [(false, Some("web_1".into()))]);
    assert!(!text_is_there(cx));
}

#[gpui::test]
fn an_older_service_has_no_switch_for_messages(cx: &mut TestAppContext) {
    let (_, _, cx) = devices(vec![device("web_1", PHONE, None)], cx);
    assert!(is_there(&format!("cut {PHONE}"), cx));
    assert!(!is_there(&format!("switch Read and write messages of my teams on {NAME}"), cx));
}

/// The page with a code that a phone uses now.
fn pairs(offer: u64, fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.new_browser_code(window, cx));
    let mut asked = fake.hold(|r| matches!(r, Request::RemotePair), cx);
    let code = PairCode("7K3M-Q2XV-9TBD-H4NE".into());
    asked.remove(0).answer(Response::RemoteCode { code, offer, expires_in_secs: 300 }, cx);
    let remote = fake.look.remote.as_mut().unwrap();
    (remote.offer, remote.pairing) = (offer, PairState::Waiting { expires_in_secs: 290 });
    fake.show(cx);
}

fn is_paired(id: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    let remote = fake.look.remote.as_mut().unwrap();
    remote.browsers.push(device(id, PHONE, Some(false)));
    remote.pairing = PairState::Paired { browser_id: id.into(), label: PHONE.into() };
    fake.show(cx);
}

/// One press while the phone is in the hand, and never on by itself.
#[gpui::test]
fn right_after_the_pairing_it_is_asked_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = devices(vec![device("web_1", "Safari", Some(false))], cx);
    pairs(1, &mut fake, &shell, cx);
    assert!(!text_is_there(cx));
    is_paired("web_2", &mut fake, cx);
    assert!(text_is_there(cx));
    assert!(is_there(&format!("words {NAME} is paired. Should it have the messages of your teams, too?"), cx));
    // Whoever pressed something else in that moment said no yes.
    press_on(&format!("button {YES}"), &mut fake, cx);
    assert_eq!(lets(&fake), []);
    cx.executor().advance_clock(Duration::from_secs(60));
    fake.show(cx);
    assert_eq!(lets(&fake), [], "it waits for its person");
    press_on(&format!("button {YES}"), &mut fake, cx);
    assert_eq!(lets(&fake), [(true, Some("web_2".into()))]);

    // The next phone is asked about anew, and a no is not asked about again.
    pairs(2, &mut fake, &shell, cx);
    is_paired("web_3", &mut fake, cx);
    read_it(cx);
    press_on("button Not now", &mut fake, cx);
    fake.show(cx);
    assert!(!text_is_there(cx));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    fake.show(cx);
    assert!(!text_is_there(cx));
    assert_eq!(lets(&fake).len(), 1);
}

#[gpui::test]
fn it_is_not_asked_where_nobody_expects_it(cx: &mut TestAppContext) {
    // Another page is open when the phone uses the code.
    let (mut fake, shell, cx) = devices(Vec::new(), cx);
    pairs(1, &mut fake, &shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    is_paired("web_1", &mut fake, cx);
    assert!(shell.read_with(cx, |s, _| s.phone_messages_shown().starts_with("None")));
    // The code was made elsewhere, by the command for example.
    let (mut fake, _, cx) = devices(Vec::new(), cx);
    fake.look.remote.as_mut().unwrap().offer = 5;
    is_paired("web_1", &mut fake, cx);
    assert!(!text_is_there(cx));
    // Also after one that was made here.
    let (mut fake, shell, cx) = devices(Vec::new(), cx);
    pairs(1, &mut fake, &shell, cx);
    fake.look.remote.as_mut().unwrap().offer = 2;
    is_paired("web_1", &mut fake, cx);
    assert!(!text_is_there(cx));
}

/// Whoever has no team has no messages to give away.
#[gpui::test]
fn without_a_team_nothing_is_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus { on: true, ..RemoteStatus::default() });
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Remote, window, cx));
    shell.update(cx, |s, _| s.desk = Default::default());
    pairs(1, &mut fake, &shell, cx);
    is_paired("web_1", &mut fake, cx);
    assert!(!text_is_there(cx));
    assert!(is_there(&format!("switch Read and write messages of my teams on {NAME}"), cx));
}

/// Turned on somewhere else, or the pairing gone: the text about it goes, too.
#[gpui::test]
fn the_text_stands_only_while_it_is_about_something(cx: &mut TestAppContext) {
    for gone in [false, true] {
        let (mut fake, _, cx) = devices(vec![device("web_1", PHONE, Some(false))], cx);
        read_it(cx);
        press_on(&format!("switch Read and write messages of my teams on {NAME}"), &mut fake, cx);
        assert!(text_is_there(cx));
        let remote = fake.look.remote.as_mut().unwrap();
        match gone {
            true => remote.browsers.clear(),
            false => remote.browsers[0].remote_messages = Some(true),
        }
        fake.show(cx);
        assert!(!text_is_there(cx));
    }
}

#[gpui::test]
fn a_switch_for_messages_that_was_not_saved_says_so(cx: &mut TestAppContext) {
    let said = [
        (
            false,
            "remote_messages_failed",
            "Nothing was turned on, for it could not be saved. Check the free disk space and try again.",
        ),
        (true, "remote_messages_not_saved", "It is off now, but this could not be saved: after a restart it may be on again."),
    ];
    for (on, code, words) in said {
        let (mut fake, _, cx) = devices(vec![device("web_1", PHONE, Some(on))], cx);
        fake.refuse = Some(code);
        read_it(cx);
        press_on(&format!("switch Read and write messages of my teams on {NAME}"), &mut fake, cx);
        if !on {
            read_it(cx);
            press_on(&format!("button {YES}"), &mut fake, cx);
        }
        assert!(is_there(&format!("words {words}"), cx), "{code}");
    }
}

/// M-7: only beside one's own, and together with how far it came.
#[gpui::test]
fn a_message_written_on_a_phone_says_so(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("can", true, "I look at it"), ("can", true, "Is anybody there?"), ("elif", true, "Yes")]);
        let messages = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        for (m, waits) in messages.iter_mut().zip([false, true, false]) {
            m.mine = m.login == "can";
            // What a service would never say of somebody else.
            m.written_on = Some(PHONE.into());
            m.waits_for = if waits { vec!["acc_elif".into()] } else { Vec::new() };
        }
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    assert!(is_there("words from Pixel 8", cx));
    // How far it came stands behind that, in the place of its own.
    let [phone, waits, place] = ["words from Pixel 8", "words waits until this computer is on: @elif", "state msg_1"]
        .map(|what| cx.debug_bounds(what).unwrap());
    assert!(place.contains(&phone.center()) && place.contains(&waits.center()), "{phone:?} {waits:?} in {place:?}");
    let marks = shell.read_with(cx, |s, _| s.talks.messages.iter().map(|m| m.written_on.is_some()).collect::<Vec<_>>());
    assert_eq!(marks, [true, true, false]);
}
