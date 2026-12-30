//! `conversation-12` 4: a sign below one's own message instead of words, where the service says one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;
use support::*;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_client::{TalkSign, TalkState};

const ALL: [(TalkSign, &str, &str, &str); 6] = [
    (
        TalkSign::Here,
        "here",
        "Still on this computer. It goes as soon as it can.",
        "Still on this computer. It goes as soon as it can.",
    ),
    (
        TalkSign::Server,
        "server",
        "At the server. It goes on when their computer is on.",
        "At the server. It goes on when their computer is on.",
    ),
    (TalkSign::Arrived, "arrived", "At everybody's computer.", "At their computer."),
    (TalkSign::Read, "read", "Read by everybody.", "They read it."),
    (
        TalkSign::Late,
        "late",
        "Not everybody has it yet. Weavr goes on trying until 13 January 2027.",
        "They do not have it yet. Weavr goes on trying until 13 January 2027.",
    ),
    (
        TalkSign::GivenUp,
        "given_up",
        "Not everybody got it. Weavr does not try any more.",
        "They did not get it. Weavr does not try any more.",
    ),
];

fn seen(cx: &mut VisualTestContext, what: &str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak())
}

fn sign(name: &str) -> String {
    format!("sign {name} msg_1")
}

/// A room with one message of deniz and one of the person here.
fn room(to_all: bool, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        let who = if to_all { "can" } else { "elif" };
        fake.wrote(&[("deniz", true, "Good morning"), (who, to_all, "The prices are ready")]);
        fake.came(1, None);
    });
    cx.simulate_resize(size(px(1300.), px(800.)));
    let open = if to_all { "team_1" } else { "acc_elif" };
    shell.update_in(cx, |s, window, cx| s.open_team(Some(open.into()), window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

/// AC-19: each has its own shape and its words, for the pointer and for whoever hears the screen, in a room
/// of many and of two; and it says so in the place of the words of before.
#[gpui::test]
fn ac_19_each_sign_has_its_shape_and_its_words(cx: &mut TestAppContext) {
    for to_all in [true, false] {
        let mut cx = cx.clone();
        let (mut fake, _, cx) = room(to_all, &mut cx);
        for (came, name, of_all, of_one) in ALL {
            let m = &mut fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1];
            m.state = if came == TalkSign::GivenUp { TalkState::GivenUp } else { TalkState::Sent };
            m.waits_for = if matches!(came, TalkSign::Arrived | TalkSign::Read) { vec![] } else { vec!["acc_elif".into()] };
            fake.came(1, Some(came));
            fake.show(cx);
            let at = seen(cx, &sign(name)).unwrap_or_else(|| panic!("no {name}"));
            let state = seen(cx, "state msg_1").unwrap();
            assert!(state.contains(&at.center()), "{name}");
            for (_, other, ..) in ALL.iter().filter(|(_, other, ..)| *other != name) {
                assert!(seen(cx, &sign(other)).is_none(), "{other} beside {name}");
            }
            assert!(seen(cx, "words waits until this computer is on: @elif").is_none(), "{name}");
            let words = format!("words {}", if to_all { of_all } else { of_one });
            cx.simulate_mouse_move(point(px(2.), px(2.)), None, Modifiers::default());
            assert!(seen(cx, &words).is_none());
            cx.simulate_mouse_move(at.center(), None, Modifiers::default());
            cx.executor().advance_clock(Duration::from_secs(1));
            let below = seen(cx, &words).unwrap_or_else(|| panic!("{name}: {words}"));
            assert!(below.top() >= at.bottom(), "{name}: the words cover the sign");
        }
    }
}

/// A sign takes the place of another one and moves nothing.
#[gpui::test]
fn ac_19_a_sign_that_changes_moves_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = room(true, cx);
    let mut places = Vec::new();
    for (came, name, ..) in ALL {
        fake.came(1, Some(came));
        fake.show(cx);
        places.push([seen(cx, &sign(name)), seen(cx, "message msg_1"), seen(cx, "own msg_1")].map(Option::unwrap));
    }
    assert!(places.iter().all(|place| *place == places[0]), "{places:?}");
}

/// What asks its person for something stays in words, beside the sign.
#[gpui::test]
fn what_asks_for_something_stays_in_words(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = room(true, cx);
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1].waits_for = vec!["acc_elif".into()];
    for (case, words) in [
        ("new_computer_alone", "waits until their new computer is confirmed: @elif"),
        ("no_key", "waits until Weavr is updated there: @elif"),
        ("other_key", "not sent, the key there is another one: @elif"),
        ("computer_not_named", "their computer is not in the server's list: @elif"),
    ] {
        fake.came(1, Some(TalkSign::Here));
        fake.says(json!([{"case": case, "at_ms": now_ms(), "room": "team_1", "account": "acc_elif", "login": "elif",
            "device": "dev_2", "computer": "Laptop"}]));
        fake.show(cx);
        assert!(seen(cx, &format!("words {words}")).is_some(), "{case}");
        assert!(seen(cx, &sign("here")).is_some(), "{case}");
    }
    // This computer holds everything back: the line above says why, and the sign that it is still here.
    fake.says(json!([{"case": "key_unreadable", "at_ms": now_ms()}]));
    fake.show(cx);
    assert!(seen(cx, "words waits").is_none() && seen(cx, &sign("here")).is_some());
    // Without a sign the words are those of before.
    fake.says(json!([]));
    fake.came(1, None);
    fake.show(cx);
    assert!(seen(cx, "words waits until this computer is on: @elif").is_some());
}

/// What was refused, and what all its readers left: words and no sign, as the service says.
#[gpui::test]
fn a_message_without_a_sign_has_its_words(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = room(true, cx);
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1].state = TalkState::Refused("not_a_member".into());
    fake.came(1, None);
    fake.show(cx);
    assert!(seen(cx, "words The server did not take it. Are you both still in the team?").is_some());
    // One of a later service, for which there is no picture here.
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1].state = TalkState::Sent;
    fake.came(1, Some(TalkSign::Unknown));
    fake.show(cx);
    assert!(ALL.iter().all(|(_, name, ..)| seen(cx, &sign(name)).is_none()));
}

/// Without a pointer: in the actions of the message.
#[gpui::test]
fn the_words_of_a_sign_stand_in_the_actions_of_its_message(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = room(true, cx);
    fake.came(1, Some(TalkSign::Server));
    fake.show(cx);
    let words = "words At the server. It goes on when their computer is on.";
    assert!(seen(cx, words).is_none());
    let more = seen(cx, "more msg_1").unwrap();
    cx.simulate_click(more.center(), Modifiers::default());
    assert!(seen(cx, words).is_some());
}
