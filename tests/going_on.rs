//! Programs that ended: with their conversation, from the start, several at once, or put away.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::link::{End, Trouble, Update};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::settings::Settings;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};
use weavr_types::{Continues, Layout, SessionId, SessionState};

/// What a restart of the service left of a terminal with this program in it.
fn left(n: u8, alias: &str, program: &str, continues: Option<Continues>) -> SessionView {
    let program = Some(program.to_owned());
    SessionView { state: SessionState::Lost, left: true, continues, program, ..session(n, alias, API) }
}

/// Nothing goes on by itself.
fn by_hand() -> Settings {
    Settings { goes_on: false, ..Settings::default() }
}

/// shop-api with one tab for each of these, none of which runs.
fn after_a_restart(cx: &mut TestAppContext, ended: Vec<SessionView>) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    after_a_restart_with("3 tests failed", cx, ended)
}

fn put_in_tabs(fake: &mut Fake, ended: Vec<SessionView>) {
    let mut layout = Layout::new(Some(SessionId::parse(&ended[0].id).unwrap()));
    for (i, one) in ended.iter().enumerate().skip(1) {
        let pane = layout.new_tab(&(i + 1).to_string());
        layout.assign(pane, SessionId::parse(&one.id).unwrap());
    }
    layout.active_tab = 0;
    fake.layouts[0].1 = layout;
    fake.look.sessions.retain(|s| s.id == id(3));
    fake.ended = ended;
}

fn after_a_restart_with<'a>(
    screen: &str,
    cx: &'a mut TestAppContext,
    ended: Vec<SessionView>,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(by_hand(), cx, |fake| {
        put_in_tabs(fake, ended);
    });
    let shown = fake.attached.last().unwrap().id.clone();
    let n = (1..200).find(|n| id(*n) == shown).unwrap();
    had_ended(&fake, n, screen, End::Exited(None));
    fake.run(cx);
    a_while_later(cx);
    (fake, shell, cx)
}

/// The same with a service that lets it go on when it is asked to.
fn back_by_itself<'a>(
    settings: Settings,
    cx: &'a mut TestAppContext,
    ended: Vec<SessionView>,
    change: impl FnOnce(&mut Fake),
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    at_work_with(settings, cx, |fake| {
        put_in_tabs(fake, ended);
        fake.goes_on = true;
        change(fake);
    })
}

/// What is in the tabs of shop-api, by name; in brackets what does not run.
fn in_the_tabs(fake: &Fake) -> Vec<String> {
    let name = |id: String| match fake.look.sessions.iter().find(|s| s.id == id) {
        Some(session) => session.alias.clone(),
        None => format!("({})", fake.ended.iter().find(|s| s.id == id).unwrap().alias),
    };
    tabs(fake).into_iter().map(name).collect()
}

#[gpui::test]
fn what_stopped_with_the_service_goes_on_by_itself(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = back_by_itself(Settings::default(), cx, two_agents_and_a_shell(), |_| {});
    assert_eq!(in_the_tabs(&fake), ["api", "tests", "logs"]);
    assert!(again(&fake).is_empty(), "the service did it, once");
    assert!(cx.debug_bounds("button Continue all").is_none(), "no line to put away");
    assert_eq!(told(&shell, cx), ["3 terminals went on where they were."]);
    // It works at once in the pane where it was.
    let new = tabs(&fake)[0].clone();
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(new.clone())));
    let n = (100..200).find(|n| id(*n) == new).unwrap();
    cx.simulate_input("hi");
    assert_eq!(fake.typed(n), "hi");
    // Opened once more, nothing starts twice.
    shell.update_in(cx, |s, window, cx| s.open_project(API.into(), window, cx));
    fake.run(cx);
    assert_eq!(fake.look.sessions.len(), 4);
}

/// The app was open the whole time: the keyboard is in the same conversation again.
#[gpui::test]
fn a_service_that_comes_back_brings_the_terminals_with_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    shell.update_in(cx, |s, window, cx| s.turn_pin(&id(1), window, cx));
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    fake.ended = vec![left(1, "api", "claude", Some(Continues::Yes)), left(2, "tests", "cmd.exe", None)];
    fake.look.sessions.retain(|s| s.id == id(3));
    fake.goes_on = true;
    fake.show(cx);
    assert_eq!(in_the_tabs(&fake), ["api", "tests"]);
    let new = tabs(&fake)[0].clone();
    shell.read_with(cx, |s, _| {
        assert_eq!((s.current(), s.settings.pinned.clone()), (Some(new.clone()), vec![new.clone()]));
        assert!(s.messages.iter().all(|m| !m.failure), "{:?}", s.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    });
}

#[gpui::test]
fn one_that_cannot_go_on_holds_up_no_other_and_says_why(cx: &mut TestAppContext) {
    let refuse = |fake: &mut Fake| fake.refuse_one = Some(id(1));
    let (fake, shell, cx) = back_by_itself(Settings::default(), cx, two_agents_and_a_shell(), refuse);
    assert_eq!(in_the_tabs(&fake), ["(api)", "tests", "logs"]);
    let said = told(&shell, cx);
    assert!(said[0].starts_with("api did not go on: ") && said[1].starts_with("2 terminals went on"), "{said:?}");
}

#[gpui::test]
fn what_was_put_away_or_is_not_certain_waits_for_the_person(cx: &mut TestAppContext) {
    let mut ended = two_agents_and_a_shell();
    ended[1].continues = Some(Continues::Choose);
    let settings = Settings { not_continued: vec![id(1)], ..Settings::default() };
    let (fake, shell, cx) = back_by_itself(settings, cx, ended, |_| {});
    assert_eq!(in_the_tabs(&fake), ["(api)", "(tests)", "logs"]);
    assert_eq!(told(&shell, cx), ["logs went on where it was."]);
}

#[gpui::test]
fn nothing_goes_on_when_that_is_turned_off_or_the_service_is_older(cx: &mut TestAppContext) {
    let (fake, _, _) = back_by_itself(by_hand(), cx, two_agents_and_a_shell(), |_| {});
    assert_eq!(in_the_tabs(&fake), ["(api)", "(tests)", "(logs)"]);
    let (_, _, cx) = back_by_itself(Settings::default(), cx, two_agents_and_a_shell(), |fake| fake.look.contract = 7);
    assert!(cx.debug_bounds("button Continue all").is_some(), "then it is offered as before");
}

/// The tabs of workspaces that are not open are looked at too: that starts nothing.
#[gpui::test]
fn a_workspace_goes_on_only_when_it_is_opened(cx: &mut TestAppContext) {
    let cart = SessionView { workspace: WEB.into(), ..left(3, "cart", "claude", Some(Continues::Yes)) };
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.goes_on = true;
        fake.look.sessions.pop();
        fake.ended = vec![cart];
    });
    assert_eq!(fake.look.sessions.len(), 2);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    assert_eq!(fake.look.sessions.last().unwrap().alias, "cart");
}

fn told(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.messages.iter().map(|m| m.text.to_string()).collect())
}

/// Which were started again, and whether with their conversation.
fn again(fake: &Fake) -> Vec<(String, bool)> {
    let one = |r: &Request| match r {
        Request::StartAgain { session, going_on, .. } => Some((session.clone(), *going_on)),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

fn says(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(format!("words {words}").leak()).is_some()
}

const GONE: &str = "Its last screen is gone: the local service keeps it only while it runs.";

#[gpui::test]
fn an_empty_pane_says_why_it_is_empty(cx: &mut TestAppContext) {
    let (_fake, _, cx) = after_a_restart_with("", cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    assert!(says(cx, "Stopped with Weavr.") && says(cx, GONE));
}

#[gpui::test]
fn a_last_screen_that_is_there_speaks_for_itself(cx: &mut TestAppContext) {
    let (_fake, _, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    assert!(says(cx, "Stopped with Weavr.") && !says(cx, GONE));
}

/// It had ended by itself, and the service was stopped after that.
#[gpui::test]
fn the_same_when_the_service_stopped_later(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    had_ended(&fake, 1, "", End::Exited(Some(3)));
    fake.run(cx);
    assert!(says(cx, "The program ended with code 3.") && says(cx, GONE));
}

/// The service has its screen, and nothing is on it: nothing was lost.
#[gpui::test]
fn a_program_that_wrote_nothing_lost_nothing(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    had_ended(&fake, 1, "\x1b[?25h\x1b[m\x1b[H\x1b[J", End::Exited(Some(0)));
    fake.run(cx);
    assert!(says(cx, "The program ended with code 0.") && !says(cx, GONE));
}

#[gpui::test]
fn an_agent_goes_on_with_its_conversation_or_begins_a_new_one(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    assert!(says(cx, "Stopped with Weavr.") && says(cx, "Enter: Continue"));
    assert!(click(cx, "Continue"));
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), true)]);
    assert!(!panes::terminals_in(&fake.layout(API).tabs[0]).contains(&id(1)), "in the pane where it was");

    let (mut fake, _, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Choose))]);
    assert!(cx.debug_bounds("button Continue…").is_some(), "the tool will ask which one");
    assert!(click(cx, "Start again"));
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), false)]);
}

#[gpui::test]
fn enter_is_the_first_button(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), true)]);
    let (mut fake, _, cx) = after_a_restart(cx, vec![left(1, "tests", "cmd.exe", None)]);
    assert!(!click(cx, "Continue"));
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), false)]);
}

/// It ended while the window was open: what comes with the end counts, and later looks at the
/// list, which does not say it, take nothing away.
#[gpui::test]
fn an_agent_that_ended_by_itself_can_go_on_too(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work(cx);
    *fake.attached.iter().find(|a| a.id == id(1)).unwrap().screen.continues.lock().unwrap() = Some(Continues::Yes);
    end(&fake, 1, End::Exited(Some(0)));
    fake.look.sessions[0].state = SessionState::Exited;
    fake.show(cx);
    assert!(says(cx, "The program ended with code 0."));
    assert!(click(cx, "Continue"));
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), true)]);
}

/// The service of before knows no such request.
#[gpui::test]
fn with_an_older_service_a_program_starts_again_as_before(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| fake.look.contract = 3);
    end(&fake, 1, End::Exited(Some(0)));
    fake.run(cx);
    assert!(click(cx, "Start again"));
    fake.run(cx);
    assert_eq!((again(&fake).len(), fake.count(|r| matches!(r, Request::StartSession { .. }))), (0, 1));
}

#[gpui::test]
fn a_conversation_that_is_gone_is_said(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    fake.refuse = Some("nothing_to_continue");
    assert!(click(cx, "Continue"));
    fake.run(cx);
    let said = shell.read_with(cx, |s, _| s.messages[0].text.to_string());
    assert!(said.contains("Start again"), "{said}");
    assert_eq!(panes::terminals_in(&fake.layout(API).tabs[0]), [id(1)]);
}

fn two_agents_and_a_shell() -> Vec<SessionView> {
    let agent = |n, alias| left(n, alias, "claude", Some(Continues::Yes));
    vec![agent(1, "api"), agent(2, "tests"), left(4, "logs", "cmd.exe", None)]
}

#[gpui::test]
fn several_agents_go_on_at_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, two_agents_and_a_shell());
    assert!(cx.debug_bounds("cut 2 agents were open here.").is_some());
    assert!(again(&fake).is_empty(), "nothing starts by itself");
    assert!(click_seen(cx, "Continue all"));
    fake.run(cx);
    assert_eq!(again(&fake), [(id(1), true), (id(2), true)]);
    fake.show(cx);
    assert!(cx.debug_bounds("button Continue all").is_none());
    let layout = fake.layout(API).clone();
    assert_eq!((layout.active_tab, layout.tabs.len()), (0, 3), "the tab in front stays there");
    let there: Vec<String> = layout.tabs.iter().flat_map(panes::terminals_in).collect();
    assert!(!there.contains(&id(1)) && !there.contains(&id(2)) && there.contains(&id(4)));
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::ContinueAll)));
}

#[gpui::test]
fn one_of_several_goes_on_and_the_others_stay_on_offer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, two_agents_and_a_shell());
    assert!(click(cx, "Choose"));
    cx.run_until_parked();
    press(cx, "down");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(again(&fake), [(id(2), true)]);
    fake.show(cx);
    assert!(cx.debug_bounds("cut 1 agent was open here.").is_some());
    shell.read_with(cx, |s, _| assert!(s.possible(Command::ContinueAll)));
}

#[gpui::test]
fn an_offer_that_was_put_away_does_not_come_back(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, two_agents_and_a_shell());
    assert!(click(cx, "Not now"));
    fake.run(cx);
    assert!(cx.debug_bounds("button Continue all").is_none());
    shell.update_in(cx, |s, window, cx| s.open_project(API.into(), window, cx));
    fake.run(cx);
    assert!(cx.debug_bounds("button Continue all").is_none());
    shell.read_with(cx, |s, _| assert_eq!(s.settings.not_continued, [id(1), id(2)]));
    // The button in the pane stays.
    assert!(cx.debug_bounds("button Continue").is_some());
}

/// Not those with a conversation that can go on: closing them would lose just that.
#[gpui::test]
fn the_tabs_that_ended_are_closed_together(cx: &mut TestAppContext) {
    let agent = left(1, "api", "claude", Some(Continues::Yes));
    let shell_ = |n, alias| left(n, alias, "cmd.exe", None);
    let (mut fake, shell, cx) = after_a_restart(cx, vec![agent, shell_(2, "tests"), shell_(4, "logs")]);
    shell.update_in(cx, |s, window, cx| {
        assert!(s.possible(Command::CloseEndedTabs));
        s.run(Command::CloseEndedTabs, window, cx);
    });
    fake.run(cx);
    let there: Vec<String> = fake.layout(API).tabs.iter().flat_map(panes::terminals_in).collect();
    assert_eq!(there, [id(1)]);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::CloseEndedTabs)));
}

/// After a restart of the service there may be nothing else: then something can be started.
#[gpui::test]
fn all_tabs_can_be_closed_together(cx: &mut TestAppContext) {
    let shell_ = |n, alias| left(n, alias, "cmd.exe", None);
    let (mut fake, shell, cx) = after_a_restart(cx, vec![shell_(1, "api"), shell_(2, "tests")]);
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseEndedTabs, window, cx));
    fake.run(cx);
    fake.show(cx);
    assert!(fake.layout(API).tabs.is_empty());
    assert!(cx.debug_bounds("cut Command line (shell)").is_some(), "the list of what can be started");
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(fake.layout(API).tabs.len(), 1);
}

#[gpui::test]
fn a_tab_in_which_something_runs_is_not_closed(cx: &mut TestAppContext) {
    let (_, shell, cx) = at_work(cx);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::CloseEndedTabs)));
}

/// It ended before any window was open: nobody has seen its last lines.
#[gpui::test]
fn a_program_that_ended_unseen_gets_a_tab_once(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    let unseen = SessionView { state: SessionState::Exited, unplaced: true, exit_code: Some(1), ..session(5, "nightly", API) };
    let elsewhere = SessionView { id: id(6), workspace: WEB.into(), ..unseen.clone() };
    fake.look.sessions.extend([unseen, elsewhere]);
    fake.show(cx);
    let layout = fake.layout(API).clone();
    assert_eq!((layout.tabs.len(), layout.active_tab), (2, 0), "and it does not come to the front");
    assert_eq!(panes::terminals_in(&layout.tabs[1]), [id(5)]);
    // As its button does it.
    shell.update_in(cx, |s, window, cx| {
        s.go_to_tab(1, window, cx);
        s.run(Command::ClosePane, window, cx);
    });
    // Something else changes, so that the next look is a new one.
    fake.look.sessions.push(session(7, "other", WEB));
    fake.show(cx);
    assert_eq!(fake.layout(API).tabs.len(), 1, "closing it is final");
}

/// Their tabs are there, so the column has them too: dimmed, with what became of them in words.
#[gpui::test]
fn what_ended_stays_in_the_column(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, two_agents_and_a_shell());
    fake.look.sessions.push(SessionView { state: SessionState::Exited, ..session(9, "gone", API) });
    fake.show(cx);
    let rows = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, _| {
            let one = |row: Row| match row {
                Row::Project { project, running, .. } => format!("{} {running}", project.name),
                Row::Terminal(t) => t.name,
                Row::Ended(t) => format!("({})", t.name),
                _ => String::new(),
            };
            s.tree_rows().into_iter().map(one).collect::<Vec<_>>()
        })
    };
    assert_eq!(rows(&shell, cx), ["shop-api 0", "(api)", "(tests)", "(logs)", "shop-web 1", "cart"]);
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut stopped with Weavr").is_some());
    // By keyboard: it starts where the keyboard was, and Enter goes to the tab.
    shell.update_in(cx, |s, window, cx| s.run(Command::FocusTree, window, cx));
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| {
        assert_eq!((s.current(), s.messages.len()), (Some(id(4)), 0));
    });
    // Closed, it is gone from both.
    shell.update_in(cx, |s, window, cx| s.run(Command::ClosePane, window, cx));
    fake.run(cx);
    assert_eq!(rows(&shell, cx), ["shop-api 0", "(api)", "(tests)", "shop-web 1", "cart"]);
}

fn tabs(fake: &Fake) -> Vec<String> {
    fake.layout(API).tabs.iter().flat_map(panes::terminals_in).collect()
}

/// After that nobody offers it any more.
#[gpui::test]
fn closing_an_agent_that_could_go_on_asks_first(cx: &mut TestAppContext) {
    let ended = vec![left(1, "api", "claude", Some(Continues::Yes)), left(2, "cart", "claude", Some(Continues::Choose))];
    let (mut fake, shell, cx) = after_a_restart(cx, ended);
    assert!(click(cx, "Close"));
    fake.run(cx);
    assert!(says(cx, "Close api?"));
    // The keyboard is on Cancel.
    press(cx, "enter");
    fake.run(cx);
    assert_eq!(tabs(&fake), [id(1), id(2)]);
    shell.update_in(cx, |s, window, cx| s.close_tab(1, window, cx));
    fake.run(cx);
    assert!(says(cx, "Close cart?"));
    // The terminal interface puts another tab before it, meanwhile.
    shell.update_in(cx, |s, _, _| s.open.as_mut().unwrap().layout.tabs.swap(0, 1));
    assert!(click_seen(cx, "Close"));
    fake.run(cx);
    assert_eq!(tabs(&fake), [id(1)]);
}

/// Of one that ended behind another tab the service has to be asked.
#[gpui::test]
fn a_tab_nobody_looked_at_asks_too_and_a_plain_shell_does_not(cx: &mut TestAppContext) {
    let ended = vec![left(1, "api", "cmd", None), left(2, "cart", "claude", None)];
    let (mut fake, shell, cx) = after_a_restart(cx, ended);
    fake.ended[1].continues = Some(Continues::Yes);
    // Twice, before the service said anything: one question.
    for _ in 0..2 {
        shell.update_in(cx, |s, window, cx| s.close_tab(1, window, cx));
    }
    fake.run(cx);
    assert!(says(cx, "Close cart?"));
    press(cx, "escape");
    for _ in 0..2 {
        shell.update_in(cx, |s, window, cx| s.close_tab(0, window, cx));
    }
    fake.run(cx);
    assert_eq!(tabs(&fake), [id(2)], "the second click did not take the next tab");
}

/// The service has forgotten what ran before: the pane must not go on showing that.
#[gpui::test]
fn what_was_started_again_keeps_its_pane_when_the_tabs_changed_elsewhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    let theirs = &mut fake.layouts[0].1;
    theirs.new_tab("theirs");
    fake.revision += 1;
    assert!(click(cx, "Continue"));
    fake.run(cx);
    let new = fake.look.sessions.last().unwrap().id.clone();
    assert_eq!((tabs(&fake), fake.layout(API).tabs.len()), (vec![new], 2));
    // The other tabs are taken over; what the person was in stays in front.
    shell.read_with(cx, |s, _| {
        let shown = &s.open.as_ref().unwrap().layout;
        assert_eq!((&shown.tabs, shown.active_tab), (&fake.layout(API).tabs, 0));
    });
}

/// This window had it wrong: it is shown as it is.
#[gpui::test]
fn what_still_runs_is_shown_again(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    fake.refuse = Some("still_running");
    let before = fake.attached.len();
    assert!(click(cx, "Continue"));
    fake.run(cx);
    assert!(says(cx, "It still runs. It is shown again."));
    assert_eq!(fake.attached.len(), before + 1);
}
