//! A command that somebody gives to their team (`conversation-11`). The people are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::shell::Shell;
use weavr_app_model::offer::MOST;
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::TeamCommand;
use weavr_client::Request;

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
