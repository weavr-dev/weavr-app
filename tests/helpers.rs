//! What an agent starts is listed below it, in its workspace, and shared like its own folder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use support::*;
use weavr_app::ui::overlay::Overlay;
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::share::What;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};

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
