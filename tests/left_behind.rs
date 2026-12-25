//! Terminals that ended in the projects that are not open: work of yesterday is not gone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use support::*;
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_app_model::tree::Row;
use weavr_client::{Request, SessionView};
use weavr_types::{SessionState, workspace_key};

fn left(n: u8, alias: &str, project: &str) -> SessionView {
    SessionView { state: SessionState::Lost, left: true, ..session(n, alias, project) }
}

fn rows(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| {
        let one = |row: Row| match row {
            Row::Project { project, .. } => project.name,
            Row::Terminal(t) => t.name,
            Row::Ended(t) => format!("({})", t.name),
            _ => String::new(),
        };
        s.tree_rows().into_iter().map(one).collect()
    })
}

/// The projects that were asked for, in this order; in brackets those that nobody looks at. Not
/// those in which something was to go on: `tests/going_on.rs`.
fn asked(fake: &Fake) -> Vec<String> {
    let one = |r: &Request| match r {
        Request::OpenWorkspace { go_on: Some(_), unseen: true, .. } => None,
        Request::OpenWorkspace { path, unseen, .. } => {
            let name = workspace_key(path).rsplit('/').next().unwrap().to_owned();
            Some(if *unseen { format!("({name})") } else { name })
        }
        _ => None,
    };
    fake.asked.iter().filter_map(one).collect()
}

/// The computer was started again: nothing runs, and shop-api is in front.
fn after_a_restart(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_after(cx, |fake| {
        fake.look.sessions.clear();
        fake.ended = vec![left(1, "api", API), left(2, "tests", API), left(3, "cart", WEB)];
    })
}

#[gpui::test]
fn they_are_under_every_project_from_the_start(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx);
    assert_eq!(rows(&shell, cx), ["shop-api", "(api)", "(tests)", "shop-web", "(cart)"]);
    assert_eq!(asked(&fake), ["(shop-web)", "shop-api"]);
    fake.look.sessions.push(session(9, "new", API));
    fake.show(cx);
    assert_eq!(asked(&fake).len(), 2, "once");
}

/// To a service that knows no look at a project, asking for one is using it: those used later are
/// asked for after it, so that their order stays.
#[gpui::test]
fn an_older_service_is_asked_in_the_order_in_which_they_were_used(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.look.contract = 8;
        fake.look.workspaces[0].sessions_running = 2;
        fake.look.workspaces[1].sessions_running = 1;
    });
    let cart = fake.look.sessions.pop().unwrap();
    fake.ended = vec![SessionView { state: SessionState::Exited, exit_code: Some(0), ..cart }];
    fake.look.workspaces[1].sessions_running = 0;
    fake.show(cx);
    assert_eq!(rows(&shell, cx), ["shop-api", "api", "tests", "shop-web", "(cart)"]);
    assert_eq!(asked(&fake), ["shop-api", "shop-web", "shop-api"]);
}

#[gpui::test]
fn the_command_list_goes_to_them(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx);
    shell.update_in(cx, |s, window, cx| s.open_palette(window, cx));
    cx.simulate_input("cart");
    press(cx, "enter");
    fake.run(cx);
    shell.read_with(cx, |s, _| {
        assert_eq!((s.current(), s.messages.len()), (Some(id(3)), 0));
        assert_eq!(s.open.as_ref().unwrap().layout.tabs.len(), 1, "in the tab it had");
    });
}

/// Its tab was closed in the terminal interface meanwhile.
#[gpui::test]
fn one_that_is_gone_by_now_gets_no_tab(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx);
    fake.layouts[1].1.close_tab(0);
    shell.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx));
    fake.run(cx);
    shell.read_with(cx, |s, _| {
        assert!(s.open.as_ref().unwrap().layout.tabs.is_empty());
        assert_eq!(s.messages[0].text, "This terminal has ended.");
    });
}

/// It ends while another project is in front: it stays where it was, and the order too.
#[gpui::test]
fn one_that_ends_elsewhere_stays_in_the_column(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.look.workspaces[0].sessions_running = 2;
        fake.look.workspaces[1].sessions_running = 1;
    });
    assert_eq!(asked(&fake), ["shop-api"], "where all runs there is nothing to ask");
    let cart = fake.look.sessions.pop().unwrap();
    fake.ended = vec![SessionView { state: SessionState::Exited, exit_code: Some(0), ..cart }];
    fake.look.workspaces[1].sessions_running = 0;
    fake.show(cx);
    assert_eq!(rows(&shell, cx), ["shop-api", "api", "tests", "shop-web", "(cart)"]);
    assert_eq!(asked(&fake)[1..], ["(shop-web)"]);
}

/// Going to one and back leaves nothing behind that is not there.
#[gpui::test]
fn closed_in_its_own_project_it_is_gone_everywhere(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = after_a_restart(cx);
    shell.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.run(Command::ClosePane, window, cx));
    fake.run(cx);
    shell.update_in(cx, |s, window, cx| s.open_project(API.into(), window, cx));
    fake.run(cx);
    assert_eq!(rows(&shell, cx), ["shop-api", "(api)", "(tests)", "shop-web"]);
    assert!(fake.layout(WEB).tabs.iter().flat_map(panes::terminals_in).next().is_none());
}

#[gpui::test]
fn what_the_two_buttons_do_is_said_below_them(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = at_work_after(cx, |fake| {
        fake.look.sessions.remove(0);
        let continues = Some(weavr_types::Continues::Yes);
        fake.ended = vec![SessionView { program: Some("claude".into()), continues, ..left(1, "api", API) }];
    });
    end(&fake, 1, weavr_app::link::End::Exited(None));
    fake.run(cx);
    let line = "words Continue goes on with the same conversation; Start again begins a new one.";
    assert!(cx.debug_bounds(line).is_some());
    end(&fake, 2, weavr_app::link::End::Exited(Some(0)));
}
