//! Under which name somebody is shown, and whom a message or a share reaches by it (`conversation-10`
//! N-11, N-14): the service says both, and the app shows both before a yes. All of it is made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::TeamCommand;
use weavr_client::{Request, TalkState};

fn seen(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// In the team with elif and deniz, of whom the service says this besides.
fn at_work_with_names<'a>(
    about: &[(&'static str, Value)],
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.about_member = about.iter().cloned().collect();
        fake.wrote(&[]);
        fake.says(json!([]));
    });
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn go_to(fake: &mut Fake, shell: &Entity<Shell>, room: &str, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.show_room(Some(room.into()), window, cx));
    fake.run(cx);
}

/// The server says it anew.
fn names_are(fake: &mut Fake, about: &[(&'static str, Value)], shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    fake.about_member = about.iter().cloned().collect();
    shell.update_in(cx, |s, window, cx| s.load_team(window, cx));
    fake.run(cx);
}

/// To whom, and under which name.
fn sent(fake: &Fake) -> Vec<(Option<String>, Option<String>)> {
    let one = |r: &Request| match r {
        Request::TalkSend { to, login, .. } => Some((to.clone(), login.clone())),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

fn to_elif(login: &str) -> (Option<String>, Option<String>) {
    (Some("acc_elif".into()), Some(login.into()))
}

// ---- messages ----

#[gpui::test]
fn n_11_a_message_to_one_person_says_under_which_name_they_were_shown(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    cx.simulate_input("Hello");
    press(cx, "enter");
    go_to(&mut fake, &shell, "acc_elif", cx);
    cx.simulate_input("Hi");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), [(None, None), to_elif("elif")]);
}

/// Begun under one name and sent under another: the service hears of the first. It says no, the text is
/// there again, and whoever looked sends it under the name that stands there now.
#[gpui::test]
fn n_11_the_name_is_that_under_which_the_text_was_begun(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    go_to(&mut fake, &shell, "acc_elif", cx);
    cx.simulate_input("Hi");
    names_are(&mut fake, &[("elif", json!({"login": "elif-k"}))], &shell, cx);
    assert!(seen(cx, "cut @elif-k"));
    cx.simulate_input(" there");
    fake.refuse = Some("other_person");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), [to_elif("elif")]);
    assert_eq!(told(&shell, cx)[0], "The name of this room changed. Look whom you are writing to, and send it again.");
    let text = shell.read_with(cx, |s, cx| s.talks.begun["acc_elif"].read(cx).text().to_owned());
    assert_eq!(text, "Hi there");
    fake.refuse = None;
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake)[1], to_elif("elif-k"));
    // What is begun after that is begun under the new name.
    cx.simulate_input("More");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake)[2], to_elif("elif-k"));
}

/// Emptied and begun again: that is another text.
#[gpui::test]
fn a_text_that_was_taken_away_leaves_no_name(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    go_to(&mut fake, &shell, "acc_elif", cx);
    cx.simulate_input("H");
    press(cx, "backspace");
    names_are(&mut fake, &[("elif", json!({"login": "elif-k"}))], &shell, cx);
    cx.simulate_input("Hi");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(sent(&fake), [to_elif("elif-k")]);
}

#[gpui::test]
fn a_message_that_was_refused_later_says_why(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    for (code, words) in [
        ("other_person", "The name of this room changed. Look whom you are writing to, and send it again."),
        ("person_not_known", "Weavr does not know this person's computers yet, so nothing was sent. Try again in a minute."),
    ] {
        fake.wrote(&[("can", true, "Hi")]);
        let all = fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap();
        (all[0].mine, all[0].state) = (true, TalkState::Refused(code.into()));
        fake.show(cx);
        assert!(seen(cx, &format!("words {words}")), "{code}");
    }
    assert!(told(&shell, cx).is_empty());
}

/// Whoever is not on the list yet has no room. One that is there by its messages can be read, and says
/// why nothing can be written in it.
#[gpui::test]
fn n_11_nobody_writes_alone_to_somebody_who_is_not_known(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[("elif", json!({"known": false, "login": "somebody"}))], cx);
    assert!(seen(cx, "cut @deniz") && !seen(cx, "cut @somebody") && !seen(cx, "cut @elif"));
    fake.wrote(&[("elif", false, "Hi")]);
    fake.show(cx);
    // Its name is that of the messages, and not what the server says of the member.
    assert!(seen(cx, "cut @elif") && !seen(cx, "cut @somebody"));
    go_to(&mut fake, &shell, "acc_elif", cx);
    let why = "words Weavr does not know this person's computers yet, so nothing can be written to them alone.";
    assert!(seen(cx, "words Hi") && seen(cx, why) && !seen(cx, "button Send"));
    cx.simulate_input("Hello");
    press(cx, "enter");
    fake.run(cx);
    assert!(sent(&fake).is_empty());
    names_are(&mut fake, &[], &shell, cx);
    assert!(!seen(cx, why) && seen(cx, "button Send"));
}

// ---- the page of the team ----

fn on_page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
}

#[gpui::test]
fn the_page_of_the_team_shows_both_names(cx: &mut TestAppContext) {
    let about = [("elif", json!({"called": "elif-k"})), ("deniz", json!({"known": false}))];
    let (mut fake, shell, cx) = at_work_with_names(&about, cx);
    on_page(&mut fake, &shell, cx);
    assert!(seen(cx, "words @elif, now called @elif-k") && seen(cx, "cut @deniz"));
    // Another name is nobody new.
    names_are(&mut fake, &[("elif", json!({"login": "elif-k"}))], &shell, cx);
    assert!(seen(cx, "cut @elif-k") && told(&shell, cx).is_empty(), "{:?}", told(&shell, cx));
}

// ---- sharing ----

fn sharing(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_share(&id(1), window, cx));
    fake.run(cx);
    read_it(cx);
}

fn granted(fake: &Fake) -> Vec<Option<String>> {
    let one = |r: &Request| match r {
        Request::Grant { grantee, .. } => Some(grantee.clone()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// The server finds people by what it calls them: that is sent, and both names were there before the yes.
#[gpui::test]
fn n_14_both_names_stand_there_before_the_yes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[("elif", json!({"called": "elif-k"}))], cx);
    sharing(&mut fake, &shell, cx);
    assert!(seen(cx, "choice @elif, now called @elif-k"));
    assert!(seen(cx, "words @elif, now called @elif-k will be able to"));
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(granted(&fake), [Some("elif-k".to_owned())]);
    assert!(told(&shell, cx)[0].contains("(@elif, now called @elif-k)"), "{:?}", told(&shell, cx));
}

/// One whom the server calls like somebody else here cannot be named to it.
#[gpui::test]
fn n_14_whoever_has_the_login_of_another_is_not_offered(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[("elif", json!({"called_is_another": true}))], cx);
    sharing(&mut fake, &shell, cx);
    assert!(seen(cx, "choice @deniz") && !seen(cx, "choice @elif"));
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert_eq!(granted(&fake), [Some("deniz".to_owned())]);
}

/// The name changes while the window is open: what was read is not what would be sent, so nobody is
/// chosen any more. The same if the login belongs to another account by now.
#[gpui::test]
fn another_name_is_another_choice(cx: &mut TestAppContext) {
    for about in [json!({"called": "elif-k"}), json!({"account_id": "acc_other"})] {
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = at_work_with_names(&[], &mut cx);
        sharing(&mut fake, &shell, cx);
        assert!(seen(cx, "words @elif will be able to"));
        names_are(&mut fake, &[("elif", about.clone())], &shell, cx);
        assert!(!seen(cx, "button Share"), "{about}");
        assert!(seen(cx, "words The team has changed, and the one you chose is no longer there. Choose who to share with."));
    }
}

#[gpui::test]
fn a_name_that_names_nobody_for_sure_is_said_and_asked_for_anew(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    sharing(&mut fake, &shell, cx);
    fake.refuse_grant = Some("login_changed");
    fake.about_member.insert("elif", json!({"called": "elif-k"}));
    assert!(click(cx, "Share"));
    fake.run(cx);
    assert!(told(&shell, cx)[0].starts_with("This name does not say for sure whom you mean"), "{:?}", told(&shell, cx));
    assert!(seen(cx, "choice @elif, now called @elif-k"), "what the service says now");
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Share(_)))));
}

// ---- what was not encrypted ----

/// It says so wherever it asks for something or is told of.
#[gpui::test]
fn what_was_not_encrypted_says_so_on_the_card_and_in_the_notice(cx: &mut TestAppContext) {
    let review = TeamCommand {
        name: "review".into(),
        skill: "C:/skills/review.md".into(),
        to: None,
        shown: false,
        by_itself: false,
        from: None,
    };
    let settings = Settings { commands: vec![review], ..Settings::default() };
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
        fake.says(json!([]));
        fake.stage(&[(1, "idle")]);
    });
    cx.simulate_resize(size(px(1500.), px(900.)));
    cx.update(|_, cx| cx.set_app_identity("test", "Test"));
    for locked in [None, Some(true), Some(false)] {
        let is_marked = locked == Some(false);
        cx.update(|window, _| window.activate_window());
        fake.wrote(&[("elif", false, "/review")]);
        let m = &mut fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[0];
        (m.locked, m.id) = (locked, format!("msg_{locked:?}"));
        fake.show(cx);
        assert!(seen(cx, "words @elif calls /review"));
        assert_eq!(seen(cx, "words not encrypted"), is_marked, "{locked:?}: the card");
        let words = shell.read_with(cx, |s, cx| s.called_words(cx).unwrap());
        assert_eq!(words.contains("not encrypted"), is_marked, "{locked:?}: for whoever hears it");
        cx.deactivate_window();
        let m = &mut fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[0];
        m.id = format!("next_{locked:?}");
        fake.look.talk.as_mut().unwrap().revision += 1;
        fake.show(cx);
        let title = cx.shown_system_notifications().last().unwrap().title.to_string();
        let words =
            if is_marked { "@elif wrote to you. Not encrypted. Click to read." } else { "@elif wrote to you. Click to read." };
        assert_eq!(title, words, "{locked:?}: the notice");
    }
}

// ---- one's own computers ----

/// It needs a look once and nothing for two weeks: it stands among the messages, with its button.
#[gpui::test]
fn n_1_ones_own_computer_from_the_first_day_can_be_logged_out(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    let line = json!({"case": "own_first_seen", "at_ms": now_ms(), "device": "dev_9", "computer": "Laptop"});
    fake.says(json!([line]));
    fake.show(cx);
    assert!(!seen(cx, "line above") && !seen(cx, "asks in the team"));
    fake.refuse_removal = Some("removed_here_only");
    assert!(click(cx, "Log it out"));
    assert!(seen(cx, "words Log out “Laptop”?"));
    assert!(click_seen(cx, "Log it out"));
    // It is gone here with the press, and with it its line: the way to try again stands with the answer.
    fake.says(json!([]));
    fake.show(cx);
    let refused = "“Laptop” gets no more messages from here, and your teammates' computers are told so. But the server did not \
                   log it out of your account: try again.";
    assert_eq!(told(&shell, cx)[0], refused);
    assert!(!seen(cx, "button Log it out"));
    fake.refuse_removal = None;
    assert!(click(cx, "Try again"));
    assert!(seen(cx, "words Log out “Laptop”?"));
    assert!(click_seen(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(told(&shell, cx), ["“Laptop” is not in your account any more."]);
    assert_eq!(fake.count(|r| matches!(r, Request::DeviceRemove { device } if device == "dev_9")), 2);
}

// ---- the names of computers ----

/// The list and the question before one is taken out say both names, and since when it is known here:
/// the server may call a computer something else by now, and nobody is to take out the wrong one.
#[gpui::test]
fn both_names_of_a_computer_stand_in_the_list_and_in_the_question(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    let since = now_ms() - 60_000;
    let one = |device: &str, name: &str, more: Value| {
        let mut one = json!({"device": device, "name": name, "known": "first_sight", "has_key": true, "by_press": false});
        one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        one
    };
    let all = json!([
        one("dev_1", "Laptop", json!({"before": "Desktop", "since_ms": since})),
        one("dev_2", "Tower", json!({"since_ms": since})),
        one("dev_3", "Old", json!({"before": "Older"})),
        one("dev_4", "Plain", json!({})),
    ]);
    let day = cx.update(|_, cx| weavr_app::ui::talk_view::date_words(since, cx));
    assert!(!day.contains("oday") && !day.contains("esterday"), "a day has its date in a sentence: {day}");
    for (n, row, question) in [
        (
            0,
            "words Laptop, before: Desktop",
            format!("“Laptop, before: Desktop”, known here since {day}. Remove it from the account?"),
        ),
        (1, "cut Tower", format!("“Tower”, known here since {day}. Remove it from the account?")),
        (2, "words Old, before: Older", "Log out “Old, before: Older”?".to_owned()),
        (3, "cut Plain", "Log out “Plain”?".to_owned()),
    ] {
        let people = json!([{"account": "acc_1", "login": "can", "computers": [all[n]]}]);
        fake.people = serde_json::from_value(people).unwrap();
        on_page(&mut fake, &shell, cx);
        assert!(seen(cx, row), "{row}");
        assert!(click_seen(cx, "Log it out"));
        fake.run(cx);
        assert!(seen(cx, &format!("words {question}")), "{question}");
    }
}

/// From a line in the room: the list is asked for, and what it says stands in the question before
/// anybody can have said yes to it.
#[gpui::test]
fn the_question_from_a_room_says_as_much(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with_names(&[], cx);
    let since = now_ms() - 60_000;
    let line = json!({"case": "own_first_seen", "at_ms": now_ms(), "device": "dev_9", "computer": "Desktop (Laptop)"});
    fake.says(json!([line]));
    fake.people = serde_json::from_value(json!([{"account": "acc_1", "login": "can", "computers": [
        {"device": "dev_9", "name": "Laptop", "known": "first_sight", "has_key": true, "by_press": false, "before": "Desktop",
            "since_ms": since}]}]))
    .unwrap();
    fake.show(cx);
    assert!(click(cx, "Log it out"));
    let held = fake.hold(|r| matches!(r, Request::Computers { .. }), cx);
    assert!(seen(cx, "words Log out “Desktop (Laptop)”?"));
    read_it(cx);
    held.into_iter().for_each(|one| one.go_on(&mut fake, cx));
    let day = cx.update(|_, cx| weavr_app::ui::talk_view::date_words(since, cx));
    let question = format!("words “Laptop, before: Desktop”, known here since {day}. Remove it from the account?");
    assert!(seen(cx, &question));
    // The words have just changed.
    let removed = |fake: &Fake| fake.count(|r| matches!(r, Request::DeviceRemove { .. }));
    assert!(click(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(removed(&fake), 0);
    assert!(click_seen(cx, "Log it out"));
    fake.run(cx);
    assert_eq!(removed(&fake), 1);
    assert_eq!(told(&shell, cx)[0], "“Laptop, before: Desktop” is not in your account any more.");
}
