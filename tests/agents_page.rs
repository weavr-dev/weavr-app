//! `adapter-20`: the page of the agents, adding one, and what a new terminal starts then.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::{Place, Shell};
use weavr_app_model::settings::Settings;
use weavr_client::{AgentEntries, AgentEntry, EntryView, ReadCommand, Request};
use weavr_types::ChatMode;

const ALL: [ChatMode; 5] = [ChatMode::Ask, ChatMode::Edits, ChatMode::Plan, ChatMode::Auto, ChatMode::All];

fn view(tool: &str, name: &str, installed: bool) -> EntryView {
    let claude = tool == "claude-code";
    EntryView {
        entry: AgentEntry { id: tool.into(), tool: tool.into(), name: name.into(), ..AgentEntry::default() },
        own: false,
        installed,
        line: tool.into(),
        all: false,
        efforts: if claude { vec!["low".into(), "high".into()] } else { Vec::new() },
        modes: if claude { ALL.to_vec() } else { vec![ChatMode::All] },
        models: true,
        chats: claude,
        home_variable: claude.then(|| "CLAUDE_CONFIG_DIR".into()),
    }
}

fn entries() -> AgentEntries {
    let entries =
        vec![view("claude-code", "Claude Code", true), view("codex", "Codex", true), view("gemini", "Gemini CLI", false)];
    AgentEntries { entries, ..AgentEntries::default() }
}

fn page(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| fake.entries = Some(entries()));
    cx.simulate_resize(size(px(1500.), px(2000.)));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Agents, window, cx));
    fake.run(cx);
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

/// Writes into the field with this name.
fn write(shell: &Entity<Shell>, field: &str, text: &str, cx: &mut VisualTestContext) {
    shell.update_in(cx, |s, _, cx| s.write_in_agent_form(field, text, cx));
    cx.run_until_parked();
}

fn last_set(fake: &Fake) -> AgentEntry {
    let set = |r: &Request| match r {
        Request::AgentEntrySet { entry } => Some((**entry).clone()),
        _ => None,
    };
    fake.asked.iter().filter_map(set).next_back().expect("nothing was set")
}

/// E-1, E-4, E-5: every agent is there, and a row opens in its place.
#[gpui::test]
fn the_page_has_every_agent_and_a_row_opens(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = page(cx);
    assert!(sees(cx, "agent row claude-code") && sees(cx, "agent row codex") && !sees(cx, "agent away gemini"));
    press("button Show them", &mut fake, cx);
    press("agent site gemini", &mut fake, cx);
    assert!(cx.opened_url().unwrap().contains("gemini-cli"));

    press("agent open claude-code", &mut fake, cx);
    assert!(sees(cx, "choice high") && sees(cx, "choice Plan only"));
    press("choice high", &mut fake, cx);
    assert_eq!(last_set(&fake).effort.as_deref(), Some("high"));
    press("agent open codex", &mut fake, cx);
    assert!(!sees(cx, "choice high"), "only what a tool has");
    press("switch Codex", &mut fake, cx);
    assert!(last_set(&fake).off);
}

/// E-3: the version, and the tool's own command in a terminal.
#[gpui::test]
fn the_versions_stand_in_the_rows(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(cx);
    fake.versions = vec![weavr_client::ToolVersion {
        tool: "codex".into(),
        name: "Codex".into(),
        version: Some("0.180.0".into()),
        update: vec!["codex.exe".into(), "update".into()],
    }];
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Agents, window, cx));
    fake.run(cx);
    read_it(cx);
    assert!(sees(cx, "words 0.180.0") && !sees(cx, "agent update claude-code"));
    press("agent update codex", &mut fake, cx);
    let update = |r: &Request| matches!(r, Request::StartSession { args, .. } if args == &["update"]);
    assert_eq!(fake.count(update), 1);
}

/// E-10: asked about once more, for one and for all.
#[gpui::test]
fn full_access_is_given_only_after_a_yes(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = page(cx);
    let asked = |fake: &Fake| fake.count(|r| matches!(r, Request::AgentEntriesAll { .. } | Request::AgentEntrySet { .. }));
    press("choice Full access", &mut fake, cx);
    assert_eq!(asked(&fake), 0);
    press("button Cancel", &mut fake, cx);
    assert!(!sees(cx, "button Give full access") && asked(&fake) == 0);
    press("choice Full access", &mut fake, cx);
    press("button Give full access", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntriesAll { may: Some(ChatMode::All), .. })), 1);
    press("choice Plan only", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntriesAll { may: Some(ChatMode::Plan), .. })), 1);
}

/// E-13 to E-16: from a command of the shell, looked through and added, and then it is offered.
#[gpui::test]
fn a_second_account_is_added_from_a_command_and_started(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(cx);
    let found = ReadCommand {
        tool: Some("claude-code".into()),
        args: vec!["--add-dir".into(), r"C:\x y".into()],
        variables: [("CLAUDE_CONFIG_DIR".to_owned(), r"C:\ışık\.claude-demo".to_owned())].into(),
        keys: vec!["MY_KEY".into()],
        unread: vec![(3, "Set-Something".into())],
        ..ReadCommand::default()
    };
    fake.commands = vec![("claude-demo".into(), found)];
    press("button Add agent", &mut fake, cx);
    write(&shell, "command", "no-such", cx);
    press("button Read it", &mut fake, cx);
    write(&shell, "command", "claude-demo", cx);
    press("button Read it", &mut fake, cx);
    assert!(sees(cx, "words There is a key in it, which Weavr does not take over: MY_KEY"));
    assert!(sees(cx, "words Line 3 says more than Weavr can read, look at it yourself: Set-Something"));
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntrySet { .. })), 0, "nothing is added by reading");
    write(&shell, "name", "Claude demo", cx);
    press("button Add", &mut fake, cx);
    let new = last_set(&fake);
    assert_eq!((new.name.as_str(), new.tool.as_str()), ("Claude demo", "claude-code"));
    assert_eq!(new.args, ["--add-dir", r"C:\x y"]);
    assert_eq!(new.variables["CLAUDE_CONFIG_DIR"], r"C:\ışık\.claude-demo");
    assert!(sees(cx, "agent row own-3") && sees(cx, "words own account") && !sees(cx, "agent new"));

    let choices = shell.read_with(cx, |s, _| s.startable());
    let own = choices.into_iter().find(|choice| choice.id == "own-3").expect("it is not offered");
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.start(own, Place::Tab, window, cx);
    });
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::StartEntry { entry, .. } if entry == "own-3")), 1);

    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Agents, window, cx));
    fake.run(cx);
    read_it(cx);
    press("agent open own-3", &mut fake, cx);
    press("button Remove", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntryRemove { .. })), 0);
    assert!(sees(cx, "button Cancel"));
}

/// E-14: a folder of its own, without a command.
#[gpui::test]
fn a_second_account_gets_a_folder_of_its_own(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(cx);
    press("button Add agent", &mut fake, cx);
    press("button Add", &mut fake, cx);
    assert!(sees(cx, "words Give it a name of up to 40 letters."));
    write(&shell, "name", "İş hesabı", cx);
    write(&shell, "variables", "A=\"b", cx);
    press("switch A second account", &mut fake, cx);
    press("button Add", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntrySet { .. })), 0, "a quote is open");
    write(&shell, "variables", "", cx);
    press("button Add", &mut fake, cx);
    let folder = last_set(&fake).variables["CLAUDE_CONFIG_DIR"].clone();
    assert!(folder.contains(".claude-") && folder.ends_with("claude-is-hesabi"), "{folder}");
}

/// E-8: after the first answer, once.
#[gpui::test]
fn one_that_opens_as_a_chat_changes_after_its_first_answer(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(cx);
    press("agent open claude-code", &mut fake, cx);
    press("choice Chat", &mut fake, cx);
    assert!(last_set(&fake).opens_as_chat && shell.read_with(cx, |s, _| s.settings.chat_view));
    let choice = shell.read_with(cx, |s, _| s.startable()).into_iter().find(|choice| choice.id == "claude-code").unwrap();
    assert!(choice.by_entry);
    shell.update_in(cx, |s, window, cx| {
        s.close_overlay(window, cx);
        s.start(choice, Place::Tab, window, cx);
    });
    fake.run(cx);
    let waiting = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.agents.to_chat.len());
    assert_eq!(waiting(cx), 1);
    fake.show(cx);
    let chats = |fake: &Fake| fake.count(|r| matches!(r, Request::ChatOpen { .. }));
    assert_eq!((waiting(cx), chats(&fake)), (1, 0), "nothing was said yet");
    for (stage, asked) in [("idle", 0), ("working", 0), ("waiting", 0), ("idle", 1), ("working", 1), ("idle", 1)] {
        fake.stage(&[(180, stage)]);
        let agent = &mut fake.look.agents.as_mut().unwrap()[0];
        (agent.agent, agent.name) = ("claude-code".into(), "Claude Code".into());
        fake.show(cx);
        fake.run(cx);
        assert_eq!(chats(&fake), asked, "{stage}");
    }
    assert_eq!(waiting(cx), 0, "once: from then on its person decides");
}

/// A service from before has none of it, and the versions stay where they were.
#[gpui::test]
fn an_earlier_service_changes_nothing(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| {
        fake.entries = Some(entries());
        fake.look.contract = 36;
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Agents, window, cx));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::AgentEntries)), 0);
    assert!(!sees(cx, "button Add agent"));
}
