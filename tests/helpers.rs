//! What an agent starts is listed below it, in its workspace, and shared like its own folder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::time::Duration;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::share::What;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};
use weavr_types::{Child, Kind, SessionState};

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
    let command = |name: &str| Child::new(Kind::Shell, Some(name.into()));
    let waits = Child { waits_for: Some(id(4)), ..command("Wait for the writer") };
    fake.stage(&[(1, "idle")]);
    fake.look.agents.as_mut().unwrap()[0].background = Some(vec![waits, command("cargo test")]);
    fake.show(cx);
    let of_api = |rows: Vec<String>| rows[1..5].to_vec();
    let test = format!("{} $ cargo test", id(1));
    assert_eq!(of_api(listed(&shell, cx)), ["api", &test, "> writer", "> checker"]);

    // Nothing else says what it waits for once the helper is not in the list.
    fake.look.sessions.retain(|s| s.id != id(4));
    fake.show(cx);
    let wait = format!("{} $ Wait for the writer", id(1));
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
    let one = fake.look.sessions.iter_mut().find(|s| s.id == id(n)).unwrap();
    (one.state, one.exit_code) = (SessionState::Exited, Some(0));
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
        cx.debug_bounds("cut ended").unwrap().left()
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
