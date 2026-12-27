//! Programs that ended: with their conversation, from the start, several at once, or put away.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::link::{End, Trouble, Update};
use weavr_app::ui::elsewhere::BETWEEN;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::settings::Settings;
use weavr_app_model::tree::Row;
use weavr_client::{Request, Response, SessionView};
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
fn back_by_itself(
    settings: Settings,
    cx: &mut TestAppContext,
    ended: Vec<SessionView>,
    change: impl FnOnce(&mut Fake),
) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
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
    // Said when the other workspace has had its turn.
    wait(&mut fake, cx);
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
    let refuse = |fake: &mut Fake| fake.cannot_go_on = vec![id(1)];
    let (mut fake, shell, cx) = back_by_itself(Settings::default(), cx, two_agents_and_a_shell(), refuse);
    wait(&mut fake, cx);
    assert_eq!(in_the_tabs(&fake), ["(api)", "tests", "logs"]);
    let said = told(&shell, cx);
    assert!(said[0].starts_with("api did not go on: ") && said[1].starts_with("2 terminals went on"), "{said:?}");
}

#[gpui::test]
fn what_was_put_away_or_is_not_certain_waits_for_the_person(cx: &mut TestAppContext) {
    let mut ended = two_agents_and_a_shell();
    ended[1].continues = Some(Continues::Choose);
    let settings = Settings { not_continued: vec![id(1)], ..Settings::default() };
    let (mut fake, shell, cx) = back_by_itself(settings, cx, ended, |_| {});
    wait(&mut fake, cx);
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

// ---- in the workspaces that are not open ----

const DOCS: &str = if cfg!(windows) { "C:\\code\\docs" } else { "/code/docs" };

/// Three workspaces with one agent in each. All of them stopped with the service.
fn three_workspaces(fake: &mut Fake) {
    let agent =
        |n, alias, folder: &str| SessionView { workspace: folder.into(), ..left(n, alias, "claude", Some(Continues::Yes)) };
    fake.layouts[0].1 = tab_with(1);
    fake.project(DOCS, tab_with(4), 7);
    fake.look.sessions.clear();
    fake.ended = vec![agent(1, "api", API), agent(3, "cart", WEB), agent(4, "guide", DOCS)];
    fake.goes_on = true;
}

fn after_all_stopped(
    settings: Settings,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut Fake),
) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_with(settings, cx, |fake| {
        three_workspaces(fake);
        change(fake);
    })
}

/// Whether something may start for this request.
fn starts(r: &Request) -> bool {
    matches!(r, Request::OpenWorkspace { go_on: Some(_), .. })
}

/// The workspaces in which something was to go on, in the order of asking, and what was not to.
fn went(fake: &Fake) -> Vec<(String, Vec<String>)> {
    let one = |r: &Request| match r {
        Request::OpenWorkspace { path, go_on: Some(away), .. } => Some((path.display().to_string(), away.clone())),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

fn folders(fake: &Fake) -> Vec<String> {
    went(fake).into_iter().map(|(folder, _)| folder).collect()
}

/// Those that were opened as a person opens one: the service takes that for using them.
fn opened(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| match r {
        Request::OpenWorkspace { path, unseen: false, .. } => Some(path.display().to_string()),
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

fn wait(fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(BETWEEN);
    fake.run(cx);
}

/// Longer than all of them take.
fn the_others_too(fake: &mut Fake, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        wait(fake, cx);
    }
    fake.show(cx);
}

fn running(fake: &Fake) -> Vec<&str> {
    fake.look.sessions.iter().map(|s| s.alias.as_str()).collect()
}

fn rows(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row: Row| match row {
        Row::Project { project, .. } => project.name,
        Row::Terminal(t) => format!("{}{}", "> ".repeat(t.depth), t.name),
        Row::Ended(t) => format!("{}({})", "> ".repeat(t.depth), t.name),
        _ => String::new(),
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().map(one).collect())
}

/// What the person has before them: the workspace, its tabs, the terminal with the keyboard.
fn seen(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (String, Layout, Option<String>, Option<String>) {
    shell.read_with(cx, |s, _| {
        let open = s.open.as_ref().unwrap();
        (open.key.clone(), open.layout.clone(), s.current(), s.settings.project.clone())
    })
}

#[gpui::test]
fn every_workspace_goes_on_one_after_another_and_the_open_one_first(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    assert_eq!((folders(&fake), running(&fake)), (vec![API.into()], vec!["api"]));
    assert_eq!(rows(&shell, cx), ["docs", "(guide)", "shop-api", "api", "shop-web", "(cart)"]);
    assert!(told(&shell, cx).is_empty(), "that comes at the end");
    let (before, attached) = (seen(&shell, cx), fake.attached.len());
    cx.simulate_input("git pu");
    cx.executor().advance_clock(BETWEEN);
    let mut asked = fake.hold(starts, cx);
    // The next one waits for the answer, however long that takes, and then a little more.
    for _ in 0..5 {
        wait(&mut fake, cx);
    }
    assert_eq!((asked.len(), folders(&fake)), (1, vec![API.into(), DOCS.into()]));
    asked.remove(0).go_on(&mut fake, cx);
    assert_eq!((folders(&fake).len(), running(&fake)), (2, vec!["api", "guide"]));
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake), [API, DOCS, WEB], "those used last first");
    assert_eq!(rows(&shell, cx), ["docs", "guide", "shop-api", "api", "shop-web", "cart"]);
    // Nothing the person sees is another one, and what they type goes where it went.
    cx.simulate_input("sh");
    assert_eq!((seen(&shell, cx), fake.attached.len()), (before, attached));
    let n = (100..200).find(|n| Some(id(*n)) == shell.read_with(cx, |s, _| s.current())).unwrap();
    assert_eq!(fake.typed(n), "git push");
    assert_eq!(told(&shell, cx), ["3 terminals went on where they were, in 3 workspaces."], "once for all of them");
    assert_eq!(opened(&fake), [API], "to the service nobody has used the others");
}

/// The pause is for the computer: where nothing starts there is none.
#[gpui::test]
fn where_nothing_started_the_next_one_is_asked_for_at_once(cx: &mut TestAppContext) {
    let (fake, shell, cx) = after_all_stopped(Settings::default(), cx, |fake| fake.ended.retain(|s| s.alias == "cart"));
    assert_eq!((folders(&fake), running(&fake)), ([API, DOCS, WEB].map(String::from).to_vec(), vec!["cart"]));
    assert_eq!(told(&shell, cx), ["cart · shop-web went on where it was."]);
}

/// Whoever has one workspace only is asked for nothing more.
#[gpui::test]
fn without_another_workspace_there_is_nothing_more_to_ask(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |fake| fake.look.workspaces.truncate(1));
    assert_eq!(told(&shell, cx), ["api went on where it was."], "at once");
    let before = fake.asked.len();
    for _ in 0..3 {
        wait(&mut fake, cx);
    }
    // Whether the daily count is to be asked about is another matter.
    let more: Vec<_> = fake.asked[before..].iter().filter(|r| !matches!(r, Request::CountStatus)).collect();
    assert!(more.is_empty(), "{more:?}");
}

#[gpui::test]
fn that_is_done_once_and_not_with_every_workspace_that_is_opened(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    the_others_too(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake), [API, DOCS, WEB, WEB]);
    assert_eq!(running(&fake), ["api", "guide", "cart"]);
}

/// As after an update: the app was open the whole time.
#[gpui::test]
fn a_service_that_starts_anew_under_the_app_goes_on_everywhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    the_others_too(&mut fake, cx);
    assert!(told(&shell, cx).is_empty(), "nothing had stopped: {:?}", told(&shell, cx));
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    three_workspaces(&mut fake);
    let before = folders(&fake).len();
    fake.show(cx);
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake)[before..], [API, DOCS, WEB]);
    assert_eq!(rows(&shell, cx), ["docs", "guide", "shop-api", "api", "shop-web", "cart"]);
    assert_eq!(told(&shell, cx), ["3 terminals went on where they were, in 3 workspaces."]);
}

#[gpui::test]
fn nothing_goes_on_elsewhere_when_that_is_turned_off_or_the_service_is_older(cx: &mut TestAppContext) {
    let older = |fake: &mut Fake| fake.look.contract = 7;
    let nothing: fn(&mut Fake) = |_| {};
    for (settings, change) in [(by_hand(), nothing), (Settings::default(), older)] {
        let (mut fake, shell, cx) = after_all_stopped(settings, cx, change);
        the_others_too(&mut fake, cx);
        assert_eq!((folders(&fake).len(), running(&fake).len()), (0, 0));
        assert_eq!(rows(&shell, cx), ["docs", "(guide)", "shop-api", "(api)", "shop-web", "(cart)"]);
        assert!(told(&shell, cx).is_empty());
    }
    // Turned off while they go on: the next one stays as it is.
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    wait(&mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.goes_on = false));
    the_others_too(&mut fake, cx);
    assert_eq!(running(&fake), ["api", "guide"]);
    assert_eq!(told(&shell, cx), ["2 terminals went on where they were, in 2 workspaces."]);
}

/// It would take no notice of the word for a workspace nobody looks at, and open every one.
#[gpui::test]
fn a_service_that_would_open_them_is_asked_for_the_open_one_only(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |fake| fake.look.contract = 8);
    assert_eq!(told(&shell, cx), ["api went on where it was."], "at once: nothing more comes");
    the_others_too(&mut fake, cx);
    assert_eq!((folders(&fake), running(&fake)), (vec![API.into()], vec!["api"]));
    assert!(fake.asked.iter().all(|r| !matches!(r, Request::OpenWorkspace { unseen: true, .. })));
}

/// The same two rules as in the open one.
#[gpui::test]
fn what_was_put_away_or_is_not_certain_stays_elsewhere_too(cx: &mut TestAppContext) {
    let settings = Settings { not_continued: vec![id(9)], ..Settings::default() };
    let (mut fake, shell, cx) = after_all_stopped(settings, cx, |fake| fake.ended[2].continues = Some(Continues::Choose));
    // Put away while the others go on: that counts for the next one.
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.not_continued.push(id(3))));
    the_others_too(&mut fake, cx);
    let away = vec![id(9), id(3)];
    assert_eq!(went(&fake), [(API.into(), vec![id(9)]), (DOCS.into(), away.clone()), (WEB.into(), away)]);
    assert_eq!(rows(&shell, cx), ["docs", "(guide)", "shop-api", "api", "shop-web", "(cart)"]);
    assert_eq!(told(&shell, cx), ["api went on where it was."]);
}

#[gpui::test]
fn it_is_said_once_which_could_not_go_on_and_where(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |fake| fake.cannot_go_on = vec![id(3), id(4)]);
    the_others_too(&mut fake, cx);
    let said = told(&shell, cx);
    assert!(said[0].starts_with("cart · shop-web did not go on: "), "{said:?}");
    assert!(said[1].starts_with("guide · docs did not go on: "), "{said:?}");
    assert_eq!(said[2..], ["api went on where it was."]);
    // A click goes there.
    shell.update_in(cx, |s, window, cx| {
        let about = s.messages[0].about.clone().unwrap();
        s.choose(&about, window, cx);
    });
    fake.run(cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(3))));
}

/// There is only room for a few: many have one line, and a click says each with its reason.
#[gpui::test]
fn many_that_could_not_go_on_have_one_line(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |fake| {
        fake.cannot_go_on = vec![id(1), id(3), id(4)];
        // Two more that can, in one other workspace.
        for (n, alias) in [(5, "till"), (6, "stock")] {
            let folder = WEB.into();
            fake.ended.push(SessionView { workspace: folder, ..left(n, alias, "claude", Some(Continues::Yes)) });
            let pane = fake.layouts[1].1.new_tab(alias);
            fake.layouts[1].1.assign(pane, SessionId::parse(&id(n)).unwrap());
        }
    });
    the_others_too(&mut fake, cx);
    let said = ["3 terminals did not go on.", "2 terminals went on where they were · shop-web."];
    assert_eq!(told(&shell, cx), said);
    shell.update_in(cx, |s, window, cx| {
        let offer = s.messages[0].offer.clone().unwrap();
        s.take_offer(offer, window, cx);
    });
    let why = "That program was not found on this computer. Check its name, or give its full path.";
    for name in ["api", "guide · docs", "cart · shop-web"] {
        assert!(says(cx, &format!("{name} did not go on: {why}")), "{name}");
    }
    press(cx, "escape");
    assert!(!says(cx, &format!("api did not go on: {why}")));
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(1))));
}

/// They wait for their person, as the first look at them says: that is no news.
#[gpui::test]
fn agents_that_came_back_are_not_announced_one_by_one(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    the_others_too(&mut fake, cx);
    let back: Vec<u8> = (100..200).filter(|n| fake.look.sessions.iter().any(|s| s.id == id(*n))).collect();
    fake.stage(&back.iter().map(|n| (*n, "idle")).collect::<Vec<_>>());
    fake.show(cx);
    assert_eq!((back.len(), told(&shell, cx).len()), (3, 1), "{:?}", told(&shell, cx));
}

/// Its answer comes when the person is in that workspace and has changed something there.
#[gpui::test]
fn a_late_answer_does_not_disturb_a_workspace_that_was_opened_meanwhile(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    cx.executor().advance_clock(BETWEEN);
    let late = fake.hold(starts, cx).remove(0);
    let reply = fake.reply(&late.request);
    shell.update_in(cx, |s, window, cx| s.open_project(DOCS.into(), window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::NewShellTab, window, cx));
    fake.run(cx);
    let before = seen(&shell, cx);
    assert_eq!((before.0.as_str(), before.1.tabs.len()), (weavr_types::workspace_key(DOCS.as_ref()).as_str(), 2));
    late.answer(reply, cx);
    fake.run(cx);
    assert_eq!(seen(&shell, cx), before);
    // The next change is stored as if nothing had been.
    shell.update_in(cx, |s, window, cx| s.go_to_tab(0, window, cx));
    the_others_too(&mut fake, cx);
    assert_eq!((fake.layout(DOCS).tabs.len(), fake.layout(DOCS).active_tab), (2, 0));
    assert_eq!(running(&fake), ["api", "guide", "cmd", "cart"], "each once");
    assert_eq!(told(&shell, cx), ["3 terminals went on where they were, in 3 workspaces."]);
}

/// What goes on in a workspace that the person opens meanwhile belongs to the same total.
#[gpui::test]
fn a_workspace_that_is_opened_before_its_turn_is_not_asked_for_again(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    shell.update_in(cx, |s, window, cx| s.open_project(DOCS.into(), window, cx));
    fake.run(cx);
    assert!(told(&shell, cx).is_empty());
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake), [API, DOCS, WEB]);
    assert_eq!(told(&shell, cx), ["3 terminals went on where they were, in 3 workspaces."]);
}

/// The person closes one that ended there, while the service is letting it go on.
#[gpui::test]
fn what_is_changed_there_meanwhile_takes_no_new_terminal_away(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    cx.executor().advance_clock(BETWEEN);
    let late = fake.hold(starts, cx).remove(0);
    let reply = fake.reply(&late.request);
    shell.update_in(cx, |s, window, cx| s.take_from_others(&id(4), window, cx));
    let closing = fake.hold(|r| matches!(r, Request::SaveLayout { .. }), cx).remove(0);
    late.answer(reply, cx);
    closing.go_on(&mut fake, cx);
    the_others_too(&mut fake, cx);
    let new = fake.look.sessions.iter().find(|s| s.alias == "guide").unwrap().id.clone();
    assert_eq!(panes::terminals_in(&fake.layout(DOCS).tabs[0]), [new]);
    assert_eq!(rows(&shell, cx), ["docs", "guide", "shop-api", "api", "shop-web", "cart"]);
}

/// What the person sees is where it goes on: no failure, and no word of it.
fn is_shown(alias: &str, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.read_with(cx, |s, _| {
        assert_eq!(s.current().and_then(|id| s.terminal_name(&id)), Some(alias.to_owned()));
        assert!(s.messages.iter().all(|m| !m.failure), "{:?}", s.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    });
}

/// Its row was still the old one: the click means the terminal that goes on for it.
#[gpui::test]
fn a_click_on_one_that_is_going_on_leads_to_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    cx.executor().advance_clock(BETWEEN);
    let late = fake.hold(starts, cx).remove(0);
    shell.update_in(cx, |s, window, cx| s.choose(&id(4), window, cx));
    late.go_on(&mut fake, cx);
    fake.show(cx);
    is_shown("guide", &shell, cx);
    // Also from something older that still names it, such as a message.
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    fake.run(cx);
    is_shown("api", &shell, cx);
}

/// The terminal interface has let it go on, and the service has forgotten the old one.
#[gpui::test]
fn a_press_on_one_that_goes_on_already_shows_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx, vec![left(1, "api", "claude", Some(Continues::Yes))]);
    fake.goes_on = true;
    let (path, away) = (API.into(), Some(Vec::new()));
    fake.reply(&Request::OpenWorkspace { path, cols: 100, rows: 30, empty: true, ended: true, go_on: away, unseen: true });
    assert!(click(cx, "Continue"));
    fake.run(cx);
    fake.show(cx);
    assert_eq!((again(&fake).len(), running(&fake)), (1, vec!["cart", "api"]));
    is_shown("api", &shell, cx);
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(tabs(&fake)[0].clone())));
}

#[gpui::test]
fn a_service_that_goes_away_in_the_middle_breaks_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    cx.executor().advance_clock(BETWEEN);
    // Without an answer, before the window hears that it has gone.
    drop(fake.hold(starts, cx));
    wait(&mut fake, cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    let before = folders(&fake).len();
    for _ in 0..4 {
        wait(&mut fake, cx);
    }
    assert_eq!((folders(&fake).len(), running(&fake)), (before, vec!["api"]));
    assert_eq!(told(&shell, cx), ["api went on where it was."], "as far as it came");
    // Back again, everything goes on that has not yet.
    fake.show(cx);
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake)[before..], [API, DOCS, WEB]);
    assert_eq!(running(&fake), ["api", "guide", "cart"]);
    assert_eq!(told(&shell, cx)[0], "2 terminals went on where they were, in 2 workspaces.");
}

/// It goes away in the pause, when no answer is waited for.
#[gpui::test]
fn what_went_on_before_the_service_has_gone_is_said_all_the_same(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    let asked = folders(&fake).len();
    for _ in 0..4 {
        wait(&mut fake, cx);
    }
    assert_eq!((asked, folders(&fake).len()), (1, 1));
    assert_eq!(told(&shell, cx), ["api went on where it was."]);
}

#[gpui::test]
fn a_workspace_that_was_taken_off_the_list_is_not_asked_for(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
    shell.update_in(cx, |s, window, cx| s.forget_project(WEB.into(), window, cx));
    fake.run(cx);
    fake.look.workspaces.retain(|w| w.path.as_os_str() != WEB);
    the_others_too(&mut fake, cx);
    assert_eq!(folders(&fake), [API, DOCS]);
}

/// Taken off in the terminal interface a moment ago, or refused: neither holds up the others.
#[gpui::test]
fn a_workspace_the_service_does_not_let_go_on_is_skipped(cx: &mut TestAppContext) {
    let refused = Response::Error { code: "open_workspace_failed".into() };
    for reply in [Response::NotFound, refused] {
        let (mut fake, shell, cx) = after_all_stopped(Settings::default(), cx, |_| {});
        cx.executor().advance_clock(BETWEEN);
        fake.hold(starts, cx).remove(0).answer(reply, cx);
        the_others_too(&mut fake, cx);
        assert_eq!((folders(&fake), running(&fake)), ([API, DOCS, WEB].map(String::from).to_vec(), vec!["api", "cart"]));
        assert_eq!(told(&shell, cx), ["2 terminals went on where they were, in 2 workspaces."]);
    }
}

/// Pinned ones stay pinned, and a helper that had ended is below the one that goes on (`session-10` H-3).
#[gpui::test]
fn the_new_terminals_stand_where_the_old_ones_stood(cx: &mut TestAppContext) {
    let settings = Settings { pinned: vec![id(4)], ..Settings::default() };
    let (mut fake, shell, cx) = after_all_stopped(settings, cx, |fake| {
        let over = SessionView { state: SessionState::Exited, started_by: Some(id(3)), ..session(5, "review", WEB) };
        fake.ended.push(over);
        let web = &mut fake.layouts[1].1;
        let pane = web.new_tab("2");
        web.assign(pane, SessionId::parse(&id(5)).unwrap());
    });
    assert_eq!(rows(&shell, cx), ["", "(guide)", "docs", "shop-api", "api", "shop-web", "(cart)", "> (review)"]);
    the_others_too(&mut fake, cx);
    assert_eq!(rows(&shell, cx), ["", "guide", "docs", "shop-api", "api", "shop-web", "cart", "> (review)"]);
}

// ---- one by one ----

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
