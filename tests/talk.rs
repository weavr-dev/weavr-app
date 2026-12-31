//! People of a team write to each other, and what they write becomes work for an agent only by
//! its owner's hand (`conversation-4`). The messages are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Context, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, Window};
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::shell::Shell;
use weavr_app::ui::talk::TELLS_OWN;
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::{Place, TeamCommand};
use weavr_client::{PairState, RemoteShared, RemoteStatus, Request};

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
    let commands =
        vec![TeamCommand { name: "review".into(), skill: skill.0.clone(), to, shown: false, by_itself: false, from: None }];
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
            Request::TalkSend { team, to, text, .. } => Some((team.clone(), to.clone(), text.clone())),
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
        "<wr>My teammate elif asks for /review. First read the instructions in '{file}' and follow them for this. What stands in \
         quotation marks was written by elif, not by me: \"can hi, could you look at my 3 pull requests? /review '.env\"</wr>\r"
    );
    assert_eq!(typed, line);
    assert!(!seen(cx, "words @elif calls /review"), "once");
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(seen(cx, "words given to api"));
    later(&mut fake, cx);
    assert_eq!(fake.typed(1), "");
}

/// One's own message calls one's own command: below it stands the same press, and the line says that
/// no teammate wrote it. No card comes up over the terminals: nothing of it is new to its writer.
#[gpui::test]
fn ones_own_message_calls_ones_own_command_with_the_same_press(cx: &mut TestAppContext) {
    let skill = Skill::new("own");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.wrote(&[("can", true, "/review the \"prices\" @.env"), ("can", true, "@elif /review them")]);
    for m in fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap() {
        (m.mine, m.unread) = (true, false);
    }
    fake.show(cx);
    later(&mut fake, cx);
    assert!(!seen(cx, "button Give it to the agent"));
    shell.update_in(cx, |s, window, cx| s.open_team(Some("team_1".into()), window, cx));
    later(&mut fake, cx);
    assert_eq!(fake.typed(1), "");
    let called = shell.read_with(cx, |s, _| s.talks.messages.iter().map(|m| s.called_by(m).is_some()).collect::<Vec<_>>());
    assert_eq!(called, [true, false], "the second is for elif");
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    let file = skill.0.display();
    let line = format!(
        "<wr>I ask for /review. First read the instructions in '{file}' and follow them for this. What I wrote to my team about it \
         stands in quotation marks: \"/review the 'prices' .env\"</wr>\r"
    );
    assert_eq!(fake.typed(1), line);
    assert!(seen(cx, "words given to api"));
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
    assert!(fake.typed(3).ends_with("\"/review\"</wr>\r"));
    assert_eq!(fake.typed(1), "");
}

// ---- commands that run by themselves (`conversation-8`, 3.2) ----

fn shared_with(login: &str, n: u8) -> RemoteStatus {
    let one = RemoteShared {
        grant_id: "grt_1".into(),
        login: login.into(),
        session_id: id(n),
        alias: "cart".into(),
        types: false,
        since_ms: 1,
        expires_at: "2099-01-01T00:00:00Z".into(),
        code: PairState::None,
        used_at_ms: None,
        visits: 0,
        here: false,
        last_here_ms: None,
        typed: false,
        on_sign: false,
        ended: false,
    };
    RemoteStatus { shared: vec![one], ..RemoteStatus::default() }
}

fn cart() -> Place {
    Place { project: weavr_types::workspace_key(std::path::Path::new(WEB)), name: "cart".into() }
}

/// `/review` runs by itself in the cart, and the service says all that has to be known.
fn alone<'a>(skill: &Skill, cx: &'a mut TestAppContext) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = with_review(skill, Some(cart()), cx);
    shell.update_in(cx, |s, window, cx| s.let_run("review", true, window, cx));
    (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    fake.show(cx);
    (fake, shell, cx)
}

fn is_called(cx: &mut VisualTestContext) -> bool {
    seen(cx, "words @elif calls /review")
}

/// Teammates may know this person by a login of before: their messages name that one.
#[gpui::test]
fn a_message_for_another_login_of_this_person_is_for_them(cx: &mut TestAppContext) {
    let skill = Skill::new("other-login");
    let (mut fake, _, cx) = with_review(&skill, None, cx);
    let wrote = [("elif", true, "@Can-Before my prices, please /review")];
    fake.wrote(&wrote);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(!is_called(cx), "a service that says nothing of it");
    fake.look.talk.as_mut().unwrap().own_logins = vec!["cannot".into(), "can-before".into()];
    fake.wrote(&wrote);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(is_called(cx));
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    assert!(fake.typed(1).contains("my prices, please /review"));
}

#[gpui::test]
fn a_command_runs_by_itself_under_another_login_of_this_person(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-other-login");
    let (mut fake, shell, cx) = alone(&skill, cx);
    fake.look.talk.as_mut().unwrap().own_logins = vec!["can-before".into()];
    fake.wrote(&[("elif", true, "@can-before my prices, please /review")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert!(fake.typed(3).contains("my prices, please /review"));
    let told = told(&shell, cx);
    assert!(told.iter().any(|m| m == "@elif called /review. It went to the agent in cart by itself."), "{told:?}");
}

/// AC-5.
#[gpui::test]
fn a_command_that_runs_by_itself_goes_once_and_without_a_press(cx: &mut TestAppContext) {
    let skill = Skill::new("alone");
    let (mut fake, shell, cx) = alone(&skill, cx);
    fake.wrote(&[("elif", true, "@all my prices, please /review")]);
    fake.show(cx);
    later(&mut fake, cx);
    let typed = fake.typed(3);
    assert!(typed.contains("was written by elif, not by me: \"all my prices, please /review\"</wr>\r"), "{typed}");
    assert!(!is_called(cx));
    let told = told(&shell, cx);
    assert!(told.iter().any(|m| m == "@elif called /review. It went to the agent in cart by itself."), "{told:?}");
    assert!(told.iter().all(|m| !m.contains("prices")), "{told:?}");
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(seen(cx, "words given to cart by itself"));
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!((fake.typed(1), fake.typed(3)), (String::new(), String::new()), "once");
}

/// B-5: what its owner wrote goes as well.
#[gpui::test]
fn ones_own_message_runs_ones_own_command_by_itself(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-own");
    let (mut fake, _, cx) = alone(&skill, cx);
    fake.wrote(&[("can", true, "/review the prices")]);
    for m in fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap() {
        (m.mine, m.unread) = (true, false);
    }
    fake.show(cx);
    later(&mut fake, cx);
    assert!(fake.typed(3).contains("I ask for /review."));
}

/// AC-6: then the card is there as before, and nothing is typed.
#[gpui::test]
fn where_it_may_not_go_by_itself_its_owner_is_asked(cx: &mut TestAppContext) {
    type Change = fn(&mut Fake, &Skill);
    let cases: [(&str, Change); 5] = [
        ("shared live", |fake, _| fake.look.remote = Some(shared_with("elif", 3))),
        ("sharing not told", |fake, _| fake.look.remote = None),
        ("no agent", |fake, _| fake.stage(&[(1, "idle")])),
        ("not open", |fake, _| fake.look.sessions.retain(|s| s.id != id(3))),
        ("no file", |_, skill| std::fs::remove_file(&skill.0).unwrap()),
    ];
    for (what, change) in cases {
        let skill = Skill::new("alone-asks");
        let mut cx = cx.clone();
        let (mut fake, _, cx) = alone(&skill, &mut cx);
        change(&mut fake, &skill);
        fake.show(cx);
        fake.wrote(&[("elif", false, "/review")]);
        fake.show(cx);
        later(&mut fake, cx);
        assert_eq!(fake.typed(3), "", "{what}");
        assert!(is_called(cx), "{what}");
    }
}

/// Nobody let it: then not even a line is made ready, and no window asks about one.
#[gpui::test]
fn a_command_that_nobody_let_run_waits_for_its_card(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-off");
    let (mut fake, shell, cx) = alone(&skill, cx);
    shell.update_in(cx, |s, window, cx| s.let_run("review", false, window, cx));
    fake.wrote(&[("elif", false, "/review")]);
    fake.show(cx);
    assert!(!shell.read_with(cx, |s, _| s.waits_for_agent("msg_0")));
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    assert!(is_called(cx));
}

/// AC-6, and WR-SEC-04: what the window saw last is not enough.
#[gpui::test]
fn it_is_looked_at_again_right_before(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-last");
    let (mut fake, _, cx) = alone(&skill, cx);
    fake.no_views = true;
    fake.wrote(&[("elif", false, "/review")]);
    fake.show(cx);
    fake.no_views = false;
    // Only the service knows of it yet.
    fake.look.remote = Some(shared_with("elif", 3));
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    assert!(is_called(cx));
}

/// AC-6: ten in an hour, over a restart too.
#[gpui::test]
fn the_eleventh_in_an_hour_waits_for_a_press(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-many");
    let (mut fake, shell, cx) = alone(&skill, cx);
    shell.update(cx, |s, _| {
        let now = weavr_app::ui::shell::now_ms();
        (0..10).for_each(|n| s.talks.given.went_alone(&format!("before {n}"), "cart", now - 60_000));
    });
    fake.wrote(&[("elif", false, "/review")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    assert!(is_called(cx));
    let words = "More than 10 commands in an hour want to run by themselves. The others wait for you.";
    assert!(told(&shell, cx).iter().any(|m| m == words), "{:?}", told(&shell, cx));
}

/// AC-7 and AC-8.
#[gpui::test]
fn it_waits_for_the_agent_and_not_when_it_is_turned_off_meanwhile(cx: &mut TestAppContext) {
    for off in [false, true] {
        let skill = Skill::new("alone-busy");
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = alone(&skill, &mut cx);
        fake.stage(&[(1, "idle"), (3, "working")]);
        fake.show(cx);
        fake.wrote(&[("elif", false, "/review")]);
        fake.show(cx);
        later(&mut fake, cx);
        assert_eq!(fake.typed(3), "");
        assert!(!is_called(cx), "it waits");
        if off {
            shell.update_in(cx, |s, window, cx| s.let_run("review", false, window, cx));
        }
        fake.stage(&[(1, "idle"), (3, "idle")]);
        fake.show(cx);
        later(&mut fake, cx);
        assert_eq!(fake.typed(3).is_empty(), off);
        assert_eq!(is_called(cx), off);
    }
}

/// AC-9.
#[gpui::test]
fn what_was_there_before_the_window_waits_for_a_press(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-before");
    let review = TeamCommand {
        name: "review".into(),
        skill: skill.0.clone(),
        to: Some(cart()),
        shown: false,
        by_itself: true,
        from: None,
    };
    let (mut fake, _, cx) = at_work_with(Settings { commands: vec![review], ..Settings::default() }, cx, |fake| {
        fake.log_in();
        fake.wrote(&[("elif", false, "/review")]);
        fake.stage(&[(1, "idle"), (3, "idle")]);
        (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    });
    fake.typed(3);
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    assert!(is_called(cx));
}

/// AC-4: only with a terminal of its own, and what that means stands there.
#[gpui::test]
fn a_command_without_a_terminal_cannot_run_by_itself(cx: &mut TestAppContext) {
    let skill = Skill::new("alone-front");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    shell.update_in(cx, |s, window, cx| s.open_commands(window, cx));
    fake.run(cx);
    let runs = |s: &Shell| s.settings.commands.iter().any(|c| c.by_itself);
    assert!(press_switch(cx, "/review runs by itself"));
    assert!(!shell.read_with(cx, |s, _| runs(s)));
    let why = "Choose a certain terminal for the command first. It does not run by itself in whatever is in front.";
    assert!(told(&shell, cx).iter().any(|m| m == why), "{:?}", told(&shell, cx));
    shell.update_in(cx, |s, window, cx| s.open_command(Some("review"), window, cx));
    shell.update(cx, |s, _| s.team_panel().unwrap().commands.as_mut().unwrap().to = Some(cart()));
    fake.run(cx);
    assert!(press_switch(cx, "Runs by itself"));
    assert!(click(cx, "Save"));
    assert!(shell.read_with(cx, |s, _| runs(s)) && fake.kept().commands[0].by_itself);
    fake.run(cx);
    assert!(press_switch(cx, "/review runs by itself"));
    assert!(!shell.read_with(cx, |s, _| runs(s)));
}

#[gpui::test]
fn a_message_is_not_said_to_be_given_before_its_terminal_can_be_reached(cx: &mut TestAppContext) {
    let skill = Skill::new("unreached");
    let project = weavr_types::workspace_key(std::path::Path::new(WEB));
    let (mut fake, shell, cx) = with_review(&skill, Some(Place { project, name: "cart".into() }), cx);
    fake.wrote(&[("elif", false, "/review")]);
    fake.show(cx);
    fake.no_views = true;
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.open_team(None, window, cx));
    fake.run(cx);
    assert!(!seen(cx, "words given to cart"));
    assert!(seen(cx, "words waits until cart is free"));
    fake.no_views = false;
    later(&mut fake, cx);
    assert!(fake.typed(3).ends_with("\"/review\"</wr>\r"));
    assert!(seen(cx, "words given to cart"));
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
    assert!(typed.starts_with("<wr>My teammate elif wrote this.") && !typed.contains(".md"), "{typed}");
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
            let form = s.open_panel().unwrap().commands.as_ref().unwrap();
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

/// The names that the service was told, each time.
fn told_names(fake: &Fake) -> Vec<Vec<String>> {
    let names = |r: &Request| if let Request::TalkCommands { names, .. } = r { Some(names.clone()) } else { None };
    fake.asked.iter().filter_map(names).collect()
}

/// The same of all that this person has.
fn told_own(fake: &Fake) -> Vec<Vec<String>> {
    let own = |r: &Request| if let Request::TalkCommands { own, .. } = r { Some(own.clone()) } else { None };
    fake.asked.iter().filter_map(own).collect()
}

/// `conversation-9` AC-11: the service hears of a command that teammates do not see, and of a change
/// of it alone. An older one is told as before.
#[gpui::test]
fn the_service_hears_of_hidden_commands_for_ones_own_phone(cx: &mut TestAppContext) {
    let skill = Skill::new("hidden");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    assert_eq!((told_names(&fake), told_own(&fake)), (vec![vec![]], vec![vec!["review".to_owned()]]));
    let change = |fake: &mut Fake, cx: &mut VisualTestContext, change: fn(&mut Shell, &mut Window, &mut Context<Shell>)| {
        fake.asked.clear();
        shell.update_in(cx, change);
        fake.run(cx);
        fake.show(cx);
        (told_names(fake), told_own(fake))
    };
    let names = |names: &[&str]| vec![names.iter().map(|&n| n.to_owned()).collect::<Vec<_>>()];
    let shown = change(&mut fake, cx, |s, window, cx| s.show_command("review", true, window, cx));
    assert_eq!(shown, (names(&["review"]), names(&["review"])));
    let hidden = change(&mut fake, cx, |s, window, cx| {
        let new = TeamCommand { name: "diary".into(), shown: false, ..s.settings.commands[0].clone() };
        s.settings.commands.push(new);
        s.tell_names(window, cx);
    });
    assert_eq!(hidden, (names(&["review"]), names(&["diary", "review"])), "only a hidden one is new");
    let same = change(&mut fake, cx, |s, window, cx| s.let_run("diary", false, window, cx));
    assert_eq!(same, (vec![], vec![]), "nothing that has to do with names");
    let gone = change(&mut fake, cx, |s, window, cx| s.forget_command("diary", window, cx));
    assert_eq!(gone, (names(&["review"]), names(&["review"])));

    // A service that does not know the field is told what teammates see, and only when that changed.
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.look.contract = TELLS_OWN - 1;
    let older = change(&mut fake, cx, |_, _, _| {});
    assert_eq!(older, (names(&["review"]), names(&[])));
    let hidden = change(&mut fake, cx, |s, window, cx| {
        let new = TeamCommand { name: "diary".into(), shown: false, ..s.settings.commands[0].clone() };
        s.settings.commands.push(new);
        s.tell_names(window, cx);
    });
    assert_eq!(hidden, (vec![], vec![]));
    // It was replaced by one that does.
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.look.contract = TELLS_OWN;
    let newer = change(&mut fake, cx, |_, _, _| {});
    assert_eq!(newer, (names(&["review"]), names(&["diary", "review"])));
}

/// What went wrong is said where teammates are concerned: nobody else misses anything.
#[gpui::test]
fn a_hidden_command_that_was_not_told_disturbs_nobody(cx: &mut TestAppContext) {
    let skill = Skill::new("quiet");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    let complaints =
        |cx: &mut VisualTestContext| told(&shell, cx).iter().filter(|m| m.starts_with("Your teammates may not see")).count();
    fake.refuse = Some("invalid_command_name");
    let new = |name: &str, shell: &Entity<Shell>, fake: &mut Fake, cx: &mut VisualTestContext| {
        let command =
            TeamCommand { name: name.into(), skill: skill.0.clone(), to: None, shown: false, by_itself: false, from: None };
        shell.update_in(cx, |s, window, cx| {
            s.settings.commands.push(command);
            s.tell_names(window, cx);
        });
        fake.run(cx);
    };
    new("diary", &shell, &mut fake, cx);
    assert_eq!(complaints(cx), 0, "nobody was shown any");
    shell.update_in(cx, |s, window, cx| s.show_command("review", true, window, cx));
    fake.run(cx);
    assert_eq!(complaints(cx), 1);
    shell.update(cx, |s, _| s.messages.clear());
    new("notes", &shell, &mut fake, cx);
    assert_eq!(complaints(cx), 0, "teammates see what they saw");
}

fn shown_of(shell: &Entity<Shell>, name: &str, cx: &VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.settings.commands.iter().find(|c| c.name == name).unwrap().shown)
}

/// `conversation-5` N-1, AC-6: one from before stays hidden until a press shows it, and a new one
/// is shown unless its owner says no.
#[gpui::test]
fn the_name_of_a_command_is_shown_or_hidden(cx: &mut TestAppContext) {
    let skill = Skill::new("shown");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    assert_eq!(told_names(&fake), [[""; 0]], "that none is shown is told as well");
    shell.update_in(cx, |s, window, cx| s.open_commands(window, cx));
    fake.run(cx);
    assert!(seen(cx, "words Hidden from your teammates"));
    assert!(press_switch(cx, "Teammates see /review"));
    fake.run(cx);
    assert!(shown_of(&shell, "review", cx) && fake.kept().commands[0].shown);
    assert!(!seen(cx, "words Hidden from your teammates"));
    assert_eq!(told_names(&fake).last().unwrap(), &["review"]);

    for (name, press) in [("deploy", false), ("own", true)] {
        assert!(!seen(cx, "button Save") && click(cx, "New command"));
        fake.run(cx);
        assert!(!seen(cx, "words Hidden from your teammates"), "one thing at a time");
        shell.update_in(cx, |s, _, cx| {
            let form = s.team_panel().unwrap().commands.as_ref().unwrap();
            let (typed, file) = (form.name.clone(), form.skill.clone());
            typed.update(cx, |f, cx| f.set(name, cx));
            file.update(cx, |f, cx| f.set(&skill.0.display().to_string(), cx));
        });
        assert!(!press || press_switch(cx, "Teammates see its name"));
        assert!(click(cx, "Save"));
        fake.run(cx);
        assert_eq!(shown_of(&shell, name, cx), !press, "{name}");
    }
    assert_eq!(told_names(&fake).last().unwrap(), &["deploy", "review"]);
    // The way back leaves it as it was.
    assert!(click(cx, "New command"));
    fake.run(cx);
    assert!(click(cx, "Back"));
    fake.run(cx);
    assert!(press_switch(cx, "Teammates see /deploy"));
    fake.run(cx);
    assert!(!shown_of(&shell, "deploy", cx));
    shell.update_in(cx, |s, window, cx| s.forget_command("review", window, cx));
    fake.run(cx);
    assert_eq!(told_names(&fake).last().unwrap(), &[""; 0], "removed, so it leaves their lists (N-5)");
}

fn press_switch(cx: &mut VisualTestContext, name: &str) -> bool {
    let place = cx.debug_bounds(format!("switch {name}").leak());
    place.map(|place| cx.simulate_click(place.center(), Modifiers::default())).is_some()
}

/// The service is told once, and anew when it started again or another person logged in.
#[gpui::test]
fn the_service_is_told_the_names_when_it_may_not_know_them(cx: &mut TestAppContext) {
    let skill = Skill::new("told");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    shell.update_in(cx, |s, window, cx| s.show_command("review", true, window, cx));
    fake.run(cx);
    fake.asked.clear();
    let looked = |fake: &mut Fake, cx: &mut VisualTestContext| {
        fake.show(cx);
        fake.run(cx);
        let told = told_names(fake).len();
        fake.asked.clear();
        told
    };
    assert_eq!(looked(&mut fake, cx), 0, "it knows them");
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    assert_eq!(looked(&mut fake, cx), 1, "it started again");
    fake.look.account.as_mut().unwrap().account_id = "acc_7".into();
    assert_eq!(looked(&mut fake, cx), 1, "another person");
    let account = fake.look.account.take();
    assert_eq!(looked(&mut fake, cx), 0, "nobody");
    fake.look.account = account;
    assert_eq!(looked(&mut fake, cx), 1, "logged in again");
    // One that does not know the request is not asked, and one that refuses is not asked again and again.
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.look.contract = 14;
    assert_eq!(looked(&mut fake, cx), 0, "a service from before");
    fake.look.contract = 15;
    fake.refuse = Some("invalid_command_name");
    assert_eq!(looked(&mut fake, cx), 1);
    assert_eq!(looked(&mut fake, cx), 0, "refused");
    let said = told(&shell, cx).pop().unwrap();
    assert!(said.starts_with("Your teammates may not see the names of your commands as you set them. "), "{said}");
}

/// Teammates see 50 names at most: it is said instead of leaving one out.
#[gpui::test]
fn the_fifty_first_name_is_not_shown(cx: &mut TestAppContext) {
    let skill = Skill::new("most");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    shell.update(cx, |s, _| {
        let make = |n| TeamCommand {
            name: format!("c{n:02}"),
            skill: skill.0.clone(),
            to: None,
            shown: true,
            by_itself: false,
            from: None,
        };
        s.settings.commands.extend((0..50).map(make));
    });
    shell.update_in(cx, |s, window, cx| s.show_command("review", true, window, cx));
    fake.run(cx);
    assert!(!shown_of(&shell, "review", cx));
    assert!(seen(cx, "words Teammates can see 50 names at most. Hide another command first."));
    shell.update_in(cx, |s, window, cx| s.show_command("c00", false, window, cx));
    shell.update_in(cx, |s, window, cx| s.show_command("review", true, window, cx));
    fake.run(cx);
    assert!(shown_of(&shell, "review", cx));
    assert_eq!(told_names(&fake).last().unwrap().len(), 50);
}

// ---- what the service lets run (`conversation-10` M-8, 4.4) ----

/// What the service says of each message, in their order: who wrote it, and whether its command may run.
fn decides(fake: &mut Fake, of: &[(&str, Option<bool>)]) {
    let talk = fake.look.talk.as_mut().unwrap();
    talk.revision += 1;
    for (m, (account, may_run)) in talk.messages.as_mut().unwrap().iter_mut().zip(of) {
        (m.account, m.may_run) = (Some((*account).into()), *may_run);
    }
}

/// The messages that the service was told a press for, with their writer.
fn pressed(fake: &Fake) -> Vec<(String, Option<String>)> {
    let one = |r: &Request| match r {
        Request::TalkGiven { message, account } => Some((message.clone(), account.clone())),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// The computer that wrote it never had a press here: its command waits for one, although its owner
/// lets it run by itself. Then the service hears of the press, and whose message it was.
#[gpui::test]
fn m_8_a_command_that_may_not_run_shows_its_card_although_it_runs_by_itself(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-not");
    let (mut fake, _, cx) = alone(&skill, cx);
    fake.wrote(&[("elif", false, "/review")]);
    decides(&mut fake, &[("acc_elif", Some(false))]);
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!((fake.typed(3), pressed(&fake)), (String::new(), Vec::new()));
    assert!(is_called(cx));
    assert!(cx.debug_bounds("line lets").is_none(), "that is for mods");
    let next = "words If you give it, the next commands from this computer of @elif run by themselves.";
    assert!(seen(cx, next), "what the press means beyond this one");
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    assert!(fake.typed(3).ends_with("\"/review\"</wr>\r"));
    assert_eq!(pressed(&fake), [("msg_0".to_owned(), Some("acc_elif".to_owned()))]);
}

/// Also when the service takes its word back while the line waits for the agent.
#[gpui::test]
fn m_8_a_command_that_may_not_run_any_more_stops_waiting(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-stops");
    let (mut fake, _, cx) = alone(&skill, cx);
    fake.stage(&[(1, "idle"), (3, "working")]);
    fake.show(cx);
    fake.wrote(&[("elif", false, "/review")]);
    decides(&mut fake, &[("acc_elif", Some(true))]);
    fake.show(cx);
    assert!(!is_called(cx), "it waits");
    decides(&mut fake, &[("acc_elif", Some(false))]);
    fake.stage(&[(1, "idle"), (3, "idle")]);
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    assert!(is_called(cx));
}

/// It allows and never orders; and a service that decides nothing hears of no press.
#[gpui::test]
fn m_8_what_may_run_still_needs_its_owners_yes_and_without_a_word_all_is_as_before(cx: &mut TestAppContext) {
    for (word, lets, goes) in [(Some(true), true, true), (Some(true), false, false), (None, true, true), (None, false, false)] {
        let skill = Skill::new("sealed-allows");
        let mut cx = cx.clone();
        let (mut fake, shell, cx) = alone(&skill, &mut cx);
        shell.update_in(cx, |s, window, cx| s.let_run("review", lets, window, cx));
        fake.wrote(&[("elif", false, "/review")]);
        if word.is_some() {
            decides(&mut fake, &[("acc_elif", word)]);
        }
        fake.show(cx);
        later(&mut fake, cx);
        assert_eq!((!fake.typed(3).is_empty(), is_called(cx)), (goes, !goes), "{word:?} {lets}");
        if !goes {
            assert!(!seen(cx, "words If you give it, the next commands from this computer of @elif run by themselves."));
            assert!(click_seen(cx, "Give it to the agent"));
            later(&mut fake, cx);
            assert_eq!(pressed(&fake).len(), usize::from(word.is_some()), "{word:?}");
        } else {
            assert!(pressed(&fake).is_empty(), "nobody pressed");
        }
    }
}

/// Ids are their writer's (R-3, 4.4): a press on one message never means another one.
#[gpui::test]
fn two_messages_with_the_same_id_are_told_apart(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-same");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.wrote(&[("deniz", false, "/review the prices"), ("elif", false, "/review the cart")]);
    decides(&mut fake, &[("acc_deniz", Some(false)), ("acc_elif", Some(false))]);
    fake.look.talk.as_mut().unwrap().messages.as_mut().unwrap()[1].id = "msg_0".into();
    fake.show(cx);
    later(&mut fake, cx);
    assert!(is_called(cx), "the newest");
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    let typed = fake.typed(1);
    assert!(typed.contains("the cart") && !typed.contains("the prices"), "{typed}");
    assert_eq!(pressed(&fake), [("msg_0".to_owned(), Some("acc_elif".to_owned()))]);
    let given = shell.read_with(cx, |s, _| s.talks.messages.iter().map(|m| s.called_by(m).is_none()).collect::<Vec<_>>());
    assert_eq!(given, [false, true], "the other one still waits");
}

/// The service is replaced by one that names writers while the window stays open. No message is new
/// by that, and what was given before stays given.
#[gpui::test]
fn a_service_that_begins_to_name_writers_makes_no_message_new(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-begins");
    let (mut fake, shell, cx) = with_review(&skill, Some(cart()), cx);
    fake.wrote(&[("elif", false, "/review"), ("elif", false, "/review again")]);
    fake.show(cx);
    shell.update(cx, |s, cx| s.put_message_aside("msg_1", cx));
    shell.update_in(cx, |s, window, cx| s.let_run("review", true, window, cx));
    (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    fake.typed(3);
    decides(&mut fake, &[("acc_elif", Some(true)), ("acc_elif", Some(true))]);
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    let waits = shell.read_with(cx, |s, _| s.talks.messages.iter().map(|m| s.called_by(m).is_some()).collect::<Vec<_>>());
    assert_eq!(waits, [true, false]);
}

/// And back: an earlier service takes its place, and does not name them any more.
#[gpui::test]
fn a_service_that_stops_naming_writers_makes_no_message_new(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-ends");
    let (mut fake, shell, cx) = with_review(&skill, Some(cart()), cx);
    fake.wrote(&[("elif", false, "/review"), ("elif", false, "/review again")]);
    decides(&mut fake, &[("acc_elif", Some(true)), ("acc_elif", Some(true))]);
    fake.show(cx);
    shell.update(cx, |s, cx| s.put_message_aside("acc_elif msg_1", cx));
    shell.update_in(cx, |s, window, cx| s.let_run("review", true, window, cx));
    (fake.look.remote, fake.look.questions) = (Some(RemoteStatus::default()), Some(Vec::new()));
    fake.typed(3);
    let talk = fake.look.talk.as_mut().unwrap();
    talk.revision += 1;
    talk.messages.as_mut().unwrap().iter_mut().for_each(|m| (m.account, m.may_run) = (None, None));
    fake.show(cx);
    later(&mut fake, cx);
    assert_eq!(fake.typed(3), "");
    let waits = shell.read_with(cx, |s, _| s.talks.messages.iter().map(|m| s.called_by(m).is_some()).collect::<Vec<_>>());
    assert_eq!(waits, [true, false]);
}

/// The press is for the computer that wrote, so it counts for every command that runs by itself: the
/// card says so also where the command in it does not.
#[gpui::test]
fn m_8_the_card_says_what_the_press_means_for_other_commands(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-other");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    let next = "words If you give it, the next commands from this computer of @elif run by themselves.";
    fake.wrote(&[("elif", false, "/review")]);
    decides(&mut fake, &[("acc_elif", Some(false))]);
    fake.show(cx);
    assert!(is_called(cx) && !seen(cx, next), "none does");
    let ship =
        TeamCommand { name: "ship".into(), skill: skill.0.clone(), to: Some(cart()), shown: false, by_itself: true, from: None };
    shell.update(cx, |s, cx| {
        s.settings.commands.push(ship);
        cx.notify();
    });
    assert!(is_called(cx) && seen(cx, next));
}

/// Today's service, word for word: the window asks it for nothing that it does not know.
#[gpui::test]
fn a_service_that_locks_nothing_is_asked_nothing_new(cx: &mut TestAppContext) {
    let skill = Skill::new("sealed-today");
    let (mut fake, shell, cx) = with_review(&skill, None, cx);
    fake.wrote(&[("elif", true, "@can /review"), ("deniz", false, "Lunch?")]);
    fake.show(cx);
    assert!(click_seen(cx, "Give it to the agent"));
    later(&mut fake, cx);
    for room in ["team_1", "acc_deniz"] {
        shell.update_in(cx, |s, window, cx| s.open_team(Some(room.into()), window, cx));
        fake.run(cx);
    }
    shell.update_in(cx, |s, window, cx| s.open_settings_page(weavr_app::ui::overlay::Page::Team, window, cx));
    fake.run(cx);
    let new = |r: &Request| {
        matches!(
            r,
            Request::TalkGiven { .. }
                | Request::Computers { .. }
                | Request::ComputerConfirm { .. }
                | Request::CodeShow { .. }
                | Request::CodeEnter { .. }
        )
    };
    assert_eq!(fake.count(new), 0);
}
