//! Sharing one terminal live from the share window (`remote-2` R-1, R-2): the two choices, the
//! warning that has to have been on the screen, and the code for the other person.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::share::{Form, May, Teammate, Who};
use weavr_app_model::text::{Lang, Texts};
use weavr_client::{PairCode, PairState, RemoteShared, RemoteStatus, Request, Response, ShareWhat};
use weavr_types::{ApprovalMode, Capability, iso8601_utc};

const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";
const WATCH: &str = "watch the whole terminal live, without typing";
const TYPE: &str = "watch the whole terminal live and type in it";
/// So high that all of the window fits, and a note at the foot reaches into it.
const HIGH: f32 = 740.;

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

/// Whether some text of the window has these words, in either language.
fn says(cx: &mut VisualTestContext, words: &str) -> bool {
    there(cx, &format!("words {words}"))
}

fn choose(cx: &mut VisualTestContext, label: &str) {
    cx.run_until_parked();
    let selector: &'static str = format!("choice {label}").leak();
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("no {label}")).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// The share window for the terminal `api`, with elif and deniz in the team.
fn sharing_in(lang: Lang, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_as(lang, cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus::default());
    });
    open(&mut fake, &shell, cx);
    (fake, shell, cx)
}

fn sharing(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    sharing_in(Lang::En, cx)
}

/// Opens it as a build does that can share a terminal live in both ways. This one cannot.
fn open(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    open_with(&[May::Watch, May::Type], fake, shell, cx);
}

/// Opens it as a build does that opens these ways.
fn open_with(may: &[May], fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    shell.update(cx, |s, cx| {
        let Some(Overlay::Share(form)) = &mut s.overlay else { panic!("no window") };
        *form = Form::new(form.places.clone(), may.to_vec());
        s.settle_share();
        cx.notify();
    });
    cx.run_until_parked();
    read_it(cx);
}

fn grants(fake: &Fake) -> Vec<&Request> {
    fake.asked.iter().filter(|r| matches!(r, Request::Grant { .. })).collect()
}

/// A quarter of an hour from the first test.
fn end() -> String {
    static AT: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    iso8601_utc(*AT.get_or_init(|| now_ms() + 900_000))
}

/// What the service answers when a terminal is shared live.
fn shared_live() -> Response {
    let grant = json!({"id": "grt_1", "grantee": "deniz", "session_alias": "api", "expires_at": end()});
    Response::SharedLive { grant, code: PairCode(CODE.into()), expires_in_secs: 290 }
}

fn known(code: PairState, used: bool, ended: bool) -> RemoteStatus {
    let shared = RemoteShared {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: id(1),
        alias: "api".into(),
        types: false,
        since_ms: now_ms(),
        expires_at: end(),
        code,
        used_at_ms: used.then(|| now_ms() - 3 * 60_000 - 1000),
        visits: u32::from(used),
        here: false,
        last_here_ms: used.then(now_ms),
        typed: false,
        on_sign: false,
        ended,
    };
    RemoteStatus { shared: vec![shared], ..RemoteStatus::default() }
}

fn waiting() -> RemoteStatus {
    known(PairState::Waiting { expires_in_secs: 290 }, false, false)
}

/// Shares `api` live with deniz, and answers.
fn share(fake: &mut Fake, reply: Response, cx: &mut VisualTestContext) {
    choose(cx, "@deniz");
    choose(cx, WATCH);
    assert!(click(cx, "Share"));
    let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
    asked.answer(reply, cx);
    fake.run(cx);
}

/// What this app opens of the ways to share a terminal live. The copy of the core in `core/` says
/// so, and nothing opens by accident: a copy that opens one turns the test below red, and whoever
/// renews it adds the way here, in the same change. Typing stays closed (`remote-2` D-2).
const OPENS: &[May] = &[May::Watch];

/// AC-12: this build is like a release. It offers what it opens and nothing else, whoever is chosen.
#[gpui::test]
fn ac_12_the_window_offers_only_what_a_release_opens(cx: &mut TestAppContext) {
    assert_eq!(May::open(), OPENS);
    assert!(!Capability::Control.is_open(), "it is built with the feature that opens typing");
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
    fake.run(cx);
    read_it(cx);
    choose(cx, "@deniz");
    assert!(there(cx, "choice only see it and its state"));
    for (may, choice) in [(May::Watch, WATCH), (May::Type, TYPE)] {
        assert_eq!(there(cx, &format!("choice {choice}")), OPENS.contains(&may), "{choice}");
    }
    assert!(!there(cx, "choice 15 minutes"));
    assert!(click(cx, "Share"));
    fake.run(cx);
    let asked = grants(&fake);
    assert!(matches!(&asked[..], [Request::Grant { capabilities, .. }] if !capabilities.iter().any(|c| c.is_live())));
}

/// AC-12: where only watching is open, nothing in the window speaks of typing as something that they
/// could do, and it takes nobody who may.
#[gpui::test]
fn ac_12_where_only_watching_is_open_nobody_is_let_type(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_as(Lang::En, cx, |fake| {
        fake.log_in();
        fake.look.remote = Some(RemoteStatus::default());
    });
    open_with(&[May::Watch], &mut fake, &shell, cx);
    choose(cx, "@deniz");
    assert!(there(cx, &format!("choice {WATCH}")) && !there(cx, &format!("choice {TYPE}")));
    shell.update(cx, |s, cx| {
        let Some(Overlay::Share(form)) = &mut s.overlay else { panic!("no window") };
        form.choose_may(May::Type);
        assert_eq!(form.may(), May::See);
        cx.notify();
    });
    choose(cx, WATCH);
    assert!(says(cx, "They cannot type.") && !says(cx, "type in it"));
    assert!(click(cx, "Share"));
    fake.run(cx);
    let asked = grants(&fake);
    let [Request::Grant { capabilities, .. }] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!(capabilities, &[Capability::Discover, Capability::Status, Capability::View]);
}

/// AC-8: this build opens watching. Where it cannot be had it is seen all the same, with the reason,
/// and a press on it chooses nothing.
#[gpui::test]
fn ac_8_what_cannot_be_watched_says_why(cx: &mut TestAppContext) {
    for (lang, watch, project, everyone, reasons) in [
        (
            Lang::En,
            WATCH,
            "All of shop-api",
            "Everyone in Shop",
            ["Only for a single terminal: choose it above.", "Only for one person, not for everyone."],
        ),
        (
            Lang::Tr,
            "tüm terminali canlı izlesin, yazamasın",
            "shop-api çalışma alanı",
            "Shop ekibindeki herkes",
            ["Yalnızca tek bir terminal için: yukarıdan onu seç.", "Yalnızca bir kişi için; herkesle olmaz."],
        ),
    ] {
        let (mut fake, shell, cx) = at_work_as(lang, cx, Fake::log_in);
        cx.simulate_resize(size(px(1440.), px(900.)));
        shell.update_in(cx, |s, window, cx| s.run(Command::Share, window, cx));
        fake.run(cx);
        choose(cx, "@deniz");
        let closed: &'static str = format!("closed {watch}").leak();
        assert!(there(cx, &format!("choice {watch}")) && !there(cx, closed));
        choose(cx, project);
        assert!(there(cx, closed) && !there(cx, &format!("choice {watch}")) && says(cx, reasons[0]));
        choose(cx, everyone);
        assert!(says(cx, &reasons.join(" ")));
        let may = |cx: &mut VisualTestContext| {
            shell.read_with(cx, |s, _| match &s.overlay {
                Some(Overlay::Share(form)) => form.may(),
                _ => panic!("no window"),
            })
        };
        let place = cx.debug_bounds(closed).unwrap().center();
        cx.simulate_click(place, Modifiers::default());
        assert_eq!(may(cx), May::Ask);
    }
}

/// The window of a workspace has no terminal in it, and says where one is shared.
#[gpui::test]
fn ac_8_the_window_of_a_workspace_says_where_a_terminal_is_shared(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, Fake::log_in);
    shell.update_in(cx, |s, window, cx| s.open_share_project(std::path::Path::new(API), window, cx));
    fake.run(cx);
    assert!(there(cx, &format!("closed {WATCH}")));
    assert!(says(cx, "Only for a single terminal: right-click the one you mean and choose Share…"));
}

/// R-15: who minimises the window ends the watching. That is said before it is shared.
#[gpui::test]
fn r_15_before_sharing_it_says_that_the_window_has_to_stay(cx: &mut TestAppContext) {
    let (_fake, _, cx) = sharing(cx);
    let stays =
        "After you share it you get a code to tell them. They see the screen only while Weavr is open here and not minimised.";
    choose(cx, "@deniz");
    assert!(!says(cx, stays));
    choose(cx, WATCH);
    assert!(says(cx, stays));
}

/// A service or a server from before watching was open.
#[gpui::test]
fn who_does_not_know_this_kind_of_sharing_is_named(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    share(&mut fake, Response::Error { code: "server:capability_unavailable".into() }, cx);
    let words = "The local service or the server does not know this kind of sharing yet, so nothing is shared. Update Weavr and try again.";
    assert!(says(cx, words) && !says(cx, CODE));
}

/// The service forgets what the account before shared, and says nothing of its code any more.
#[gpui::test]
fn the_code_goes_with_the_account_that_shared_it(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    share(&mut fake, shared_live(), cx);
    fake.look.remote = Some(waiting());
    fake.show(cx);
    assert!(says(cx, CODE));
    fake.log_in_as("elif", "acc_elif");
    fake.look.remote = Some(RemoteStatus::default());
    fake.show(cx);
    assert!(!says(cx, CODE) && says(cx, "The sharing ended before anybody used the code. Nothing is shared."));
}

/// AC-5, R-8: before the service has told of it, too.
#[gpui::test]
fn ac_5_the_key_ends_a_sharing_whose_code_was_just_made(cx: &mut TestAppContext) {
    for told in [false, true] {
        let (mut fake, _, cx) = sharing(cx);
        share(&mut fake, shared_live(), cx);
        assert!(there(cx, &format!("words {CODE}")) || says(cx, CODE), "its code is on the screen");
        if told {
            fake.look.remote = Some(waiting());
            fake.show(cx);
        }
        fake.asked.clear();
        press(cx, "ctrl-shift-k");
        fake.run(cx);
        let ended = |r: &Request| matches!(r, Request::Revoke { grant_id, capability: None } if grant_id == "grt_1");
        assert_eq!(fake.asked.iter().filter(|r| ended(r)).count(), 1, "{told}: {:?}", fake.asked);
        // Once it is over there is nothing left to end.
        fake.look.remote = Some(known(PairState::Withdrawn, false, true));
        fake.show(cx);
        fake.asked.clear();
        press(cx, "ctrl-shift-k");
        fake.run(cx);
        assert_eq!(fake.asked.iter().filter(|r| ended(r)).count(), 0, "{told}");
    }
}

/// AC-4: words that lie under a note were not on the screen, from its first moment on. Once it is
/// closed they were, and nothing else has to be done.
#[gpui::test]
fn ac_4_what_a_note_covers_was_not_read(cx: &mut TestAppContext) {
    let read_on = "Read to the end first: the whole text has to have been on the screen. Scroll it, make this window larger, or close what lies over it.";
    let seen = "Live: @deniz sees everything that is on this screen from now on, also keys, addresses and private files that you or your agent open there. What they have seen cannot be taken back.";
    let (mut fake, shell, cx) = sharing(cx);
    choose(cx, "@deniz");
    // All of it fits, and the note at the foot reaches into it.
    cx.simulate_resize(size(px(640.), px(HIGH)));
    // The words and the note come in the same moment.
    shell.update(cx, |s, _| {
        let Some(Overlay::Share(form)) = &mut s.overlay else { panic!("no window") };
        form.choose_may(May::Watch);
    });
    let other = RemoteShared { grant_id: "grt_9".into(), login: "elif".into(), ..waiting().shared.remove(0) };
    fake.look.remote = Some(RemoteStatus { shared: vec![other], ..RemoteStatus::default() });
    fake.show(cx);
    assert!(says(cx, seen));
    let mut shares = |cx: &mut VisualTestContext| {
        assert!(click(cx, "Share"));
        !fake.hold(|r| matches!(r, Request::Grant { .. }), cx).is_empty()
    };
    assert!(!shares(cx) && says(cx, read_on));
    read_it(cx);
    let note = cx.debug_bounds("begun").expect("the note is there").origin;
    cx.simulate_click(note + gpui::point(px(60.), px(14.)), Modifiers::default());
    assert!(!there(cx, "begun"));
    assert!(!says(cx, read_on));
    assert!(shares(cx));
}

/// R-1, AC-9: neither is made beforehand; each says what it means in the words of `weavr grant`.
#[gpui::test]
fn r_1_a_terminal_is_shared_live_with_one_person(cx: &mut TestAppContext) {
    let seen = "Live: @deniz sees everything that is on this screen from now on, also keys, addresses and private files that you or your agent open there. What they have seen cannot be taken back.";
    let types = "They can do everything you can do in this terminal: run commands, read and change your files, use what you are logged in to, answer your agent's questions, and through it reach your other terminals. Weavr approves nothing in between. What they start may go on running after the sharing ends. Share it only with someone you would let sit at your computer.";
    let watches = "They cannot type.";
    let (mut fake, _, cx) = sharing(cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    choose(cx, "@deniz");
    assert!(!says(cx, seen), "nothing of it is chosen by itself");
    for (choice, says_this, not_this) in [(WATCH, watches, types), (TYPE, types, watches)] {
        choose(cx, choice);
        assert!(says(cx, seen) && says(cx, says_this) && !says(cx, not_this), "{choice}");
        assert!(there(cx, "choice 15 minutes") && there(cx, "choice 1 hour") && !there(cx, "choice 4 hours"));
        assert!(says(cx, "It ends in 15 minutes. You can take it back at any time."));
        // Nothing is approved piece by piece, and the list does not say what is not so any more.
        assert!(!there(cx, "choice each question") && !says(cx, "watch a terminal or type into it"));
        // For whoever may type it lists nothing that they cannot do.
        assert_eq!(says(cx, "type in it, or see your other terminals"), choice == WATCH);
        assert_eq!(says(cx, "type in it"), choice == TYPE);
    }
    choose(cx, "1 hour");
    assert!(click(cx, "Share"));
    let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
    let capabilities = vec![Capability::Discover, Capability::Status, Capability::View, Capability::Control];
    let wanted = Request::Grant {
        grantee: Some("deniz".into()),
        what: ShareWhat::Session(id(1)),
        capabilities,
        duration_secs: Some(3600),
        mode: ApprovalMode::Manual,
        team: Some("team_1".into()),
    };
    assert_eq!(asked.request, wanted);
}

/// AC-4: every line has to have been on the screen, for each choice and person anew. The keyboard
/// reaches the button without passing them.
#[gpui::test]
fn ac_4_a_terminal_cannot_be_shared_before_its_warning_was_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing_in(Lang::Tr, cx);
    cx.simulate_resize(size(px(640.), px(420.)));
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(1.5, window, cx));
    // The last button has the keyboard, and is pressed.
    let press_share = |fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            window.focus(&s.panel.clone(), cx);
            cx.notify();
        });
        cx.run_until_parked();
        press(cx, "shift-tab");
        cx.run_until_parked();
        press(cx, "enter");
        !fake.hold(|r| matches!(r, Request::Grant { .. }), cx).is_empty()
    };
    let change = |may, who: &str, cx: &mut VisualTestContext| {
        shell.update(cx, |s, cx| {
            let Some(Overlay::Share(form)) = &mut s.overlay else { panic!("no window") };
            form.choose(Who::One(Teammate { account: format!("acc_{who}"), ..who.into() }));
            form.choose_may(may);
            cx.notify();
        });
        cx.run_until_parked();
    };
    let page = |times: usize, key: &'static str, cx: &mut VisualTestContext| {
        for _ in 0..times {
            press(cx, key);
            cx.run_until_parked();
        }
    };
    let read_on =
        "Önce sonuna kadar oku: metnin tamamı ekranda görünmüş olmalı. Metni kaydır, bu pencereyi büyüt ya da üstündekini kapat.";
    for (may, who) in [(May::Type, "deniz"), (May::Watch, "deniz"), (May::Watch, "elif"), (May::Watch, "deniz")] {
        change(may, who, cx);
        assert!(!press_share(&mut fake, cx), "{may:?} {who}: nobody read it");
        assert!(says(cx, read_on), "{may:?} {who}");
        assert!(!press_share(&mut fake, cx), "{may:?} {who}: also when it is pressed again");
        page(12, "pageup", cx);
        assert!(!press_share(&mut fake, cx), "{may:?} {who}: what is between was not seen");
    }
    change(May::Type, "deniz", cx);
    page(12, "pageup", cx);
    page(1, "pagedown", cx);
    assert!(!press_share(&mut fake, cx), "a part of it was not seen");
    assert!(says(cx, read_on));
    page(12, "pageup", cx);
    // It goes with the last line.
    let mut pages = 0;
    while says(cx, read_on) {
        page(1, "pagedown", cx);
        pages += 1;
        assert!(pages < 12, "it was read");
    }
    // Somebody else and back again, with the warning below what is seen: it is said once more.
    page(12, "pageup", cx);
    change(May::Type, "elif", cx);
    change(May::Type, "deniz", cx);
    assert!(!press_share(&mut fake, cx), "it was for another choice");
    page(12, "pageup", cx);
    page(12, "pagedown", cx);
    assert!(press_share(&mut fake, cx), "all of it was there");
    // Nothing came of it. Who tries again has read it.
    assert!(press_share(&mut fake, cx), "nothing has changed");
}

/// In a window of the usual size it is all there at once, in either language.
#[gpui::test]
fn ac_4_the_whole_warning_fits_the_usual_window(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing_in(Lang::Tr, cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    shell.update(cx, |_, cx| cx.notify());
    choose(cx, "tüm terminali canlı izlesin ve ona yazsın");
    assert!(click(cx, "Paylaş"));
    assert_eq!(fake.hold(|r| matches!(r, Request::Grant { .. }), cx).len(), 1);
}

/// D-4: the window that shared it shows the code once, with what the other person has to do.
#[gpui::test]
fn the_code_is_there_until_it_was_used(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    share(&mut fake, shared_live(), cx);
    fake.look.remote = Some(waiting());
    fake.show(cx);
    assert!(says(cx, "The code for @deniz") && says(cx, CODE));
    let until = weavr_app::clock::time_of_day(weavr_app_model::time::from_iso(&end()).unwrap());
    let how = format!(
        "api is shared with @deniz, until {until}. They open it in Weavr under \"Team shares\", or in a browser at https://weavr.example under \"Sharing\", \"With me\". There they type this code:"
    );
    assert!(says(cx, &how), "{how}");
    assert!(says(
        cx,
        "Tell them the code yourself, by a call or a chat. It works once and for 5 minutes; if nobody used it by then, the sharing ends by itself."
    ));
    assert!(click_seen(cx, "Copy the code"));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some(CODE));
    assert!(says(cx, CODE), "it stays open");
    // Used, and also when they are gone again.
    fake.look.remote = Some(known(PairState::Paired { browser_id: "b1".into(), label: "Firefox".into() }, true, false));
    fake.show(cx);
    assert!(says(cx, "@deniz used the code 3 min ago and can open api until the sharing ends."));
    assert!(!says(cx, CODE) && !there(cx, "button Copy the code"));
    assert!(click_seen(cx, "Close"));
    assert!(!there(cx, "over"));
    cx.executor().advance_clock(Duration::from_secs(5));
    assert!(!there(cx, "over"), "closed, it is not kept");
}

/// AC-14: also when it was mistyped too often, or nobody used it.
#[gpui::test]
fn ac_14_the_code_window_says_what_came_of_the_code(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing(cx);
    share(&mut fake, shared_live(), cx);
    for (code, words) in [
        (
            PairState::UsedUp,
            "The code was mistyped too often and does not work any more. Nothing is shared; share again for a new code.",
        ),
        (PairState::Expired, "Nobody used the code in time. Nothing is shared; share again for a new code."),
        (PairState::Withdrawn, "The sharing ended before anybody used the code. Nothing is shared."),
    ] {
        fake.look.remote = Some(known(code, false, true));
        fake.show(cx);
        shell.update(cx, |_, cx| cx.notify());
        assert!(says(cx, words), "{words}");
        assert!(!says(cx, CODE));
    }
}

/// What was meant for the terminal, or for the window before, does not close the only place where
/// the code is; neither does a click beside it.
#[gpui::test]
fn the_code_is_not_lost_by_a_key_that_was_meant_for_something_else(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    share(&mut fake, shared_live(), cx);
    press(cx, "escape");
    assert!(says(cx, CODE));
    let over = cx.debug_bounds("over").unwrap();
    cx.simulate_click(gpui::point(over.left() - px(30.), over.center().y), Modifiers::default());
    assert!(says(cx, CODE));
    press(cx, "enter");
    assert_eq!(cx.read_from_clipboard(), None);
    read_it(cx);
    press(cx, "enter");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some(CODE), "the keyboard is on Copy");
    press(cx, "escape");
    assert!(!says(cx, CODE));
}

/// The cross in its corner is as good as its button.
#[gpui::test]
fn the_code_window_closes_by_its_cross(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    share(&mut fake, shared_live(), cx);
    for seen in [false, true] {
        let title = cx.debug_bounds("words The code for @deniz").expect("no title");
        cx.simulate_click(gpui::point(title.right() + px(25.), title.center().y), Modifiers::default());
        assert_eq!(says(cx, CODE), !seen);
        read_it(cx);
    }
    cx.executor().advance_clock(Duration::from_secs(3));
    assert!(!says(cx, CODE), "it does not come again");
}

/// Nobody types into a window that came by itself, and no code is lost behind another.
#[gpui::test]
fn the_code_waits_for_the_window_that_is_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing(cx);
    choose(cx, "@deniz");
    choose(cx, WATCH);
    assert!(click(cx, "Share"));
    let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Look, window, cx));
    asked.answer(shared_live(), cx);
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    assert!(!says(cx, CODE));
    press(cx, "escape");
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(says(cx, CODE));
    // Another window took its place, and nobody closed it.
    shell.update_in(cx, |s, window, cx| s.run(Command::Settings, window, cx));
    assert!(!says(cx, CODE));
    press(cx, "escape");
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(says(cx, CODE));
}

/// AC-15, R-16: the window that began a sharing shows its code and does not warn of it, also when
/// the service told of it first. Without an answer it is not known whose it is.
#[gpui::test]
fn ac_15_a_window_does_not_warn_of_its_own_sharing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = sharing(cx);
    for (reply, warns) in [(shared_live(), false), (Response::Error { code: "share_failed".into() }, true)] {
        choose(cx, "@deniz");
        choose(cx, WATCH);
        assert!(click(cx, "Share"));
        let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
        let mut status = waiting();
        status.shared[0].grant_id = if warns { "grt_2".into() } else { "grt_1".into() };
        fake.look.remote = Some(status);
        fake.show(cx);
        assert!(!there(cx, "button End sharing"), "not before the answer");
        // The service has nothing new to say after it.
        asked.answer(reply, cx);
        assert_eq!(there(cx, "button End sharing"), warns);
        assert_eq!(says(cx, CODE), !warns);
        if !warns {
            read_it(cx);
            press(cx, "escape");
            open(&mut fake, &shell, cx);
        }
    }
}

/// Without a service that says who is there this window could not show the sign (R-15).
#[gpui::test]
fn r_15_an_older_service_is_not_asked(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    fake.look.contract = 11;
    fake.show(cx);
    choose(cx, WATCH);
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(grants(&fake), [] as [&Request; 0]);
    assert!(says(cx, &Texts::new(Lang::En).get("refused.older")));
}

/// What the service refuses is said in the window, which keeps its choices.
#[gpui::test]
fn what_is_refused_is_said_and_no_code_is_shown(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = sharing(cx);
    choose(cx, "@deniz");
    choose(cx, TYPE);
    for (code, words) in [
        (
            "share_failed",
            "Nothing is shared. The terminal may have ended in the meantime, or an earlier share that allows more could not be taken back. Look at what is shared on the Team page and try again.",
        ),
        (
            "typing_ended_only",
            "Nobody can type in that terminal any more: the earlier sharing is over. The new one was not made, because the server refused it or could not be reached. Try again to see why.",
        ),
        (
            "server:invalid_duration",
            "A terminal is shared live for an hour at most, or less if your team set a shorter limit, and never without an end.",
        ),
    ] {
        assert!(click_seen(cx, "Share"), "{code}");
        let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
        asked.answer(Response::Error { code: code.into() }, cx);
        assert!(says(cx, words), "{code}");
        assert!(there(cx, "button Share"));
    }
    // An answer without a code is none.
    assert!(click_seen(cx, "Share"));
    let asked = fake.hold(|r| matches!(r, Request::Grant { .. }), cx).pop().expect("nothing was asked");
    asked.answer(Response::Json { value: json!({"id": "grt_1"}) }, cx);
    assert!(!says(cx, "Now shared: api (@deniz).") && there(cx, "button Share"));
}
