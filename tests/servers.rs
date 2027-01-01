//! `session-21`: the servers in the list, and their page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_client::{Request, ServerSession, ServerView};
use weavr_types::Stage;

fn web() -> ServerView {
    let one = |id: &str, alias: &str, agent: Option<&str>, view: Option<String>| ServerSession {
        id: id.into(),
        alias: alias.into(),
        workspace: "/home/elif/mağaza".into(),
        agent: agent.map(str::to_owned),
        stage: agent.map(|_| Stage::Waiting),
        view,
    };
    let shown = session(1, "api", "x").id;
    ServerView {
        name: "web".into(),
        here: true,
        trouble: None,
        workspaces: vec!["/home/elif/mağaza".into()],
        sessions: vec![one("ses_a", "ödeme", Some("Codex"), None), one("ses_b", "günlük", None, Some(shown))],
    }
}

fn with(servers: Vec<ServerView>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| fake.servers = servers);
    cx.simulate_resize(size(px(1400.), px(1100.)));
    fake.show(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn sees(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn press(what: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    read_it(cx);
}

fn page(fake: &mut Fake, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Servers, window, cx));
    fake.run(cx);
    read_it(cx);
}

/// H-5: a terminal of a server opens here, and one that is open already is gone to.
#[gpui::test]
fn the_terminals_of_a_server_stand_in_the_list(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(vec![web()], cx);
    assert!(sees(cx, "server web") && sees(cx, "server terminal ödeme"));
    press("server terminal günlük", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ServerShow { .. })), 0);
    press("server terminal ödeme", &mut fake, cx);
    let asked = |r: &Request| matches!(r, Request::ServerShow { name, session: Some(id), cwd: Some(_), .. } if name == "web" && id == "ses_a");
    assert_eq!(fake.count(asked), 1);
    press("server web", &mut fake, cx);
    assert!(!sees(cx, "server terminal ödeme"), "folded");
}

/// H-4, H-6: what is wrong is said, in the list and on the page.
#[gpui::test]
fn why_a_server_is_not_there_is_said(cx: &mut TestAppContext) {
    let view = |code: &str| ServerView { name: code.into(), trouble: Some(format!("ssh_{code}")), ..Default::default() };
    let (mut fake, shell, cx) = with(vec![view("asks"), view("no_weavr"), view("away"), view("old_weavr")], cx);
    page(&mut fake, &shell, cx);
    for name in ["asks", "no_weavr", "away", "old_weavr"] {
        assert!(sees(cx, &format!("server page {name}")), "{name}");
    }
    assert!(sees(cx, "button Open shell"));
    press("button Try now", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ServerSet { on: true, .. })), 1);
    press("button Open shell", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::ServerShow { session: None, .. })), 1);
}

#[gpui::test]
fn a_server_is_added_by_its_name_for_ssh_and_taken_out(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(vec![], cx);
    page(&mut fake, &shell, cx);
    let write = |text: &str, cx: &mut VisualTestContext| {
        shell.update(cx, |s, cx| s.server_field().unwrap().update(cx, |field, cx| field.set(text, cx)));
        read_it(cx);
    };
    write("-oProxyCommand=calc", cx);
    press("button Add server", &mut fake, cx);
    assert!(fake.servers.is_empty());
    write(" elif@üretim ", cx);
    press("button Add server", &mut fake, cx);
    assert_eq!(fake.servers[0].name, "elif@üretim");
    press("button Take out", &mut fake, cx);
    assert_eq!(fake.servers.len(), 1, "first it asks");
    press("button Yes, take it out", &mut fake, cx);
    assert!(fake.servers.is_empty());
}

#[gpui::test]
fn a_new_terminal_is_started_there(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = with(vec![web()], cx);
    press("server new web", &mut fake, cx);
    press("choice /home/elif/mağaza", &mut fake, cx);
    press("button Codex", &mut fake, cx);
    let asked = |r: &Request| matches!(r, Request::ServerStart { tool: Some(tool), .. } if tool == "codex");
    assert_eq!(fake.count(asked), 1);
}
