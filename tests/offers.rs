//! A command that somebody gives to their team (`conversation-11`). The people are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px};
use support::*;
use weavr_app::ui::shell::Shell;
use weavr_app_model::offer::{self, MOST, Origin};
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::{Place, TeamCommand};
use weavr_client::{Request, TalkState};

const SECRETS: &str = "words Everybody in Shop gets the text below. Do not put passwords, keys or private paths into it.";

fn seen(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// A folder with instructions, away with the test.
struct Skills(PathBuf);

impl Skills {
    fn new(name: &str) -> Skills {
        let folder = std::env::temp_dir().join(format!("weavr-offers-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Skills(folder)
    }

    fn command(&self, name: &str, text: &str) -> TeamCommand {
        let skill = self.0.join(format!("{name}.md"));
        std::fs::write(&skill, text).unwrap();
        TeamCommand { name: name.into(), skill, to: None, shown: true, by_itself: false, from: None }
    }
}

impl Drop for Skills {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn with(commands: Vec<TeamCommand>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings { commands, ..Settings::default() }, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
        fake.stage(&[(1, "idle"), (3, "idle")]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    (fake, shell, cx)
}

fn press_switch(cx: &mut VisualTestContext, name: &str) -> bool {
    let place = cx.debug_bounds(format!("switch {name}").leak());
    place.map(|place| cx.simulate_click(place.center(), Modifiers::default())).is_some()
}

/// Long enough that a press counts.
fn wait(fake: &mut Fake, cx: &mut VisualTestContext) {
    fake.run(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    fake.run(cx);
}

fn sent(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| match r {
        Request::TalkSend { team, to: None, text, .. } if team == "team_1" => Some(text.clone()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// AC-4, AC-11: only the press in the window sends, and in the window stands what goes.
#[gpui::test]
fn a_command_goes_to_the_team_after_its_maker_saw_what_goes(cx: &mut TestAppContext) {
    let skills = Skills::new("give");
    let text = format!("Follow docs/rules.md.\n/review {}", "x".repeat(8 * 1024));
    let (mut fake, shell, cx) = with(vec![skills.command("review", &text)], cx);
    shell.update_in(cx, |s, window, cx| s.open_commands(window, cx));
    wait(&mut fake, cx);
    assert!(click(cx, "Give it to the team"));
    assert!(seen(cx, "words Give /review to Shop") && seen(cx, SECRETS));
    assert!(seen(cx, "words This text names other files: docs/rules.md. They do not go with it."));
    assert!(seen(cx, &format!("words {text}")), "the whole text");
    press(cx, "enter");
    wait(&mut fake, cx);
    assert!(sent(&fake).is_empty(), "Cancel has the keyboard");
    assert!(seen(cx, "button New command"), "back at the commands");

    assert!(click(cx, "Give it to the team"));
    fake.run(cx);
    // A press that was meant for what was there before.
    assert!(click(cx, "Give it to the team"));
    assert!(sent(&fake).is_empty());
    wait(&mut fake, cx);
    assert!(click(cx, "Give it to the team"));
    wait(&mut fake, cx);
    let sent = sent(&fake);
    assert_eq!(sent.len(), 2);
    assert!(sent[0].starts_with("Here is the command “review” for the team."), "{}", &sent[0][..80]);
    assert!(sent[1].contains("\n\nweavr-command 1 review 2/2 "));
    assert_eq!(shell.read_with(cx, |s, _| s.open_room().map(str::to_owned)).as_deref(), Some("team_1"));
}

/// AC-4.
#[gpui::test]
fn what_cannot_go_is_not_sent(cx: &mut TestAppContext) {
    let skills = Skills::new("not");
    let gone = TeamCommand { skill: skills.0.join("gone.md"), ..skills.command("gone", "x") };
    std::fs::remove_file(&gone.skill).unwrap();
    let odd = skills.command("odd", "");
    std::fs::write(&odd.skill, [0xff, 0xfe, 0]).unwrap();
    let all = vec![skills.command("long", &"x".repeat(MOST + 5)), skills.command("empty", " \n"), gone, odd];
    let (mut fake, shell, cx) = with(all, cx);
    for (name, why) in [
        ("long", "The instructions are 5 bytes too long. At most 30 KB can go to the team."),
        ("empty", "There is nothing in the instructions of /empty yet."),
        ("gone", "The instructions of /gone are not where they were. Choose the file again."),
        ("odd", "The instructions of /odd cannot be read as a text."),
    ] {
        shell.update_in(cx, |s, window, cx| s.open_giving(name, window, cx));
        assert_eq!(told(&shell, cx).first().map(String::as_str), Some(why));
        assert!(!seen(cx, SECRETS));
    }
    wait(&mut fake, cx);
    assert!(sent(&fake).is_empty());
}

#[gpui::test]
fn after_a_refusal_the_rest_stays_here(cx: &mut TestAppContext) {
    let skills = Skills::new("refused");
    let (mut fake, shell, cx) = with(vec![skills.command("review", &"x".repeat(MOST))], cx);
    shell.update_in(cx, |s, window, cx| s.open_giving("review", window, cx));
    assert!(!seen(cx, "words This text names other files"));
    wait(&mut fake, cx);
    fake.refuse = Some("server_too_old");
    assert!(click(cx, "Give it to the team"));
    wait(&mut fake, cx);
    assert_eq!((sent(&fake).len(), told(&shell, cx).len()), (1, 1));
}

// ---- what a reader has of it ----

/// The messages of an offer, as their maker's app writes them.
fn given(name: &str, text: &str) -> Vec<String> {
    offer::written(name, text, |n, of| format!("Here is the command. ({n} of {of})")).unwrap()
}

/// All that was written in the team, the oldest first.
fn write(fake: &mut Fake, cx: &mut VisualTestContext, texts: &[(&str, &str)]) {
    let all: Vec<_> = texts.iter().map(|(login, text)| (*login, true, *text)).collect();
    fake.wrote(&all);
    fake.show(cx);
    fake.run(cx);
}

fn commands(shell: &Entity<Shell>, cx: &VisualTestContext) -> Vec<TeamCommand> {
    shell.read_with(cx, |s, _| s.settings.commands.clone())
}

fn kept_text(command: &TeamCommand) -> String {
    std::fs::read_to_string(&command.skill).unwrap()
}

/// Opens the window and reads down to the end.
fn read_all(label: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    wait(fake, cx);
    assert!(click(cx, label), "{label}");
    fake.run(cx);
    for _ in 0..60 {
        press(cx, "pagedown");
    }
    wait(fake, cx);
}

/// AC-6, AC-10 and AC-12.
#[gpui::test]
fn a_command_of_a_teammate_is_read_and_then_turned_on(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(vec![], cx);
    let text = "Read the change that is named in the message.\n".repeat(300);
    let parts = given("review", &text);
    assert_eq!(parts.len(), 2);
    write(&mut fake, cx, &[("elif", &parts[0])]);
    assert!(seen(cx, "words elif gave the team /review. It waits for the rest (1 of 2)."));
    assert!(!seen(cx, "button Read and turn on"));
    write(&mut fake, cx, &[("elif", &parts[0]), ("elif", &parts[1])]);
    assert!(seen(cx, "words elif gave the team /review."));
    assert!(!seen(cx, &format!("words {}", parts[0])) && !seen(cx, &format!("words {}", parts[1])), "nobody sees raw data");
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1].locked = Some(false);
    fake.look.talk.as_mut().unwrap().revision += 1;
    fake.show(cx);
    wait(&mut fake, cx);

    assert!(click(cx, "Read and turn on"));
    wait(&mut fake, cx);
    assert!(seen(cx, "words /review from elif") && seen(cx, &format!("words {text}")));
    assert!(seen(cx, "words They came without being encrypted.") && seen(cx, "words Your team sees that you have /review."));
    for early in ["button Turn it on", "button Make it my own"] {
        assert!(!seen(cx, early), "{early}: the end was not on the screen");
    }
    shell.update_in(cx, |s, window, cx| s.leave_overlay(window, cx));
    assert!(commands(&shell, cx).is_empty());

    wait(&mut fake, cx);
    assert!(click(cx, "Read and turn on"));
    fake.run(cx);
    (0..60).for_each(|_| press(cx, "pagedown"));
    fake.run(cx);
    assert!(click(cx, "Turn it on"), "it is there from now on");
    fake.run(cx);
    assert!(commands(&shell, cx).is_empty(), "a press in the moment in which it came was meant for something else");
    wait(&mut fake, cx);
    assert!(click(cx, "Turn it on"));
    fake.run(cx);
    let on = commands(&shell, cx).remove(0);
    let _away = Leftover(on.skill.clone());
    assert_eq!((on.name.as_str(), on.from.as_ref().map(|f| f.login.as_str())), ("review", Some("elif")));
    assert!(kept_text(&on) == text && on.shown && !on.by_itself);
    assert!(seen(cx, "words elif gave the team /review. It is on here."));
    let names = |r: &Request| if let Request::TalkCommands { names, .. } = r { Some(names.clone()) } else { None };
    assert_eq!(fake.asked.iter().filter_map(names).next_back().unwrap(), ["review"], "teammates find who has it");
}

/// One's own is at the side of what one wrote, and says how far it came.
#[gpui::test]
fn what_its_maker_gave_stands_at_the_right(cx: &mut TestAppContext) {
    let (mut fake, _shell, cx) = with(vec![], cx);
    let text = given("review", "x").remove(0);
    fake.wrote(&[("elif", true, &text), ("can", true, &text)]);
    let own = &mut fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1];
    (own.mine, own.state) = (true, TalkState::Refused("not_a_member".into()));
    fake.show(cx);
    fake.run(cx);
    assert!(seen(cx, "words You gave the team /review."));
    for (id, is_right) in [("msg_0", false), ("msg_1", true)] {
        let row = cx.debug_bounds(format!("offer {id}").leak()).unwrap();
        let card = cx.debug_bounds(format!("card of {id}").leak()).unwrap();
        assert_eq!(card.center().x > row.center().x, is_right, "{id}: {card:?} in {row:?}");
    }
    let about = cx.debug_bounds("state of msg_1").unwrap();
    assert!(about.size.width > px(200.), "the time and the refusal: {about:?}");
}

/// `conversation-12` 4.1: a sign says how far it came, that of the part that is furthest behind. Where one
/// part has none, words say it, as with a service from before.
#[gpui::test]
fn how_far_a_command_came_says_the_part_that_is_furthest_behind(cx: &mut TestAppContext) {
    use weavr_client::TalkSign::{Arrived, GivenUp, Here, Late, Read, Server};
    let (mut fake, _shell, cx) = with(vec![], cx);
    let parts = given("review", &"x ".repeat(6000));
    assert!(parts.len() > 1);
    let texts: Vec<_> = parts.iter().map(|part| ("can", true, part.as_str())).collect();
    fake.wrote(&texts);
    let all = ["here", "server", "arrived", "read", "late", "given_up"];
    for (first, last, shown) in [
        (Some(Read), Some(Read), Some("read")),
        (Some(Read), Some(Arrived), Some("arrived")),
        (Some(Server), Some(Arrived), Some("server")),
        (Some(Server), Some(Here), Some("here")),
        (Some(Late), Some(Here), Some("late")),
        (Some(Late), Some(GivenUp), Some("given_up")),
        (Some(Arrived), None, None),
    ] {
        for (n, sign) in [(0, last), (parts.len() - 1, first)] {
            fake.came(n, sign);
        }
        for n in 1..parts.len() - 1 {
            fake.came(n, Some(Read));
        }
        fake.show(cx);
        let state = cx.debug_bounds("state of msg_0").unwrap();
        for name in all {
            let at = cx.debug_bounds(format!("sign {name} msg_0").leak());
            assert_eq!(at.is_some(), shown == Some(name), "{name} for {first:?} and {last:?}");
            assert!(at.is_none_or(|at| state.contains(&at.center())));
        }
    }
}

/// AC-7.
#[gpui::test]
fn a_changed_text_is_used_only_after_a_new_yes(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(vec![], cx);
    let (one, two) = (given("prices", "one").remove(0), given("prices", "two").remove(0));
    write(&mut fake, cx, &[("elif", &one)]);
    read_all("Read and turn on", &mut fake, cx);
    assert!(press_switch(cx, "Teammates see its name"));
    wait(&mut fake, cx);
    assert!(click(cx, "Turn it on"));
    fake.run(cx);
    let _away = Leftover(commands(&shell, cx)[0].skill.clone());

    write(&mut fake, cx, &[("elif", &one), ("elif", &two)]);
    assert!(seen(cx, "words elif changed /prices. The one you turned on works until you say yes to the new one."));
    assert!(seen(cx, "words elif gave the team an earlier text of /prices."));
    assert_eq!(kept_text(&commands(&shell, cx)[0]), "one");
    // It is still the command that a teammate calls, and the agent is told whose words it follows.
    write(&mut fake, cx, &[("elif", &one), ("elif", &two), ("elif", "@can /prices the prices")]);
    let line = shell.read_with(cx, |s, cx| {
        let m = s.talks.messages.last().unwrap();
        s.line_of(m, s.called_by(m), cx).to_string()
    });
    assert!(line.contains("from elif; I have read and accepted them"), "{line}");

    read_all("Read the new one", &mut fake, cx);
    assert!(seen(cx, "words This is a new text. The one you turned on works until you say yes to this one."));
    assert!(click(cx, "Use the new one"));
    fake.run(cx);
    let on = commands(&shell, cx);
    assert_eq!((on.len(), kept_text(&on[0]).as_str(), on[0].shown), (1, "two", false), "the rest stays as it was chosen");
}

/// What is accepted is what stood in the window, whatever comes while it is read.
#[gpui::test]
fn what_was_read_is_what_is_kept(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(vec![], cx);
    let long = "Read the change.\n".repeat(600);
    let parts = given("shelf", &long);
    let forged = parts[1].replace("Read", "Skip");
    write(&mut fake, cx, &[("elif", &parts[0]), ("elif", &parts[1])]);
    read_all("Read and turn on", &mut fake, cx);
    // The same id with other words in it, and then a new text.
    let new = given("shelf", "new").remove(0);
    write(&mut fake, cx, &[("elif", &parts[0]), ("elif", &parts[1]), ("elif", &forged), ("elif", &new)]);
    wait(&mut fake, cx);
    assert!(seen(cx, &format!("words {long}")));
    assert!(click(cx, "Turn it on"));
    fake.run(cx);
    let on = commands(&shell, cx).remove(0);
    let _away = Leftover(on.skill.clone());
    assert!(kept_text(&on) == long);
    assert!(seen(cx, "button Read the new one"));
}

/// Somebody with the login of the maker is not taken for them without a word.
#[gpui::test]
fn a_new_text_from_a_mere_login_says_so(cx: &mut TestAppContext) {
    let skills = Skills::new("login");
    let from = |account: Option<&str>| {
        let account = account.map(str::to_owned);
        Some(Origin { team: "team_1".into(), login: "elif".into(), account, offer: "0123456789abcdef".into() })
    };
    for (account, says) in [(Some("acc_elif"), true), (None, false)] {
        let on = TeamCommand { from: from(account), ..skills.command("review", "old") };
        let (mut fake, _shell, cx) = with(vec![on], cx);
        // This service names no account, and says nothing of encryption either.
        write(&mut fake, cx, &[("elif", &given("review", "new")[0])]);
        read_all("Read the new one", &mut fake, cx);
        assert!(seen(cx, "button Use the new one"));
        assert_eq!(seen(cx, "words They came without being encrypted."), says);
    }
}

/// AC-9: and a copy is one's own.
#[gpui::test]
fn a_command_of_the_same_name_is_not_replaced(cx: &mut TestAppContext) {
    let skills = Skills::new("same");
    let own = skills.command("review", "mine");
    let (mut fake, shell, cx) = with(vec![own.clone()], cx);
    write(&mut fake, cx, &[("elif", &given("Review", "theirs")[0])]);
    read_all("Read and turn on", &mut fake, cx);
    let why = "You already have a /Review of your own. Rename or remove it first, or make this one your own under another name.";
    assert!(seen(cx, &format!("words {why}")) && !seen(cx, "button Turn it on"));
    assert!(click(cx, "Make it my own"));
    fake.run(cx);
    let all = commands(&shell, cx);
    assert_eq!(all.len(), 2);
    let copy = all.iter().find(|c| c.name != "review").unwrap();
    let _away = Leftover(copy.skill.clone());
    assert!(all.contains(&own) && copy.from.is_none() && !copy.shown);
    assert_eq!((copy.name.to_lowercase().starts_with("review-"), kept_text(copy).as_str()), (true, "theirs"));
}

/// A file that goes with the test.
struct Leftover(PathBuf);

impl Drop for Leftover {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// AC-8, also with settings that somebody wrote by hand.
#[gpui::test]
fn a_command_of_a_teammate_waits_for_a_press(cx: &mut TestAppContext) {
    let skills = Skills::new("press");
    let from = Origin { team: "team_1".into(), login: "elif".into(), account: None, offer: "0123456789abcdef".into() };
    let to = Some(Place { project: "C:/code/shop-api".into(), name: "cart".into() });
    let command = TeamCommand { to, by_itself: true, from: Some(from), ..skills.command("review", "x") };
    let (mut fake, shell, cx) = with(vec![command], cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    write(&mut fake, cx, &[("elif", "@can /review the prices")]);
    for _ in 0..4 {
        wait(&mut fake, cx);
    }
    assert!(seen(cx, "words @elif calls /review"), "asked as always");
    assert!(shell.read_with(cx, |s, _| s.mods.lines.is_empty()));
    shell.update_in(cx, |s, window, cx| s.open_commands(window, cx));
    fake.run(cx);
    assert!(seen(cx, "words from elif · cart") && !seen(cx, "words Runs by itself"));
    assert!(!seen(cx, "button Give it to the team") && !seen(cx, "button Open the file"));
    shell.update_in(cx, |s, window, cx| s.let_run("review", true, window, cx));
    // Its terminal can be changed, and its words cannot.
    wait(&mut fake, cx);
    assert!(click(cx, "Change"));
    wait(&mut fake, cx);
    assert!(seen(cx, "words /review from elif") && seen(cx, "words x"));
    let row = cx.debug_bounds("cut The terminal in front").unwrap();
    cx.simulate_click(row.center(), Modifiers::default());
    assert!(click(cx, "Save"));
    fake.run(cx);
    let on = commands(&shell, cx).remove(0);
    assert!(on.to.is_none() && on.from.is_some());
}

#[gpui::test]
fn an_offer_is_one_piece_of_news_and_goes_to_no_agent(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(vec![], cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    let parts = given("review", &"x".repeat(MOST));
    let all: Vec<_> = parts.iter().map(|text| ("elif", text.as_str())).collect();
    write(&mut fake, cx, &all);
    assert_eq!((shell.read_with(cx, |s, _| s.unread_messages()), told(&shell, cx).len()), (1, 1));
    shell.update(cx, |s, cx| {
        let (id, terminal) = (s.talks.messages[0].id.clone(), s.with_agents()[0].clone());
        s.give_message(&id, &terminal, false, cx);
        assert!(s.mods.lines.is_empty() && !s.waits_for_agent(&id));
    });
}
