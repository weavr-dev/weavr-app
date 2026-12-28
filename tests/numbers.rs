//! `#` while somebody writes to the team: pull requests and issues (`conversation-7`). People and
//! repositories are made up, and nothing asks GitHub.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/github.rs"]
mod github;
mod support;

use std::sync::Arc;
use std::time::Duration;

use github::Shared;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use support::*;
use weavr_app::gh::Missing;
use weavr_app::ui::numbers::Numbers;
use weavr_app::ui::shell::Shell;
use weavr_app_model::gh::Accounts;
use weavr_client::Request;

const OPEN: &[(u64, &str, &str)] =
    &[(12, "pull", "Fix the prices"), (15, "issue", "The cart is empty"), (31, "draft", "New prices")];

fn in_room<'a>(github: &Shared, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    shell.update(cx, |s, _| s.numbers = Numbers::from(Arc::new(github.clone())));
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn seen(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn written(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.talks.begun["team_1"].read(cx).text().to_owned())
}

fn asked(github: &Shared) -> Vec<(String, String)> {
    github.0.lock().unwrap().asked.clone()
}

const PRICES: &str = "offered Pull request #12, Fix the prices, @deniz, example/shop";
const CART: &str = "offered Issue #15, The cart is empty, @deniz, example/shop";
const NEW: &str = "offered Draft #31, New prices, @deniz, example/shop";

/// AC-1, AC-3, AC-5, AC-6.
#[gpui::test]
fn a_number_is_found_by_typing_and_only_the_notation_is_sent(cx: &mut TestAppContext) {
    let github = Shared::new(OPEN);
    let (mut fake, shell, cx) = in_room(&github, cx);
    cx.simulate_input("look at #");
    for what in [PRICES, CART, NEW, "cut From GitHub, as @Can"] {
        assert!(seen(cx, what), "{what}");
    }
    let top = |what: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(what).unwrap().top();
    assert!(top(NEW, cx) < top(CART, cx) && top(CART, cx) < top(PRICES, cx), "the newest first");
    cx.simulate_input("prices");
    assert!(seen(cx, PRICES) && seen(cx, NEW) && !seen(cx, CART));
    (0..6).for_each(|_| press(cx, "backspace"));
    cx.simulate_input("1");
    assert!(seen(cx, PRICES) && seen(cx, CART) && !seen(cx, NEW));
    cx.simulate_input("2");
    press(cx, "enter");
    assert_eq!(written(&shell, cx), "look at example/shop#12 ");
    assert_eq!(asked(&github), [("Can".to_owned(), "example/shop".to_owned())], "once, as gh writes the login");
    press(cx, "enter");
    fake.run(cx);
    let sent = fake.asked.iter().find_map(|r| match r {
        Request::TalkSend { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(sent.as_deref(), Some("look at example/shop#12"));
}

/// N-6: after a minute it is asked again, and the row that was chosen stays the chosen one.
#[gpui::test]
fn what_is_known_is_renewed_and_the_chosen_row_stays(cx: &mut TestAppContext) {
    let github = Shared::new(OPEN);
    let (_, shell, cx) = in_room(&github, cx);
    cx.simulate_input("#");
    assert!(seen(cx, NEW));
    press(cx, "down");
    github.0.lock().unwrap().open.as_mut().unwrap().push((44, "pull", "Newer"));
    let later = |seconds, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    later(30, cx);
    assert_eq!(asked(&github).len(), 1);
    later(31, cx);
    assert_eq!(asked(&github).len(), 2);
    assert!(seen(cx, "offered Pull request #44, Newer, @deniz, example/shop"));
    press(cx, "enter");
    assert_eq!(written(&shell, cx), "example/shop#15 ");
}

/// N-7, AC-4: each reason has its words, and Enter sends what was written.
#[gpui::test]
fn it_is_said_what_is_missing(cx: &mut TestAppContext) {
    let github = Shared::new(&[]);
    let (mut fake, shell, cx) = in_room(&github, cx);
    let mut fails = |change: &dyn Fn(&mut github::FakeGithub), words: &str, cx: &mut VisualTestContext| {
        change(&mut github.0.lock().unwrap());
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.simulate_input("#");
        assert!(seen(cx, &format!("words {words}")), "{words}");
        press(cx, "enter");
        fake.run(cx);
        assert_eq!(written(&shell, cx), "", "it was sent: {words}");
    };
    fails(&|_| {}, "Nothing is open at GitHub in the projects of your workspaces.", cx);
    fails(&|g| g.repositories.push("example/hidden"), "GitHub does not show example/hidden to @Can.", cx);
    fails(&|g| g.open = None, "GitHub did not answer. Is this computer online, and is gh still logged in?", cx);
    let none = "GitHub's program gh is not logged in. Type gh auth login in a terminal.";
    fails(&|g| g.accounts = Ok(Accounts::default()), none, cx);
    let none = "For this list Weavr asks GitHub's program gh, which is not on this computer. You find it at cli.github.com.";
    fails(&|g| g.accounts = Err(Missing::Program), none, cx);
    fails(&|g| g.repositories.clear(), "None of your workspaces belongs to a repository at github.com.", cx);
}

/// N-6, N-7: a failure keeps the earlier list and is not repeated at every key.
#[gpui::test]
fn without_an_answer_the_earlier_list_stays(cx: &mut TestAppContext) {
    let github = Shared::new(OPEN);
    let (_, _, cx) = in_room(&github, cx);
    cx.simulate_input("#");
    assert!(seen(cx, PRICES));
    github.0.lock().unwrap().open = None;
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.simulate_input("prices");
    assert!(seen(cx, PRICES));
    assert!(seen(cx, "words GitHub did not answer. Is this computer online, and is gh still logged in?"));
    assert_eq!(asked(&github).len(), 2, "one failure, not one for each key");
}

/// N-5: what one account sees is not shown to the next.
#[gpui::test]
fn another_account_begins_anew(cx: &mut TestAppContext) {
    let github = Shared::new(OPEN);
    let (mut fake, shell, cx) = in_room(&github, cx);
    cx.simulate_input("#");
    assert!(seen(cx, PRICES));
    github.0.lock().unwrap().open = Some(Vec::new());
    fake.log_in_as("zeynep", "acc_9");
    fake.show(cx);
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    fake.run(cx);
    assert!(!seen(cx, PRICES));
    assert_eq!(asked(&github).last().unwrap().0, "elif", "gh has no login of that name: the active one");
}

/// M-3, M-4, AC-6, AC-7: short, pressable, and it leads to GitHub alone.
#[gpui::test]
fn a_reader_opens_it_with_one_press(cx: &mut TestAppContext) {
    let github = Shared::new(&[]);
    let (mut fake, shell, cx) = in_room(&github, cx);
    let text = "example/shop#12 and https://evil.example/a/b#3";
    fake.wrote(&[("elif", true, text)]);
    fake.stage(&[(1, "idle")]);
    fake.show(cx);
    fake.run(cx);
    cx.run_until_parked();
    let at = cx.debug_bounds(format!("words {text}").leak()).unwrap();
    let on_number = point(at.left() + px(20.), at.top() + px(9.));
    cx.simulate_mouse_down(on_number, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(on_number, MouseButton::Right, Modifiers::default());
    assert_eq!(cx.opened_url(), None, "the right button opens what can be done");
    for what in ["button Open shop#12", "button Copy the address of shop#12", "button Copy", "button Ask api"] {
        assert!(seen(cx, what), "{what}");
    }
    assert!(!seen(cx, "button Open b#3"));
    cx.simulate_click(point(at.left() + px(150.), at.top() + px(9.)), Modifiers::default());
    assert_eq!(cx.opened_url(), None, "beside it");
    cx.simulate_click(on_number, Modifiers::default());
    assert_eq!(cx.opened_url().as_deref(), Some("https://github.com/example/shop/issues/12"));
    assert!(click(cx, "Copy the address of shop#12"));
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("https://github.com/example/shop/issues/12"));
    let line = shell.read_with(cx, |s, cx| s.line_of(&s.talks.messages[0], None, cx));
    assert!(line.contains("\"example/shop#12 and "), "an agent gets it whole: {line}");
    assert_eq!(asked(&github), [], "a message asks GitHub nothing");
}

/// The button below the field.
#[gpui::test]
fn the_button_opens_the_list(cx: &mut TestAppContext) {
    let github = Shared::new(OPEN);
    let (_, shell, cx) = in_room(&github, cx);
    cx.simulate_input("see");
    assert!(click(cx, "Name a pull request or an issue (#)"));
    assert!(seen(cx, PRICES));
    let row = cx.debug_bounds(PRICES).unwrap();
    cx.simulate_click(row.center(), Modifiers::default());
    assert_eq!(written(&shell, cx), "see example/shop#12 ");
}
