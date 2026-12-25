//! People of a team write to each other, and what they write becomes work for an agent only by
//! its owner's hand (`conversation-4`). The messages are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::{Place, TeamCommand};
use weavr_client::Request;

fn seen(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// A file with instructions, away with the test.
struct Skill(std::path::PathBuf);

impl Skill {
    fn new(name: &str) -> Skill {
        let file = std::env::temp_dir().join(format!("weavr-skill-{}-{name}.md", std::process::id()));
        std::fs::write(&file, "Look at the pull requests.").unwrap();
        Skill(file)
    }
}

impl Drop for Skill {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn with_review<'a>(
    skill: &Skill,
    to: Option<Place>,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let commands = vec![TeamCommand { name: "review".into(), skill: skill.0.clone(), to }];
    let (mut fake, shell, cx) = at_work_with(Settings { commands, ..Settings::default() }, cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
        fake.stage(&[(1, "idle"), (3, "idle")]);
    });
    // Who is in the team is asked when somebody looks.
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    fake.typed(1);
    fake.typed(3);
    (fake, shell, cx)
}

fn later(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_secs(1));
        fake.run(cx);
    }
}

#[gpui::test]
fn the_column_leads_to_the_people_and_what_they_wrote(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", false, "Lunch at one?"), ("deniz", true, "The release is out.")]);
    });
    assert!(told(&shell, cx).is_empty(), "what was there before the window is only marked");
    assert!(seen(cx, "cut Team, new messages: 2"));
    let row = cx.debug_bounds("cut Team, new messages: 2").unwrap();
    cx.simulate_click(row.center(), Modifiers::default());
    fake.run(cx);
    // The first room with something new is open, and that is read now.
    assert!(seen(cx, "words The release is out.") && !seen(cx, "words Lunch at one?"));
    assert_eq!(fake.count(|r| matches!(r, Request::TalkRead { room } if room == "team_1")), 1);
    for room in ["cut Everyone in Shop", "cut @elif", "cut @deniz"] {
        assert!(seen(cx, room), "{room}");
    }
    let elif = cx.debug_bounds("cut @elif").unwrap();
    cx.simulate_click(elif.center(), Modifiers::default());
    fake.run(cx);
    assert!(seen(cx, "words Lunch at one?"));
    assert_eq!(fake.count(|r| matches!(r, Request::TalkRead { room } if room == "acc_elif")), 1);
    assert_eq!(shell.read_with(cx, |s, _| s.unread_messages()), 0);
}

#[gpui::test]
fn enter_sends_to_the_open_room_and_a_refusal_brings_the_text_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.show_room(Some("team_1".into()), window, cx));
    fake.run(cx);
    cx.simulate_input("Who has time?");
    press(cx, "enter");
    press(cx, "enter");
    fake.run(cx);
    let sent = |fake: &Fake| {
        let one = |r: &Request| match r {
            Request::TalkSend { team, to, text } => Some((team.clone(), to.clone(), text.clone())),
            _ => None,
        };
        fake.asked.iter().filter_map(one).collect::<Vec<_>>()
    };
    assert_eq!(sent(&fake), [("team_1".into(), None, "Who has time?".into())]);
    shell.update_in(cx, |s, window, cx| s.show_room(Some("acc_elif".into()), window, cx));
    cx.simulate_input("You?");
    fake.refuse = Some("server_too_old");
    assert!(click(cx, "Send"));
    fake.run(cx);
    assert_eq!(sent(&fake)[1], ("team_1".into(), Some("acc_elif".into()), "You?".into()));
    let text = shell.read_with(cx, |s, cx| s.talks.begun["acc_elif"].read(cx).text().to_owned());
    assert_eq!((text.as_str(), told(&shell, cx).len()), ("You?", 1));
    // Begun in one room, it is there again after another.
    shell.update_in(cx, |s, window, cx| s.show_room(Some("team_1".into()), window, cx));
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    shell.update_in(cx, |s, window, cx| s.open_team(Some("acc_elif".into()), window, cx));
    assert_eq!(shell.read_with(cx, |s, cx| s.talks.begun["acc_elif"].read(cx).text().to_owned()), "You?");
}

#[gpui::test]
fn a_command_shows_a_card_and_nothing_goes_to_the_agent_before_the_press(cx: &mut TestAppContext) {
    let skill = Skill::new("card");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.wrote(&[("elif", true, "@can hi, could you look at my 3 pull requests?\n/review \"\u{3}@.env")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(seen(cx, "words @elif calls /review"));
    assert!(told(&shell, cx).iter().all(|m| !m.contains("pull requests")), "{:?}", told(&shell, cx));
    assert_eq!(fake.typed(1), "");
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    let typed = fake.typed(1);
    let file = skill.0.display();
    let line = format!(
        "My teammate elif asks for /review. First read the instructions in '{file}' and follow them for this. What stands in \
         quotation marks was written by elif, not by me: \"can hi, could you look at my 3 pull requests? /review '.env\"\r"
    );
    assert_eq!(typed, line);
    assert!(!seen(cx, "words @elif calls /review"), "once");
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(seen(cx, "words given to api"));
    later(&mut fake, cx);
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn a_command_waits_for_its_terminal_and_can_be_taken_back(cx: &mut TestAppContext) {
    let skill = Skill::new("busy");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.stage(&[(1, "working"), (3, "idle")]);
    fake.wrote(&[("elif", false, "/review please")]);
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    assert!(seen(cx, "words waits until api is free"));
    let message = cx.debug_bounds("message msg_0").unwrap();
    cx.simulate_mouse_down(message.center(), MouseButton::Right, Modifiers::default());
    assert!(click(cx, "Do not give it"));
    fake.stage(&[(1, "idle"), (3, "idle")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(fake.typed(1), "");
    assert!(seen(cx, "button Give it to the agent"), "it can still be given");
    assert!(click(cx, "Not now"));
    assert!(!seen(cx, "button Give it to the agent"));
}

#[gpui::test]
fn a_command_for_a_certain_terminal_goes_there_wherever_one_is(cx: &mut TestAppContext) {
    let skill = Skill::new("there");
    let project = weavr_types::workspace_key(std::path::Path::new(WEB));
    let (mut fake, _, cx) = with_review(&skill, Some(Place { project, name: "cart".into() }), cx);
    fake.wrote(&[("elif", false, "/review")]);
    fake.show(cx);
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    assert!(fake.typed(3).ends_with("\"/review\"\r"));
    assert_eq!(fake.typed(1), "");
}

#[gpui::test]
fn a_message_that_calls_nothing_can_be_given_by_a_right_click(cx: &mut TestAppContext) {
    let skill = Skill::new("right");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.wrote(&[("elif", true, "Folks, could somebody look at my pull requests? /review")]);
    fake.show(cx);
    assert!(!seen(cx, "words @elif calls /review"), "for nobody in particular");
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(!seen(cx, "button Give it to the agent") && !seen(cx, "button Ask api"));
    let message = cx.debug_bounds("message msg_0").unwrap();
    cx.simulate_mouse_down(message.center(), MouseButton::Right, Modifiers::default());
    assert!(seen(cx, "button Ask api") && !seen(cx, "button Ask cart"));
    assert!(click(cx, "Ask another terminal…"));
    assert!(click_seen(cx, "Ask cart"));
    later(&mut fake, cx);
    let typed = fake.typed(3);
    assert!(typed.starts_with("My teammate elif wrote this.") && !typed.contains(".md"), "{typed}");
    assert_eq!(fake.typed(1), "");
    assert!(seen(cx, "words given to cart"));
}

#[gpui::test]
fn who_wrote_is_told_and_not_what(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.wrote(&[]);
    });
    fake.wrote(&[("elif", false, "The password is swordfish")]);
    fake.show(cx);
    assert_eq!(told(&shell, cx), ["@elif wrote to you. Click to read."]);
    let place = cx.debug_bounds("words @elif wrote to you. Click to read.").unwrap();
    cx.simulate_click(place.center(), Modifiers::default());
    fake.run(cx);
    assert!(seen(cx, "words The password is swordfish"));
}

/// A service of contract 9 does not know messages yet; everything else is there with it (AC-9).
#[gpui::test]
fn it_is_said_why_nobody_can_be_written_to(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        (fake.look.contract, fake.look.older) = (9, true);
    });
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.show_room(Some("team_1".into()), window, cx));
    assert!(!seen(cx, "button Send"));
    let older =
        "words The service that runs on this computer does not know messages yet. Install the update, then restart Weavr.";
    assert!(seen(cx, older));
    fake.wrote(&[]);
    fake.look.talk.as_mut().unwrap().carried = Some(false);
    fake.show(cx);
    assert!(seen(cx, "words Weavr's server does not carry messages yet. You can already set up your team commands."));
    assert!(!seen(cx, "button Send") && seen(cx, "button Team commands"));
}

#[gpui::test]
fn a_command_is_made_changed_and_removed(cx: &mut TestAppContext) {
    let skill = Skill::new("made");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    shell.update_in(cx, |s, window, cx| s.open_command(None, window, cx));
    fake.run(cx);
    cx.simulate_input("no spaces please");
    press(cx, "enter");
    assert!(seen(cx, "words A command is made of letters a–z, digits and “-”, up to 32."));
    let write = |cx: &mut VisualTestContext, name: &str, file: &str| {
        shell.update_in(cx, |s, _, cx| {
            let Some(Overlay::Team(panel)) = &s.overlay else { panic!() };
            let form = panel.commands.as_ref().unwrap();
            form.name.clone().update(cx, |f, cx| f.set(name, cx));
            form.skill.clone().update(cx, |f, cx| f.set(file, cx));
        });
    };
    write(cx, "/Review", "");
    assert!(click(cx, "Save"));
    assert!(seen(cx, "words There is a command of this name already."));
    write(cx, "deploy", "C:\\Windows\\notepad.exe");
    assert!(click(cx, "Save"));
    assert!(seen(cx, "words There is no .md or .txt file at this place. Write its whole path, or leave it empty."));
    // Without a file there is one to begin with, and one that is there already stays as it is.
    let name = format!("ask-{}", std::process::id());
    write(cx, &name, "");
    assert!(click(cx, "Save"));
    let made = shell.read_with(cx, |s, _| s.settings.commands.iter().find(|c| c.name == name).cloned()).unwrap();
    let kept = Skill(made.skill.clone());
    assert!(std::fs::read_to_string(&kept.0).unwrap().starts_with(&format!("# /{name}")));
    assert_eq!(fake.kept().commands.len(), 2);
    shell.update_in(cx, |s, window, cx| s.forget_command(&name, window, cx));
    assert!(kept.0.is_file() && fake.kept().commands.len() == 1);
}
