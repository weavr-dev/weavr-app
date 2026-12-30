//! What people see of messages that are encrypted between computers (`conversation-10`, section 5).
//! The service is made up; whether a case holds is its word alone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::sealed_view::Back;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app::ui::stops::{Stops, page};
use weavr_app_model::settings::{Settings, Strip};
use weavr_app_model::text::{Lang, Texts};
use weavr_client::{Request, Response};

fn seen(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// About elif's laptop, in the room of the team.
fn line(case: &str) -> Value {
    json!({"case": case, "at_ms": now_ms() - 1000, "room": "team_1", "account": "acc_elif", "login": "elif",
        "device": "dev_2", "computer": "Laptop", "other": "Desktop"})
}

fn own(case: &str) -> Value {
    json!({"case": case, "at_ms": now_ms() - 1000, "account": "acc_1", "login": "can", "device": "dev_9", "computer": "Laptop"})
}

fn at_work_sealed(lines: Value, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Good morning")]);
        fake.says(lines);
    })
}

/// With the room of the team open.
fn in_room(lines: Value, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_sealed(lines, cx);
    open(&mut fake, &shell, "team_1", cx);
    (fake, shell, cx)
}

fn open(fake: &mut Fake, shell: &Entity<Shell>, room: &str, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_team(Some(room.into()), window, cx));
    fake.run(cx);
}

fn says(fake: &mut Fake, lines: Value, cx: &mut VisualTestContext) {
    fake.says(lines);
    fake.show(cx);
}

/// Whether the keyboard is on this button.
fn is_on(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| cx.global::<Stops>().is_on(id, window))
}

fn confirmed(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::ComputerConfirm { .. }))
}

const ALONE: &str = "words Somebody writes as elif from a new computer: “Laptop”. Call elif and ask.";

// ---- the lines ----

/// AC-26: what each case says, and which buttons go with it.
#[gpui::test]
fn ac_26_each_case_has_its_line_and_its_buttons(cx: &mut TestAppContext) {
    let theirs = &["It is elif", "Compare by a code"][..];
    let cases: [(Value, &str, &[&str]); 28] = [
        (line("not_locked"), "Not encrypted for elif: Weavr is old there, or cannot keep a key.", &[]),
        (own("not_locked_here"), "Not encrypted: this computer does not keep a key over a restart.", &[]),
        (line("no_key"), "elif cannot get this yet: Weavr is old there, or cannot keep a key.", &[]),
        (
            line("refused_not_locked"),
            "elif wrote something that was not encrypted. It is not shown. Weavr has to be updated there.",
            &[],
        ),
        (line("new_person"), "elif is new in the team.", &[]),
        (
            line("new_computer"),
            "elif has a new computer: “Laptop”. elif can confirm it at “Desktop”. If elif does not have “Desktop” any more, they take it out of their account first.",
            &[],
        ),
        (line("new_computer_alone"), &ALONE["words ".len()..], theirs),
        (line("first_key_late"), "Weavr was updated at elif's computer “Laptop”. Call elif and ask.", theirs),
        (line("other_account"), "Another account calls itself elif. Call elif and ask.", theirs),
        (line("other_login"), "Desktop is now called elif.", &[]),
        (line("computer_removed"), "elif has removed the computer “Laptop”.", &[]),
        (line("computer_not_named"), "elif's computer “Laptop” is no longer in the server's list.", &[]),
        (
            own("own_new_computer"),
            "A new computer is logged in to your account: “Laptop”. Is it yours?",
            &["Yes, type its code", "Log it out"],
        ),
        (
            own("own_not_joined"),
            "This computer is new in your account. Type its code at one of your other computers, and messages come here too. You do not have the other one any more? Take it out of your account.",
            &["Show the code", "Your computers"],
        ),
        (line("compared"), "This computer and elif's “Laptop” were compared by a code.", &[]),
        (
            line("other_key"),
            "The key of elif's computer “Laptop” is not the one we know. Nothing is sent there. Tell elif, not in Weavr.",
            &[],
        ),
        (line("not_opened"), "Something came in elif's name that elif's computer did not send. It is not shown.", &[]),
        (
            line("clocks_differ"),
            "The clocks here and at elif's computer differ by more than a day. The message comes when they are right.",
            &[],
        ),
        (
            own("key_unreadable"),
            "This system does not give out the key of this computer now, so messages wait. If it stays so, restart the computer.",
            &[],
        ),
        (
            own("key_lost"),
            "The key of this computer is gone, so messages wait. Log in again to get a new one.",
            &["Log in again"],
        ),
        (own("not_locked_yet"), "Not encrypted: Weavr's server cannot do that yet.", &[]),
        (line("server_too_old"), "What you write here waits: Weavr's server cannot carry it yet.", &[]),
        (
            own("not_sent_here"),
            "What you write here is not sent: this computer does not keep a key over a restart. Use your other computer.",
            &[],
        ),
        (
            own("no_key_here"),
            "Nothing can be sent or received here: this computer does not keep a key over a restart. Use another computer.",
            &[],
        ),
        (
            own("list_unreadable"),
            "Weavr cannot read here which computers are known, so messages wait. The page “Troubleshooting” says what helps.",
            &[],
        ),
        (
            own("own_first_seen"),
            "Your account also has the computer “Laptop”, and it gets your messages. If it is not yours, log it out.",
            &["Log it out"],
        ),
        (
            own("first_day_again"),
            "This computer knows nobody yet under this account: the computers of your teammates are taken as the server names \
             them now.",
            &[],
        ),
        (
            own("went_on"),
            "This account came with another number. The people known here stayed known. Your other computers have to be confirmed anew.",
            &[],
        ),
    ];
    let (mut fake, _, cx) = in_room(json!([]), cx);
    let all = [
        "It is elif",
        "Compare by a code",
        "Yes, type its code",
        "Log it out",
        "Show the code",
        "Your computers",
        "Log in again",
        "Next (1 of 1)",
    ];
    for (line, words, buttons) in cases {
        says(&mut fake, json!([line]), cx);
        assert!(seen(cx, &format!("words {words}")), "{line}");
        let there: Vec<_> = all.into_iter().filter(|label| seen(cx, &format!("button {label}"))).collect();
        assert_eq!(there, buttons, "{line}");
    }
    // This one is only for the window with the code.
    says(&mut fake, json!([own("code_used_up")]), cx);
    assert!(!seen(cx, "line above") && !seen(cx, "words This code does not work any more."));
    says(&mut fake, json!([line("of_tomorrow")]), cx);
    assert!(!seen(cx, "line above"), "a case that has no words here says nothing");
}

/// One at a time, the gravest first, and the others within reach. Nothing shuts a line.
#[gpui::test]
fn one_line_stands_above_the_room_and_the_others_are_within_reach(cx: &mut TestAppContext) {
    let all = [line("clocks_differ"), line("new_computer_alone"), line("other_key")];
    let (mut fake, _, cx) = in_room(json!(all), cx);
    let now = |cx: &mut VisualTestContext| {
        let words = [("key", "The key of elif's"), ("new", "Somebody writes as"), ("clocks", "The clocks here")];
        let texts = Texts::new(Lang::En);
        let has = |key: &str| texts.with(key, &[("who", "elif"), ("computer", "Laptop"), ("other", "Desktop")]);
        let keys = ["sealed.other_key", "sealed.new_computer_alone", "sealed.clocks_differ"];
        let there = words.iter().zip(keys).filter(|(_, key)| seen(cx, &format!("words {}", has(key))));
        there.map(|((name, _), _)| *name).collect::<Vec<_>>()
    };
    assert_eq!(now(cx), ["key"]);
    for (label, then) in
        [("Next (1 of 3)", "new"), ("Next (2 of 3)", "clocks"), ("Next (3 of 3)", "key"), ("Next (1 of 3)", "new")]
    {
        assert!(click(cx, label), "{label}");
        assert_eq!(now(cx), [then], "{label}");
    }
    // A graver one that comes stands there at once.
    let grave = json!({"case": "other_key", "at_ms": now_ms(), "room": "team_1", "account": "acc_deniz", "login": "deniz",
        "device": "dev_5", "computer": "Tower"});
    let [clocks, new, key] = all;
    says(&mut fake, json!([clocks, new, key, grave]), cx);
    let words =
        "words The key of deniz's computer “Tower” is not the one we know. Nothing is sent there. Tell deniz, not in Weavr.";
    assert!(seen(cx, words) && seen(cx, "button Next (1 of 4)"));
    // It goes by itself when it does not hold any more.
    says(&mut fake, json!([]), cx);
    assert!(!seen(cx, "line above"));
}

/// N-4: that the server stopped naming an earlier computer stands with the press that this brought, also
/// if it was told in another room.
#[gpui::test]
fn n_4_the_reason_to_call_stands_with_the_press(cx: &mut TestAppContext) {
    let mut missing = line("computer_not_named");
    (missing["device"], missing["computer"], missing["room"]) = (json!("dev_1"), json!("Desktop"), json!("acc_elif"));
    let (_, _, cx) = in_room(json!([missing, line("new_computer_alone")]), cx);
    assert!(seen(cx, ALONE));
    let place = |selector: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(selector).unwrap();
    let above = place("line above", cx);
    let reason = place("words elif's computer “Desktop” is no longer in the server's list.", cx);
    let yes = place("button It is elif", cx);
    assert!(above.contains(&reason.center()) && reason.bottom() <= yes.top());
}

/// It holds for everybody, so the service names no room and no person.
#[gpui::test]
fn what_the_server_cannot_do_stands_at_the_field_of_every_room(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([]), cx);
    for (case, words) in [
        ("server_too_old", "words What you write here waits: Weavr's server cannot carry it yet."),
        ("not_locked_yet", "words Not encrypted: Weavr's server cannot do that yet."),
    ] {
        fake.says(json!([{"case": case, "at_ms": now_ms()}]));
        for room in ["team_1", "acc_elif"] {
            fake.show(cx);
            open(&mut fake, &shell, room, cx);
            assert!(seen(cx, words), "{case} in {room}");
            assert!(!seen(cx, "line above") && !seen(cx, "asks in the team"), "{case} in {room}");
        }
    }
}

#[gpui::test]
fn a_room_that_is_not_open_has_a_sign(cx: &mut TestAppContext) {
    let mut of_elif = line("new_computer_alone");
    of_elif["room"] = json!("acc_elif");
    let (mut fake, shell, cx) = in_room(json!([of_elif, line("new_person")]), cx);
    assert!(seen(cx, "asks in acc_elif") && !seen(cx, "asks in team_1") && !seen(cx, "line above"));
    open(&mut fake, &shell, "acc_elif", cx);
    assert!(seen(cx, ALONE) && !seen(cx, "asks in acc_elif"));
}

/// Whoever never opens the messages can notice it, too: the row that leads to them has the sign, however
/// small the list is and whatever else the row says, and nothing makes room for it.
#[gpui::test]
fn the_row_of_the_team_has_the_sign_while_something_needs_its_person(cx: &mut TestAppContext) {
    let mut elsewhere = line("new_computer_alone");
    elsewhere["room"] = json!("acc_mert");
    let quiet = [
        "own_first_seen",
        "first_day_again",
        "went_on",
        "not_locked",
        "no_key",
        "server_too_old",
        "new_person",
        "new_computer",
        "compared",
        "computer_not_named",
    ];
    for (column, strip) in [(true, Strip::Icons), (false, Strip::Icons), (false, Strip::Names)] {
        for unread in [false, true] {
            let mut cx = cx.clone();
            let (mut fake, _, cx) = at_work_with(Settings { column, strip, ..Settings::default() }, &mut cx, |fake| {
                fake.log_in();
                fake.wrote(&[("elif", true, "Good morning"); 12]);
                fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap().iter_mut().for_each(|m| m.unread = unread);
            });
            let place = format!("column {column}, {strip:?}, unread {unread}");
            let rows = |cx: &mut VisualTestContext| {
                cx.run_until_parked();
                let all = ["foot questions", "foot team", "foot settings", "foot picture team"];
                all.map(|row| cx.debug_bounds(row).unwrap_or_else(|| panic!("no {row}: {place}")))
            };
            let before = rows(cx);
            assert!(!seen(cx, "asks in the team"), "{place}: today's service");
            says(&mut fake, json!(quiet.map(line)), cx);
            assert!(!seen(cx, "asks in the team"), "{place}: what needs nothing");
            for grave in [elsewhere.clone(), own("own_new_computer"), own("key_lost")] {
                says(&mut fake, json!([grave]), cx);
                assert!(seen(cx, "asks in the team"), "{place}: {grave}");
                assert_eq!(rows(cx), before, "{place}: nothing moves");
                let sign = cx.debug_bounds("asks in the team").unwrap();
                let row = before[1];
                assert!(sign.left() >= row.left() && sign.right() <= row.right(), "{place}: {sign:?} in {row:?}");
                assert!(sign.top() >= row.top() && sign.bottom() <= row.bottom(), "{place}: {sign:?} in {row:?}");
                if let Some(count) = cx.debug_bounds("foot count team") {
                    assert!(sign.right() <= count.left() || sign.left() >= count.right(), "{place}: {sign:?} over {count:?}");
                }
            }
            says(&mut fake, json!([]), cx);
            assert!(!seen(cx, "asks in the team"), "{place}: it goes with the last one");
        }
    }
}

/// Who is not covered is said before something is sent, with all of them in one line.
#[gpui::test]
fn who_is_not_covered_stands_at_the_field(cx: &mut TestAppContext) {
    let of = |who: &str| {
        let mut line = line("not_locked");
        (line["account"], line["login"]) = (json!(format!("acc_{who}")), json!(who));
        line
    };
    let (mut fake, _, cx) = in_room(json!([of("mert"), of("ada")]), cx);
    let words = "words Not encrypted for ada, mert: Weavr is old there, or cannot keep a key.";
    assert!(seen(cx, words) && !seen(cx, "line above"));
    let below = cx.debug_bounds(words).unwrap().top() > cx.debug_bounds("button Send").unwrap().top();
    assert!(below);
    says(&mut fake, json!([of("mert"), of("ada"), of("can"), of("deniz"), of("elif")]), cx);
    assert!(seen(cx, "words Not encrypted for ada, can, deniz and 2 more: Weavr is old there, or cannot keep a key."));
}

// ---- a press that trusts somebody ----

/// It does nothing in the first moment, neither with the mouse nor with the keyboard, nor right after
/// another line took the place of the one that was read.
#[gpui::test]
fn it_is_elif_does_nothing_before_it_can_have_been_read(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([]), cx);
    read_it(cx);
    says(&mut fake, json!([line("new_computer_alone")]), cx);
    assert!(click(cx, "It is elif"));
    fake.run(cx);
    assert_eq!(confirmed(&fake), 0, "it has just come");
    read_it(cx);
    // The same words, and yet another computer.
    let mut other = line("new_computer_alone");
    (other["device"], other["computer"]) = (json!("dev_7"), json!("Laptop"));
    says(&mut fake, json!([other.clone()]), cx);
    assert!(click(cx, "It is elif"));
    fake.run(cx);
    assert_eq!(confirmed(&fake), 0, "another one took its place");
    assert!(click_seen(cx, "It is elif"));
    fake.run(cx);
    let device = |r: &Request| matches!(r, Request::ComputerConfirm { device } if device == "dev_7");
    assert_eq!((fake.count(device), confirmed(&fake)), (1, 1));
}

/// Enter in the room sends what is written, and never means the button. With Tab one gets there, and
/// then it is pressed like every other.
#[gpui::test]
fn it_is_elif_is_never_what_enter_means(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([line("new_computer_alone")]), cx);
    read_it(cx);
    press(cx, "enter");
    cx.simulate_input("Who is there?");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!((confirmed(&fake), fake.count(|r| matches!(r, Request::TalkSend { .. }))), (0, 1));
    let mut steps = 0;
    while confirmed(&fake) == 0 && steps < 30 {
        press(cx, "shift-tab");
        if is_on("it is dev_2", cx) {
            press(cx, "enter");
            fake.run(cx);
        }
        steps += 1;
    }
    assert_eq!(confirmed(&fake), 1, "within reach of the keyboard");
}

#[gpui::test]
fn a_confirmation_that_is_refused_says_why(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([line("new_computer_alone")]), cx);
    fake.refuse = Some("key_unreadable");
    assert!(click_seen(cx, "It is elif"));
    fake.run(cx);
    assert!(told(&shell, cx)[0].starts_with("This system does not give out the key"), "{:?}", told(&shell, cx));
    fake.refuse = None;
    assert!(click_seen(cx, "It is elif"));
    fake.run(cx);
    assert_eq!(confirmed(&fake), 2, "it can be pressed again");
}

// ---- comparing by a code ----

fn overlay_is_team(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Team)))
}

const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";

/// N-6, shown here: only a press asks for a code, and it is in the window alone.
#[gpui::test]
fn n_6_a_code_is_shown_and_read_out_on_a_call(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([line("new_computer_alone")]), cx);
    assert!(click(cx, "Compare by a code"));
    fake.run(cx);
    let shows = |fake: &Fake| fake.count(|r| matches!(r, Request::CodeShow { account: Some(who) } if who == "acc_elif"));
    assert_eq!(shows(&fake), 0);
    // Enter leaves the window: it is on Cancel.
    press(cx, "enter");
    assert!(overlay_is_team(&shell, cx));
    assert!(click(cx, "Compare by a code") && click(cx, "Show a code here"));
    fake.run(cx);
    assert!(shows(&fake) == 1 && seen(cx, &format!("words {CODE}")));
    assert!(seen(cx, "words Read it out to elif on the call. It works once and for 5 minutes."));
    // A press beside the window leaves it: the code is nowhere else.
    cx.simulate_click(gpui::point(px(5.), px(300.)), Modifiers::default());
    assert!(seen(cx, &format!("words {CODE}")));
    assert!(told(&shell, cx).iter().all(|text| !text.contains("7K3M")));
    // The other one typed it.
    let mut compared = line("compared");
    compared["at_ms"] = json!(now_ms() + 1);
    says(&mut fake, json!([compared]), cx);
    assert!(!seen(cx, &format!("words {CODE}")));
    assert!(seen(cx, "words This computer and elif's “Laptop” were compared by a code."));
    press(cx, "escape");
    assert!(overlay_is_team(&shell, cx), "back to the messages");
}

/// One from before says nothing about this code; and it is over after its time.
#[gpui::test]
fn a_code_is_over_after_its_time(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([line("new_computer_alone"), line("compared")]), cx);
    assert!(click(cx, "Compare by a code") && click(cx, "Show a code here"));
    fake.run(cx);
    assert!(seen(cx, &format!("words {CODE}")));
    cx.executor().advance_clock(Duration::from_secs(299));
    assert!(seen(cx, &format!("words {CODE}")));
    cx.executor().advance_clock(Duration::from_secs(2));
    assert!(!seen(cx, &format!("words {CODE}")) && seen(cx, "words This code does not work any more."));
    assert!(click(cx, "Show a new code"));
    fake.run(cx);
    assert!(seen(cx, &format!("words {CODE}")));
    assert_eq!(fake.count(|r| matches!(r, Request::CodeShow { .. })), 2);
}

/// Five wrong ones were tried: whoever reads the code out is told at once, and not after five minutes.
/// One that was used up before says nothing about this code.
#[gpui::test]
fn a_code_that_was_used_up_says_so_at_once(cx: &mut TestAppContext) {
    let over = "words This code does not work any more.";
    let shown = format!("words {CODE}");
    for mine in [false, true] {
        let mut cx = cx.clone();
        let stands = if mine { own("own_not_joined") } else { line("new_computer_alone") };
        let used_up = |at_ms: i64| json!({"case": "code_used_up", "at_ms": at_ms});
        let (mut fake, _, cx) = in_room(json!([stands, used_up(now_ms() - 1000)]), &mut cx);
        if mine {
            assert!(click(cx, "Show the code"));
        } else {
            assert!(click(cx, "Compare by a code") && click(cx, "Show a code here"));
        }
        fake.run(cx);
        assert!(seen(cx, &shown) && !seen(cx, over), "own {mine}");
        says(&mut fake, json!([stands, used_up(now_ms())]), cx);
        assert!(!seen(cx, &shown) && seen(cx, over), "own {mine}");
        std::thread::sleep(Duration::from_millis(5));
        assert!(click(cx, "Show a new code"));
        fake.run(cx);
        assert!(seen(cx, &shown) && !seen(cx, over), "own {mine}: the new one");
    }
}

/// Why no code can be shown or typed, in words that fit there.
#[gpui::test]
fn a_code_that_cannot_be_had_says_why(cx: &mut TestAppContext) {
    let cases = [
        ("key_not_kept", "This computer does not keep a key over a restart, so no code can be shown or typed here."),
        (
            "not_linked",
            "This computer is not connected to the server, and without it two computers cannot be compared. Try again when it is.",
        ),
        ("server_too_old", "The server does not know this yet, so nothing changed. Try again later."),
        (
            "nobody_to_compare",
            "There is no other computer that could take a code: none is logged in, or Weavr is old there or cannot keep a key.",
        ),
    ];
    let (mut fake, shell, cx) = in_room(json!([line("new_computer_alone")]), cx);
    for (code, words) in cases {
        fake.refuse = Some(code);
        assert!(click(cx, "Compare by a code") && click(cx, "Show a code here"));
        fake.run(cx);
        assert!(seen(cx, &format!("words {words}")), "shown: {code}");
        press(cx, "escape");
        assert!(click(cx, "Compare by a code") && click(cx, "Type the code here"));
        cx.simulate_input(CODE);
        press(cx, "enter");
        fake.run(cx);
        assert!(seen(cx, &format!("words {words}")), "typed: {code}");
        press(cx, "escape");
    }
    // The press that is not offered any more.
    fake.refuse = Some("computer_not_confirmable");
    assert!(click_seen(cx, "It is elif"));
    fake.run(cx);
    assert!(told(&shell, cx)[0].starts_with("This computer cannot be confirmed by a press any more."), "{:?}", told(&shell, cx));
}

/// N-6, typed here: a wrong one stays with its reason, the right one leads back.
#[gpui::test]
fn n_6_a_code_is_typed_here(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([line("new_computer_alone")]), cx);
    assert!(click(cx, "Compare by a code") && click(cx, "Type the code here"));
    assert!(seen(cx, "words Type what elif reads out on the call."));
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::CodeEnter { .. })), 0, "nothing is typed");
    cx.simulate_input(CODE);
    fake.refuse = Some("code_not_accepted");
    press(cx, "enter");
    fake.run(cx);
    let why = Texts::new(Lang::En).get("sealed.code_not_accepted");
    assert!(seen(cx, &format!("words {why}")));
    fake.refuse = None;
    press(cx, "enter");
    fake.run(cx);
    let one = |r: &Request| match r {
        Request::CodeEnter { code, account, device } => {
            code.0 == CODE && account.as_deref() == Some("acc_elif") && device.is_none()
        }
        _ => false,
    };
    assert_eq!(fake.count(one), 2);
    assert!(overlay_is_team(&shell, cx));
    assert_eq!(told(&shell, cx)[0], "This computer and elif's “Desktop” were compared by a code.");
}

/// N-5 at the earlier computer: "Is it yours?"
#[gpui::test]
fn n_5_ones_own_new_computer_is_confirmed_by_its_code_or_logged_out(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([own("own_new_computer")]), cx);
    assert!(click(cx, "Yes, type its code"));
    cx.simulate_input(CODE);
    press(cx, "enter");
    fake.run(cx);
    let one = |r: &Request| matches!(r, Request::CodeEnter { account: None, device: Some(device), .. } if device == "dev_9");
    assert_eq!(fake.count(one), 1);
    assert_eq!(told(&shell, cx)[0], "“Desktop” is confirmed. Your messages go there too from now on.");
    let out = |fake: &Fake| fake.count(|r| matches!(r, Request::DeviceRemove { device } if device == "dev_9"));
    assert!(click_seen(cx, "Log it out"));
    assert!(seen(cx, "words Log out “Laptop”?"));
    press(cx, "enter");
    fake.run(cx);
    assert!(out(&fake) == 0 && overlay_is_team(&shell, cx), "Enter is on Cancel");
    assert!(click_seen(cx, "Log it out"));
    assert!(click(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(out(&fake), 0, "the question has just come");
    assert!(click_seen(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(out(&fake), 1);
}

/// N-5 at the new computer.
#[gpui::test]
fn n_5_the_new_computer_shows_its_code(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([own("own_not_joined")]), cx);
    assert!(click(cx, "Show the code"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::CodeShow { account: None })), 1);
    assert!(seen(cx, &format!("words {CODE}")));
    // Only the service's word is a yes.
    let mut compared = own("compared");
    compared["at_ms"] = json!(now_ms() + 1);
    says(&mut fake, json!([compared]), cx);
    assert!(seen(cx, "words Your other computer took the code. Messages come here too from now on."));
}

/// The question goes also when the other computer logs this one out: that is no yes.
#[gpui::test]
fn that_nobody_asks_for_the_code_any_more_is_no_yes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([own("own_not_joined")]), cx);
    let took = "words Your other computer took the code. Messages come here too from now on.";
    let over = "words This computer does not wait for this code any more. Look at the team messages.";
    assert!(click(cx, "Show the code"));
    fake.run(cx);
    says(&mut fake, json!([]), cx);
    assert!(!seen(cx, took) && seen(cx, over) && !seen(cx, &format!("words {CODE}")));
    fake.look.link = Some(weavr_client::LinkState::Removed);
    fake.show(cx);
    assert!(shell.read_with(cx, |s, _| s.talks.lines.is_empty()));
    assert!(!seen(cx, took) && seen(cx, over));
}

#[gpui::test]
fn a_lost_key_leads_to_a_new_login(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([own("key_lost")]), cx);
    assert!(click_seen(cx, "Log in again"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::LoginStart { change: true, .. })), 1);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
    assert!(seen(cx, "words Waiting for you to confirm.") && seen(cx, "button Open the page"));
    // A service that takes this login for the one it has made no key. The way out stands there.
    let account = Box::new(fake.look.account.clone().unwrap());
    fake.logins = vec![Response::LoggedIn { account, same: true, relay: None }];
    cx.executor().advance_clock(Duration::from_secs(6));
    fake.run(cx);
    let texts = Texts::new(Lang::En);
    assert!(seen(cx, &format!("words {}", texts.get("sealed.no_new_key"))));
    assert!(!seen(cx, "button Try again"), "it would add another account");
    assert!(!seen(cx, &format!("words {}", texts.with("team.same_again", &[("login", "can")]))));
}

// ---- the messages ----

#[gpui::test]
fn a_message_says_that_it_was_not_encrypted_and_who_left(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([]), cx);
    fake.wrote(&[
        ("elif", true, "Old"),
        ("elif", true, "New"),
        ("can", true, "Mine"),
        ("deniz", true, "Bye"),
        ("can", true, "Late"),
    ]);
    {
        let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        (all[0].locked, all[1].locked) = (Some(false), Some(true));
        (all[2].mine, all[2].left) = (true, vec!["acc_ada".into()]);
        (all[4].mine, all[4].left, all[4].waits_for) = (true, vec!["acc_deniz".into()], vec!["acc_elif".into()]);
        all.iter_mut().for_each(|m| m.account = Some(format!("acc_{}", if m.mine { "1" } else { m.login.as_str() })));
        all[4].state = weavr_client::TalkState::Sent;
        all[3].account = Some("acc_gone".into());
        all[4].left = vec!["acc_gone".into()];
    }
    fake.show(cx);
    assert!(seen(cx, "words not encrypted"));
    assert!(seen(cx, "words not in the team any more: some of the team"));
    let both = "words waits until this computer is on: @elif · not in the team any more: @deniz";
    assert!(seen(cx, both));
    // Its new computer is not confirmed: that it is off is not the reason.
    says(&mut fake, json!([line("new_computer_alone")]), cx);
    assert!(seen(cx, "words waits until their new computer is confirmed: @elif · not in the team any more: @deniz"));
    says(&mut fake, json!([line("other_key")]), cx);
    assert!(seen(cx, "words not sent, the key there is another one: @elif · not in the team any more: @deniz"));
    says(&mut fake, json!([line("computer_not_named")]), cx);
    assert!(seen(cx, "words their computer is not in the server's list: @elif · not in the team any more: @deniz"));
    // One that was refused says why.
    let refused = |code: &str| weavr_client::TalkState::Refused(code.into());
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[4].state = refused("too_many_computers");
    says(&mut fake, json!([]), cx);
    assert!(seen(cx, "words It was not sent: more than 100 computers would get it. Write to one person instead."));
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[4].state = refused("not_a_member");
    says(&mut fake, json!([]), cx);
    assert!(seen(cx, "words The server did not take it. Are you both still in the team?"));
}

/// While something here holds the messages back, none of them is on its way, and it is not somebody
/// else's computer that they wait for.
#[gpui::test]
fn a_message_that_is_held_back_here_waits(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = in_room(json!([]), cx);
    fake.wrote(&[("can", true, "One"), ("can", true, "Two")]);
    let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
    all.iter_mut().for_each(|m| m.mine = true);
    all[0].state = weavr_client::TalkState::Sending;
    all[1].waits_for = vec!["acc_elif".into()];
    let (goes, off, waits) = ("words on its way…", "words waits until this computer is on: @elif", "words waits");
    for (case, held) in [
        ("compared", false),
        ("own_not_joined", false),
        ("not_locked_here", false),
        ("list_unreadable", true),
        ("key_unreadable", true),
        ("key_lost", true),
        ("not_sent_here", true),
        ("no_key_here", true),
    ] {
        says(&mut fake, json!([own(case)]), cx);
        assert_eq!([goes, off, waits].map(|words| seen(cx, words)), [!held, !held, held], "{case}");
    }
}

// ---- the list in the settings ----

fn people() -> Vec<weavr_client::KnownPerson> {
    let one = |device: &str, name: &str, known: &str, has_key: bool, by_press: bool| json!({"device": device, "name": name, "known": known, "has_key": has_key, "by_press": by_press});
    let all = json!([
        {"account": "acc_1", "login": "can", "computers": [one("dev_9", "Spare", "not_confirmed", true, false),
            one("dev_8", "Tower", "code", true, false)]},
        {"account": "acc_elif", "login": "elif", "computers": [one("dev_1", "Desktop", "gone", true, false),
            one("dev_2", "Laptop", "not_confirmed", true, true), one("dev_3", "Mini", "introduced", true, false)]},
        {"account": "acc_deniz", "login": "deniz", "computers": [one("dev_4", "Old one", "first_sight", false, false),
            one("dev_5", "Studio", "press", true, false)]},
    ]);
    serde_json::from_value(all).unwrap()
}

fn on_page(lines: Value, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_sealed(lines, cx);
    fake.people = people();
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

#[gpui::test]
fn the_settings_say_how_each_computer_is_known(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = on_page(json!([]), cx);
    for words in [
        "cut You, @can",
        "cut Spare",
        "words not confirmed",
        "words compared by a code",
        "words removed",
        "words confirmed at another computer of the same person",
        "words known since it was first seen here · Weavr is old there, or cannot keep a key",
        "words confirmed by you",
        "button Type its code",
    ] {
        assert!(seen(cx, words), "{words}");
    }
    // What a press means stands with it here, too, and it waits for its first moment as well.
    assert!(seen(cx, ALONE));
    says(&mut fake, json!([line("new_computer_alone")]), cx);
    cx.update(|_, cx| page(&cx.global::<Stops>().scroll, true));
    cx.update(|window, _| window.refresh());
    assert!(click(cx, "It is elif"));
    fake.run(cx);
    assert_eq!(confirmed(&fake), 0);
    assert!(click_seen(cx, "It is elif"));
    fake.run(cx);
    assert_eq!(confirmed(&fake), 1);
    let asked = fake.count(|r| matches!(r, Request::Computers { .. }));
    assert!(asked >= 4, "and the list is asked for anew");
    // Comparing leads back here.
    let with = weavr_app_model::talk::Person { account: "acc_deniz".into(), login: "deniz".into() };
    shell.update_in(cx, |s, window, cx| s.open_compare(with, Back::Settings, window, cx));
    assert!(seen(cx, "words Compare with deniz by a code"));
    press(cx, "escape");
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
}

/// The list cannot be read: the page says so in its place, and nothing else is wrong with it.
#[gpui::test]
fn a_list_that_cannot_be_read_says_so(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = on_page(json!([own("list_unreadable")]), cx);
    let words =
        "words Weavr cannot read here which computers are known, so messages wait. The page “Troubleshooting” says what helps.";
    assert!(seen(cx, "cut Spare") && !seen(cx, words));
    let again = |fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
        fake.run(cx);
    };
    fake.refuse_computers = Some("list_unreadable");
    again(&mut fake, cx);
    assert!(seen(cx, "words Computers of the team") && seen(cx, words) && !seen(cx, "cut Spare"));
    assert!(shell.read_with(cx, |s, _| s.desk.trouble.is_none()));
    fake.refuse_computers = None;
    again(&mut fake, cx);
    assert!(seen(cx, "cut Spare") && !seen(cx, words));
}

/// N-5: the other computer is gone, so that nobody can type the code there. The line leads to the list,
/// and there each computer of one's own can be taken out.
#[gpui::test]
fn n_5_a_computer_that_is_no_more_is_taken_out_from_the_list(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([own("own_not_joined")]), cx);
    fake.people = serde_json::from_value(json!([
        {"account": "acc_1", "login": "can", "computers": [
            {"device": "dev_1", "name": "Desktop", "known": "first_sight", "has_key": true, "by_press": false},
            {"device": "dev_3", "name": "Gone one", "known": "gone", "has_key": true, "by_press": false}]},
        {"account": "acc_elif", "login": "elif", "computers": [
            {"device": "dev_2", "name": "Theirs", "known": "code", "has_key": true, "by_press": false}]},
    ]))
    .unwrap();
    assert!(click(cx, "Your computers"));
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
    let button = cx.debug_bounds("button Log it out").expect("one for it");
    // The last one that is drawn is found: none stands at the one that is gone, or at somebody else's.
    let (its, gone) = (cx.debug_bounds("cut Desktop").unwrap(), cx.debug_bounds("cut Gone one").unwrap());
    assert!(button.bottom() > its.top() && button.bottom() < gone.top(), "{button:?} {its:?}");
    assert!(click_seen(cx, "Log it out") && seen(cx, "words Log out “Desktop”?"));
    assert!(click_seen(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::DeviceRemove { device } if device == "dev_1")), 1);
}

/// A service that has a list of lines and still does not know the request: no list, and no trouble.
#[gpui::test]
fn a_list_that_is_refused_leaves_the_page_as_it_was(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_sealed(json!([]), cx);
    fake.no_computers = true;
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    assert!(!seen(cx, "words Computers of the team") && told(&shell, cx).is_empty());
    assert!(shell.read_with(cx, |s, _| s.desk.trouble.is_none()));
}

// ---- a service that encrypts nothing ----

/// Today's service: every window looks as it did, down to the last part.
#[gpui::test]
fn with_a_service_that_encrypts_nothing_nothing_is_there(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Good morning"), ("elif", false, "Lunch?")]);
    });
    fake.people = people();
    open(&mut fake, &shell, "team_1", cx);
    let texts = Texts::new(Lang::En);
    let new: Vec<String> = texts.keys().filter(|key| key.starts_with("sealed.")).map(|key| texts.get(key)).collect();
    let nothing = |place: &str, cx: &mut VisualTestContext| {
        for text in &new {
            for how in ["words", "button", "cut"] {
                assert!(!seen(cx, &format!("{how} {text}")), "{place}: {text}");
            }
        }
        assert!(!seen(cx, "line above") && !seen(cx, "asks in acc_elif"), "{place}");
    };
    nothing("the room", cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    nothing("the settings", cx);
}

/// The account goes, and with it what was said about its computers.
#[gpui::test]
fn another_account_sees_nothing_of_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([line("other_key")]), cx);
    assert!(seen(cx, "line above"));
    fake.log_in_as("mert", "acc_mert");
    fake.look.talk = None;
    fake.show(cx);
    assert!(shell.read_with(cx, |s, _| s.talks.lines.is_empty() && s.desk.computers.is_empty()));
}

// ---- small and with the keyboard alone ----

/// In a small window with large text the line, its buttons and the field are all within reach.
#[gpui::test]
fn in_a_small_window_with_large_text_all_of_it_is_within_reach(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", true, "Merhaba")]);
        fake.says(json!([line("new_computer_alone"), line("not_locked"), line("other_key")]));
    });
    cx.simulate_resize(size(px(640.), px(420.)));
    shell.update_in(cx, |s, window, cx| s.follow_text_scale(1.5, window, cx));
    open(&mut fake, &shell, "team_1", cx);
    let over = cx.debug_bounds("over").unwrap();
    for _ in 0..30 {
        press(cx, "shift-tab");
        cx.run_until_parked();
        if is_on("line-next", cx) {
            cx.run_until_parked();
            let next = cx.debug_bounds("button Sonraki (1/2)").unwrap();
            assert!(next.top() >= over.top() && next.bottom() <= over.bottom(), "{next:?} in {over:?}");
            press(cx, "enter");
            assert!(seen(cx, "button Bu elif"));
            return;
        }
    }
    panic!("the keyboard does not get there");
}

/// Somebody typed the code and the window was closed meanwhile: the result is said, without the code.
#[gpui::test]
fn the_result_is_said_when_the_window_is_gone(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = in_room(json!([line("new_computer_alone")]), cx);
    assert!(click(cx, "Compare by a code") && click(cx, "Type the code here"));
    cx.simulate_input(CODE);
    press(cx, "enter");
    let held = fake.hold(|r| matches!(r, Request::CodeEnter { .. }), cx);
    press(cx, "escape");
    held.into_iter().next().unwrap().answer(Response::Error { code: "code_not_accepted".into() }, cx);
    let told = told(&shell, cx);
    assert!(told[0].starts_with("The code of elif: No computer took this code.") && !told[0].contains("7K3M"), "{told:?}");
}
