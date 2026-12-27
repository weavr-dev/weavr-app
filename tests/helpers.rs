//! What an agent starts is listed below it, in its workspace, and shared like its own folder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use serde_json::json;
use support::*;
use weavr_app::link::{Trouble, Update};
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::settings::Settings;
use weavr_app_model::share::What;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};
use weavr_types::{Child, HELPER_STAYS as STAYS, Kind, SessionId, SessionState};

const DOCS: &str = if cfg!(windows) { "C:\\code\\docs" } else { "/code/docs" };

/// "api" started "writer" in a folder that nobody opened, and "checker" in its own.
fn with_helpers(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        let helper = |n, name, folder| SessionView { started_by: Some(id(1)), ..session(n, name, folder) };
        fake.look.sessions.push(SessionView { home: Some(API.into()), ..helper(4, "writer", DOCS) });
        fake.look.sessions.push(helper(5, "checker", API));
    })
}

fn listed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let one = |row| match row {
        Row::Project { project, .. } => project.name,
        Row::Terminal(t) => format!("{}{}", "> ".repeat(t.depth), t.name),
        Row::Ended(t) => format!("{}({})", "> ".repeat(t.depth), t.name),
        other => other.id(),
    };
    shell.read_with(cx, |s, _| s.tree_rows().into_iter().map(one).collect())
}

#[gpui::test]
fn a_helper_is_below_its_starter_and_opens_no_workspace(cx: &mut TestAppContext) {
    let (_, shell, cx) = with_helpers(cx);
    assert_eq!(listed(&shell, cx), ["shop-api", "api", "> writer", "> checker", "tests", "shop-web", "cart"]);
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut docs").is_some(), "the folder it runs in");
    let [api, writer] = [1, 4].map(|n| cx.debug_bounds(format!("row {}", id(n)).leak()).unwrap());
    assert!(writer.top() > api.top());
}

/// "writer" and the command with which "api" waits for it are one job (weavr#10).
#[gpui::test]
fn a_command_that_waits_for_a_listed_helper_has_no_row_of_its_own(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    shell.update(cx, |s, _| s.settings.only_agents = false);
    let command = |name: &str| Child::new(Kind::Shell, Some(name.into()));
    let waits = Child { waits_for: Some(id(4)), ..command("Wait for the writer") };
    fake.stage(&[(1, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![waits, command("cargo test")]);
    fake.show(cx);
    let of_api = |rows: Vec<String>| rows[1..5].to_vec();
    let test = format!("{} cargo test", id(1));
    assert_eq!(of_api(listed(&shell, cx)), ["api", &test, "> writer", "> checker"]);

    // Nothing else says what it waits for once the helper is not in the list.
    fake.look.sessions.retain(|s| s.id != id(4));
    fake.show(cx);
    let wait = format!("{} Wait for the writer", id(1));
    assert_eq!(of_api(listed(&shell, cx)), ["api", &wait, &test, "> checker"]);
}

/// Its workspace is the one that lists it.
#[gpui::test]
fn going_to_a_helper_opens_its_home(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    let before = fake.asked.len();
    shell.update_in(cx, |s, window, cx| s.go_to(&id(4), window, cx));
    fake.run(cx);
    let opened = |r: &Request| if let Request::OpenWorkspace { path, .. } = r { Some(path.clone()) } else { None };
    let opened: Vec<_> = fake.asked[before..].iter().filter_map(opened).collect();
    assert!(!opened.is_empty() && opened.iter().all(|path| path.as_os_str() == API), "{opened:?}");
    shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(4))));
}

/// The workspace it stands in is shared; the folder it runs in is not.
#[gpui::test]
fn a_share_of_the_workspace_does_not_reach_a_helper_from_elsewhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    fake.log_in();
    let ends = weavr_types::iso8601_utc(now_ms() + 600_000);
    let share = |folder: &str| {
        let key = weavr_types::workspace_key(std::path::Path::new(folder));
        serde_json::from_value(
            json!({"id": "grt_1", "scope": {"kind": "workspace", "id": "wsp_1"}, "workspace": key, "session_alias": "shop-api",
            "grantee": "elif", "team": "Shop", "capabilities": ["discover", "status"], "expires_at": ends}),
        )
        .unwrap()
    };
    let eyes = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| [1, 4, 5].map(|n| s.eye_of(&id(n)).is_some()));
    fake.look.shares = vec![share(API)];
    fake.show(cx);
    assert_eq!(eyes(cx), [true, false, true]);
    fake.look.shares = vec![share(DOCS)];
    fake.show(cx);
    assert_eq!(eyes(cx), [false, true, false]);
    // The form does not offer the workspace either: that would reach others.
    shell.update_in(cx, |s, window, cx| s.open_share(&id(4), window, cx));
    fake.run(cx);
    shell.read_with(cx, |s, _| {
        let Some(Overlay::Share(form)) = &s.overlay else { panic!("no form") };
        assert!(!form.places.iter().any(|place| matches!(place, What::Project { .. })));
    });
}

// ---- one that ended ----

/// "writer" and "checker" have a tab each, and the program in "writer" ends.
fn with_an_ended_helper(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    fake.look.sessions.push(session(6, "logs", API));
    fake.show(cx);
    // What is started elsewhere gets its tab a moment later.
    cx.executor().advance_clock(Duration::from_secs(3));
    fake.run(cx);
    ended(&mut fake, 4, cx);
    (fake, shell, cx)
}

/// The service lists it on, as one that ended.
fn ended(fake: &mut Fake, n: u8, cx: &mut VisualTestContext) {
    ended_with(0, fake, n, cx);
}

fn ended_with(code: i32, fake: &mut Fake, n: u8, cx: &mut VisualTestContext) {
    let one = fake.look.sessions.iter_mut().find(|s| s.id == id(n)).unwrap();
    (one.state, one.exit_code) = (SessionState::Exited, Some(code));
    fake.ended.push(one.clone());
    fake.show(cx);
}

/// `session-10` H-2: its folder is still beside it, and it is said whose helper it was.
#[gpui::test]
fn a_helper_that_ended_stays_below_its_starter(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    let all = ["shop-api", "api", "> (writer)", "> checker", "tests", "logs", "shop-web", "cart"];
    assert_eq!(listed(&shell, cx), all);
    cx.run_until_parked();
    assert!(cx.debug_bounds("cut docs").is_some(), "the folder it ran in");
    let mut row = |n| cx.debug_bounds(format!("row {}", id(n)).leak()).unwrap();
    let (api, writer, checker) = (row(1), row(4), row(5));
    assert!(api.bottom() <= writer.top() && writer.bottom() <= checker.top());
    // Opened from another workspace, nothing moves.
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    assert_eq!(listed(&shell, cx), all);
}

/// H-3: then it stands there like any other. A pinned one stays at the top.
#[gpui::test]
fn without_its_starter_an_ended_helper_stands_like_any_other(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    let begins = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("cut done · just now").unwrap().left()
    };
    let as_a_helper = begins(cx);
    ended(&mut fake, 1, cx);
    let all = ["shop-api", "(api)", "> (writer)", "tests", "checker", "logs", "shop-web", "cart"];
    assert_eq!(listed(&shell, cx), all, "the starter is still in the list, and what runs is nobody's helper now");
    shell.update_in(cx, |s, window, cx| s.close_pane_of(&id(1), window, cx));
    fake.run(cx);
    assert_eq!(listed(&shell, cx), ["shop-api", "tests", "(writer)", "checker", "logs", "shop-web", "cart"]);
    assert!(begins(cx) < as_a_helper, "further to the left");
    shell.update_in(cx, |s, window, cx| s.turn_pin(&id(4), window, cx));
    assert_eq!(listed(&shell, cx)[..3], ["pinned", "(writer)", "shop-api"]);
}

/// The starter goes on in a new terminal: it is that one's helper, before the service says so too.
#[gpui::test]
fn an_ended_helper_is_below_the_one_that_goes_on_for_its_starter(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    ended(&mut fake, 1, cx);
    for _ in 0..2 {
        let lead = shell.read_with(cx, |s, _| s.ended_here().into_iter().find(|t| t.name == "api").unwrap().id);
        shell.update_in(cx, |s, window, cx| s.start_over(&lead, false, true, window, cx));
        fake.run(cx);
        assert_eq!(listed(&shell, cx)[..3], ["shop-api", "api", "> (writer)"]);
        let new = fake.look.sessions.last().unwrap().id.clone();
        ended(&mut fake, (100..200).find(|n| id(*n) == new).unwrap(), cx);
        assert_eq!(listed(&shell, cx)[..3], ["shop-api", "(api)", "> (writer)"]);
    }
}

/// With Alt its tab goes up and down, and so does a terminal beside the group; with the mouse too.
#[gpui::test]
fn rows_are_moved_past_an_ended_helper(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    let tabs = |fake: &Fake| fake.layout(API).tabs.iter().map(|tab| panes::terminals_in(tab)[0].clone()).collect::<Vec<_>>();
    assert_eq!(tabs(&fake), [id(1), id(4), id(5), id(6)]);
    shell.update_in(cx, |s, window, cx| {
        s.run(Command::FocusTree, window, cx);
        let rows = s.tree_rows();
        s.put_tree_at(rows.iter().position(|row| row.id() == id(4)).unwrap(), &rows);
    });
    press(cx, "alt-down");
    fake.run(cx);
    assert_eq!(tabs(&fake), [id(1), id(5), id(4), id(6)]);
    assert_eq!(listed(&shell, cx)[1..4], ["api", "> checker", "> (writer)"], "among the helpers");
    cx.run_until_parked();
    let mut row = |n| cx.debug_bounds(format!("row {}", id(n)).leak()).unwrap().center();
    let (from, to) = (row(6), row(4));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for at in [from + point(px(8.), px(8.)), to - point(px(0.), px(8.))] {
        cx.simulate_mouse_move(at, Some(MouseButton::Left), Modifiers::default());
        cx.run_until_parked();
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    fake.run(cx);
    assert_eq!(tabs(&fake), [id(1), id(5), id(6), id(4)]);
}

// ---- one that finished leaves by itself (weavr-app#44) ----

const SECOND: Duration = Duration::from_secs(1);

fn later(time: Duration, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    fake.run(cx);
}

fn tabs(fake: &Fake, project: &str) -> Vec<Vec<String>> {
    fake.layout(project).tabs.iter().map(panes::terminals_in).collect()
}

#[gpui::test]
fn ten_helpers_that_finished_leave_no_row_and_no_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    for n in 10..20 {
        fake.look.sessions.push(SessionView { started_by: Some(id(1)), ..session(n, &format!("review-{n}"), API) });
    }
    fake.show(cx);
    later(3 * SECOND, &mut fake, cx);
    assert_eq!((listed(&shell, cx).len(), tabs(&fake, API).len()), (15, 11));
    (10..20).for_each(|n| ended(&mut fake, n, cx));
    later(STAYS - SECOND, &mut fake, cx);
    assert_eq!((listed(&shell, cx).len(), tabs(&fake, API).len()), (15, 11), "a person still sees that they are done");
    later(2 * SECOND, &mut fake, cx);
    assert_eq!(listed(&shell, cx), ["shop-api", "api", "tests", "shop-web", "cart"]);
    assert_eq!(tabs(&fake, API), [[id(1), id(2)]]);
    // Whoever is in a terminal does not notice.
    cx.simulate_keystrokes("a");
    fake.run(cx);
    assert_eq!(fake.typed(1), "a");
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

#[gpui::test]
fn what_failed_or_is_kept_or_was_started_by_hand_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    let helper = |n, name, starter| SessionView { started_by: Some(id(starter)), ..session(n, name, API) };
    fake.look.sessions.extend([session(6, "by-hand", API), helper(7, "pinned", 1), helper(8, "answered", 1)]);
    fake.look.sessions.extend([helper(9, "lead", 1), helper(10, "below", 9)]);
    fake.show(cx);
    later(3 * SECOND, &mut fake, cx);
    shell.update_in(cx, |s, window, cx| {
        s.turn_pin(&id(7), window, cx);
        s.go_to(&id(8), window, cx);
    });
    fake.run(cx);
    cx.simulate_keystrokes("y");
    shell.update_in(cx, |s, window, cx| s.go_to(&id(1), window, cx));
    fake.run(cx);
    ended_with(3, &mut fake, 4, cx);
    ended_with(3, &mut fake, 10, cx);
    [6, 7, 8, 9].into_iter().for_each(|n| ended(&mut fake, n, cx));
    let all = listed(&shell, cx);
    later(10 * STAYS, &mut fake, cx);
    assert_eq!(listed(&shell, cx), all);

    // What kept these two goes: the one that failed is closed, the other is not pinned any more.
    shell.update_in(cx, |s, window, cx| {
        s.close_pane_of(&id(10), window, cx);
        s.turn_pin(&id(7), window, cx);
    });
    fake.run(cx);
    later(SECOND, &mut fake, cx);
    let without = |names: &[&str]| all.iter().filter(|one| !names.contains(&one.as_str())).cloned().collect::<Vec<_>>();
    assert_eq!(all[..3], ["pinned", "(pinned)", "shop-api"]);
    let mut left = without(&["> (lead)", "> > (below)", "pinned", "(pinned)"]);
    let last_helper = left.iter().position(|one| one == "> (answered)").unwrap();
    left.insert(last_helper, "> (pinned)".into());
    assert_eq!(listed(&shell, cx), left, "the time of its starter was over");
    later(STAYS, &mut fake, cx);
    left.remove(last_helper);
    assert_eq!(listed(&shell, cx), left);
}

/// It is still in the list who started what runs.
#[gpui::test]
fn one_whose_own_helper_still_runs_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    fake.look.sessions.push(SessionView { started_by: Some(id(5)), ..session(6, "below", API) });
    fake.show(cx);
    later(3 * SECOND, &mut fake, cx);
    ended(&mut fake, 5, cx);
    later(2 * STAYS, &mut fake, cx);
    let checker = |cx: &mut VisualTestContext| listed(&shell, cx).contains(&"> (checker)".into());
    assert!(checker(cx));
    ended(&mut fake, 6, cx);
    later(STAYS + SECOND, &mut fake, cx);
    later(SECOND, &mut fake, cx);
    assert!(!checker(cx));
}

/// The time begins when the person looks at something else.
#[gpui::test]
fn one_that_a_person_looks_at_stays_as_long(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    fake.show(cx);
    later(3 * SECOND, &mut fake, cx);
    let go = |n, fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.go_to(&id(n), window, cx));
        fake.run(cx);
    };
    let is_there = |n, cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.has_a_tab(&id(n)));
    ended(&mut fake, 4, cx);
    later(STAYS - SECOND, &mut fake, cx);
    go(4, &mut fake, cx);
    later(10 * STAYS, &mut fake, cx);
    assert!(is_there(4, cx), "its tab is in front");
    go(1, &mut fake, cx);
    later(STAYS - SECOND, &mut fake, cx);
    assert!(is_there(4, cx));

    // The keys of the list are on its row.
    shell.update_in(cx, |s, window, cx| {
        s.run(Command::FocusTree, window, cx);
        let rows = s.tree_rows();
        s.put_tree_at(rows.iter().position(|row| row.id() == id(4)).unwrap(), &rows);
        cx.notify();
    });
    later(10 * STAYS, &mut fake, cx);
    assert!(is_there(4, cx), "its row is chosen");
    press(cx, "up");
    later(STAYS - SECOND, &mut fake, cx);
    assert!(is_there(4, cx));
    later(2 * SECOND, &mut fake, cx);
    assert!(!is_there(4, cx));
}

/// Nothing goes from under a menu; it goes when that is closed.
#[gpui::test]
fn while_a_menu_is_open_nothing_leaves(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    cx.run_until_parked();
    let row = cx.debug_bounds(format!("row {}", id(4)).leak()).unwrap().center();
    cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
    later(2 * STAYS, &mut fake, cx);
    shell.read_with(cx, |s, _| assert!(s.has_a_tab(&id(4)) && matches!(s.overlay, Some(Overlay::Menu { .. }))));
    press(cx, "escape");
    later(SECOND, &mut fake, cx);
    shell.read_with(cx, |s, _| assert!(!s.has_a_tab(&id(4))));
}

/// The person has gone to another workspace. To store the tabs of the first one would count as using
/// it, and `weavr` opens the one that was used last: they go when it is opened.
#[gpui::test]
fn it_leaves_a_workspace_that_is_not_open_too(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    ended(&mut fake, 5, cx);
    let open = |project: &'static str, fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_project(project.into(), window, cx));
        fake.run(cx);
    };
    let current = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.current());
    open(WEB, &mut fake, cx);
    let asked = fake.asked.len();
    later(STAYS + SECOND, &mut fake, cx);
    let without = ["shop-api", "api", "tests", "logs", "shop-web", "cart"];
    assert_eq!(listed(&shell, cx), without);
    let touched = |r: &Request| match r {
        Request::SaveLayout { path, .. } | Request::OpenWorkspace { path, .. } => path.as_os_str() == API,
        _ => false,
    };
    assert!(!fake.asked[asked..].iter().any(touched));
    assert_eq!(current(cx), Some(id(3)));
    open(API, &mut fake, cx);
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(6)]]);
    assert_eq!((listed(&shell, cx), current(cx)), (without.map(String::from).to_vec(), Some(id(1))));

    // One whose tab was in front there is seen again, and has its time once more.
    shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
    fake.run(cx);
    let back = current(cx);
    assert!(back == Some(id(4)) || back == Some(id(5)));
    open(WEB, &mut fake, cx);
    later(STAYS + SECOND, &mut fake, cx);
    assert_eq!(listed(&shell, cx), without);
    open(API, &mut fake, cx);
    later(2 * STAYS, &mut fake, cx);
    assert_eq!((listed(&shell, cx).len(), current(cx)), (7, back.clone()));
    shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
    fake.run(cx);
    assert_ne!(current(cx), back, "the other one is brought back, not the one that is there");
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

/// What the terminal interface changed a moment before is not undone.
#[gpui::test]
fn it_leaves_the_tabs_as_they_were_changed_elsewhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    fake.layouts[0].1.tabs[0].title = Some("money".into());
    fake.revision += 1;
    later(STAYS + SECOND, &mut fake, cx);
    assert_eq!((tabs(&fake, API).len(), fake.layout(API).tabs[0].title.clone()), (3, Some("money".into())));
    shell.read_with(cx, |s, _| assert!(s.messages.is_empty()));
}

/// A request would start a service again that its owner has stopped.
#[gpui::test]
fn without_the_service_nothing_leaves_and_nothing_is_asked(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    fake.updates.send(Update::Down(Trouble::Lost)).unwrap();
    fake.run(cx);
    let asked = fake.asked.len();
    later(2 * STAYS, &mut fake, cx);
    assert_eq!(fake.asked.len(), asked);
    shell.read_with(cx, |s, _| assert!(s.has_a_tab(&id(4))));
    fake.show(cx);
    later(SECOND, &mut fake, cx);
    shell.read_with(cx, |s, _| assert!(!s.has_a_tab(&id(4)), "its time went on"));
}

/// The service keeps its last screen, so it can come back, with a tab in front.
#[gpui::test]
fn one_that_left_comes_back_with_undo_closing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    ended(&mut fake, 5, cx);
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
    later(STAYS + SECOND, &mut fake, cx);
    for (n, name) in [(5, "> (checker)"), (4, "> (writer)")] {
        shell.update_in(cx, |s, window, cx| {
            assert!(s.possible(Command::TakeBack));
            s.run(Command::TakeBack, window, cx);
        });
        fake.run(cx);
        assert!(listed(&shell, cx).contains(&name.to_owned()));
        shell.read_with(cx, |s, _| assert_eq!(s.current(), Some(id(n)), "the last one first"));
        assert_eq!(fake.attached.last().unwrap().id, id(n));
    }
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

/// What the person starts again is theirs from then on.
#[gpui::test]
fn one_that_a_person_started_again_stays(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    shell.update_in(cx, |s, window, cx| s.start_over(&id(4), false, false, window, cx));
    fake.run(cx);
    let new = fake.look.sessions.last().unwrap().id.clone();
    ended(&mut fake, (100..200).find(|n| id(*n) == new).unwrap(), cx);
    later(2 * STAYS, &mut fake, cx);
    assert_eq!(listed(&shell, cx)[..3], ["shop-api", "api", "> (writer)"]);
}

/// "api" started these, and all of them have a tab. Each: its number and name, with what code it ended,
/// and how many seconds before the app is opened.
fn opened_after<'a>(
    ends: &[(u8, &str, i32, i64)],
    pinned: &[u8],
    front: Option<usize>,
    cx: &'a mut TestAppContext,
) -> (Fake, Entity<Shell>, &'a mut VisualTestContext) {
    let settings = Settings { pinned: pinned.iter().map(|n| id(*n)).collect(), ..Settings::default() };
    at_work_with(settings, cx, |fake| {
        for (n, name, code, ago) in ends {
            let layout = &mut fake.layouts[0].1;
            let pane = layout.new_tab(name);
            layout.assign(pane, SessionId::parse(&id(*n)).unwrap());
            let one = SessionView {
                state: SessionState::Exited,
                exit_code: Some(*code),
                started_by: Some(id(1)),
                ended_at_ms: Some(now_ms() - ago * 1000),
                ..session(*n, name, API)
            };
            // The service still has its last screen.
            fake.look.sessions.push(one.clone());
            fake.ended.push(one);
        }
        fake.layouts[0].1.active_tab = front.unwrap_or(0);
    })
}

/// `session-10` H-9: the time counts from the end that the service wrote down, not from when this
/// window was opened.
#[gpui::test]
fn one_that_finished_long_ago_is_gone_when_the_app_is_opened(cx: &mut TestAppContext) {
    let all = [(4, "old", 0, 3600), (5, "new", 0, 10), (6, "pinned", 0, 3600), (7, "failed", 3, 3600)];
    let (mut fake, shell, cx) = opened_after(&all, &[6], None, cx);
    fake.run(cx);
    let with_new = ["pinned", "(pinned)", "shop-api", "api", "> (new)", "> (failed)", "tests", "shop-web", "cart"];
    assert_eq!(listed(&shell, cx), with_new);
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(5)], vec![id(6)], vec![id(7)]]);
    later(18 * SECOND, &mut fake, cx);
    assert_eq!(listed(&shell, cx), with_new, "a person still sees that it is done");
    later(3 * SECOND, &mut fake, cx);
    let mut left = with_new.to_vec();
    left.retain(|one| *one != "> (new)");
    assert_eq!(listed(&shell, cx), left);

    // What is not pinned any more has all of its time, whenever it ended.
    shell.update_in(cx, |s, window, cx| s.turn_pin(&id(6), window, cx));
    later(STAYS - SECOND, &mut fake, cx);
    assert!(listed(&shell, cx).contains(&"> (pinned)".into()));
    later(2 * SECOND, &mut fake, cx);
    assert!(!listed(&shell, cx).contains(&"> (pinned)".into()));
}

/// Its tab was in front when the app was closed, or "Undo" brings it back: a person sees it.
#[gpui::test]
fn one_that_finished_long_ago_stays_while_a_person_looks_at_it(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = opened_after(&[(4, "old", 0, 3600), (5, "older", 0, 7200)], &[], Some(1), cx);
    let is_there = |n, cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.has_a_tab(&id(n)));
    later(2 * STAYS, &mut fake, cx);
    assert!(is_there(4, cx) && !is_there(5, cx));
    shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
    fake.run(cx);
    later(2 * STAYS, &mut fake, cx);
    assert!(is_there(5, cx) && !is_there(4, cx), "the one that was in front had its time");
    shell.update_in(cx, |s, window, cx| s.go_to(&id(1), window, cx));
    fake.run(cx);
    later(STAYS - SECOND, &mut fake, cx);
    assert!(is_there(5, cx), "all of it, from then on");
    later(2 * SECOND, &mut fake, cx);
    assert!(!is_there(5, cx));
}

// ---- what became of it, and the button in its row (weavr-app#54) ----

fn sees(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn center(cx: &mut VisualTestContext, selector: &str) -> gpui::Point<gpui::Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}")).center()
}

/// The pointer goes to its row, and then its button is pressed.
fn close_row(n: u8, fake: &mut Fake, cx: &mut VisualTestContext) {
    let row = center(cx, &format!("row {}", id(n)));
    cx.simulate_mouse_move(row, None, Modifiers::default());
    let button = center(cx, &format!("close row {}", id(n)));
    cx.simulate_click(button, Modifiers::default());
    fake.run(cx);
}

/// It stays in the list, so it may not look as if it hung.
#[gpui::test]
fn a_helper_that_failed_says_so_and_since_when(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with_helpers(cx);
    fake.look.sessions.push(session(6, "logs", API));
    fake.show(cx);
    later(3 * SECOND, &mut fake, cx);
    ended_with(3, &mut fake, 4, cx);
    ended(&mut fake, 5, cx);
    let one = fake.look.sessions.iter_mut().find(|s| s.id == id(6)).unwrap();
    one.state = SessionState::Exited;
    fake.ended.push(one.clone());
    fake.show(cx);
    let signs = [(4, "failed"), (5, "done"), (6, "ended")].map(|(n, sign)| format!("sign {} {sign}", id(n)));
    for seen in signs.iter().map(String::as_str).chain(["cut failed, code 3 · just now", "cut done · just now"]) {
        assert!(sees(cx, seen), "{seen}");
    }
    assert!(sees(cx, "cut ended · just now"), "nobody knows with what code");
    later(4 * 60 * SECOND, &mut fake, cx);
    assert!(sees(cx, "cut failed, code 3 · 4 min"));
}

/// The service knows when it ended, also before this window was opened.
#[gpui::test]
fn one_that_had_ended_before_says_since_when(cx: &mut TestAppContext) {
    let (_, _, cx) = opened_after(&[(4, "failed", 3, 2 * 3600)], &[], None, cx);
    assert!(sees(cx, "cut failed, code 3 · 2 h"));
}

/// An older service does not say when: nothing is said that this window cannot know.
#[gpui::test]
fn one_that_had_ended_before_says_no_time(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| {
        let old = fake.look.sessions.remove(1);
        fake.ended = vec![SessionView { state: SessionState::Exited, exit_code: Some(3), ..old }];
    });
    assert!(sees(cx, "cut failed, code 3"));
    later(60 * SECOND, &mut fake, cx);
    assert!(sees(cx, "cut failed, code 3"));
}

/// As the cross of a tab: it comes with the pointer, and "Undo" brings back what it closed.
#[gpui::test]
fn the_button_in_its_row_closes_one_that_ended(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    ended_with(3, &mut fake, 5, cx);
    let button = |n| format!("close row {}", id(n));
    assert!([1, 4, 5].iter().all(|n| !sees(cx, &button(*n))));
    let runs = center(cx, &format!("row {}", id(1)));
    cx.simulate_mouse_move(runs, None, Modifiers::default());
    assert!(!sees(cx, &button(1)), "what runs is not closed from here");
    for (n, name) in [(5, "> (checker)"), (4, "> (writer)")] {
        close_row(n, &mut fake, cx);
        assert!(!listed(&shell, cx).contains(&name.to_owned()));
        shell.read_with(cx, |s, _| assert!(s.overlay.is_none() && s.current() == Some(id(1)), "the row was not chosen"));
    }
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(6)]]);
    for name in ["> (writer)", "> (checker)"] {
        shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
        fake.run(cx);
        assert!(listed(&shell, cx).contains(&name.to_owned()), "the last one first");
    }
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
}

/// Beside one that runs only its own pane goes.
#[gpui::test]
fn the_button_in_a_row_leaves_the_other_pane(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work(cx);
    ended_with(3, &mut fake, 2, cx);
    close_row(2, &mut fake, cx);
    assert_eq!(tabs(&fake, API), [[id(1)]]);
    assert_eq!(listed(&shell, cx), ["shop-api", "api", "shop-web", "cart"]);
}

#[gpui::test]
fn the_button_closes_one_in_a_workspace_that_is_not_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_an_ended_helper(cx);
    ended_with(3, &mut fake, 5, cx);
    let open = |project: &'static str, fake: &mut Fake, cx: &mut VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.open_project(project.into(), window, cx));
        fake.run(cx);
    };
    open(WEB, &mut fake, cx);
    close_row(5, &mut fake, cx);
    assert!(!listed(&shell, cx).contains(&"> (checker)".to_owned()));
    assert_eq!(tabs(&fake, API), [vec![id(1), id(2)], vec![id(4)], vec![id(6)]]);
    shell.read_with(cx, |s, _| {
        assert_eq!(s.current(), Some(id(3)), "the row was not chosen");
        assert!(s.overlay.is_none() && s.messages.iter().all(|m| !m.failure));
    });
    // As with everything that was closed: where it was.
    shell.read_with(cx, |s, _| assert!(!s.possible(Command::TakeBack)));
    open(API, &mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::TakeBack, window, cx));
    fake.run(cx);
    open(WEB, &mut fake, cx);
    assert!(listed(&shell, cx).contains(&"> (checker)".to_owned()));
}

/// The service forgets how a conversation goes on once its tab is closed, wherever that is.
#[gpui::test]
fn the_button_asks_before_a_conversation_is_given_up(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    later(3 * SECOND, &mut fake, cx);
    for one in &mut fake.look.sessions {
        one.continues = (one.id == id(4)).then_some(weavr_types::Continues::Yes);
    }
    ended_with(3, &mut fake, 4, cx);
    for project in [API, WEB] {
        shell.update_in(cx, |s, window, cx| s.open_project(project.into(), window, cx));
        fake.run(cx);
        close_row(4, &mut fake, cx);
        shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Close(_))), "{project}"));
        assert!(tabs(&fake, API).contains(&vec![id(4)]));
        press(cx, "escape");
    }
    close_row(4, &mut fake, cx);
    assert!(click_seen(cx, "Close"));
    fake.run(cx);
    assert!(!tabs(&fake, API).contains(&vec![id(4)]));
    assert!(!listed(&shell, cx).contains(&"> (writer)".to_owned()));
}

/// Only the list of its own workspace says that a conversation can go on, and this window may not
/// have asked for that yet.
#[gpui::test]
fn the_button_asks_the_service_first_about_a_workspace_that_is_not_open(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with_helpers(cx);
    later(3 * SECOND, &mut fake, cx);
    shell.update_in(cx, |s, window, cx| s.open_project(WEB.into(), window, cx));
    fake.run(cx);
    ended_with(3, &mut fake, 4, cx);
    fake.ended.last_mut().unwrap().continues = Some(weavr_types::Continues::Yes);
    shell.read_with(cx, |s, _| assert!(s.goes_on(&id(4)).is_none(), "not known here"));
    // Without an answer nothing is given up.
    let all = std::mem::take(&mut fake.layouts);
    close_row(4, &mut fake, cx);
    shell.read_with(cx, |s, _| assert!(s.overlay.is_none() && s.messages.iter().any(|m| m.failure)));
    assert!(listed(&shell, cx).contains(&"> (writer)".to_owned()));
    fake.layouts = all;
    close_row(4, &mut fake, cx);
    shell.read_with(cx, |s, _| assert!(matches!(s.overlay, Some(Overlay::Close(_)))));
    assert!(tabs(&fake, API).contains(&vec![id(4)]));
}
