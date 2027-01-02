//! What the page of the agents writes and reads, and what a new terminal offers by it (`adapter-20`).
#![allow(clippy::unwrap_used)]
use std::collections::BTreeMap;

use weavr_app_model::entries::{is_set, line, of_variables, offered, second_folder, variables, words};
use weavr_app_model::launch::{Choice, of_entry, shell};
use weavr_client::{AgentEntries, AgentEntry, EntryView};
use weavr_types::ChatMode;

fn view(id: &str, tool: &str, name: &str) -> EntryView {
    EntryView {
        entry: AgentEntry { id: id.into(), tool: tool.into(), name: name.into(), ..AgentEntry::default() },
        own: id != tool,
        installed: true,
        line: String::new(),
        all: false,
        efforts: Vec::new(),
        modes: vec![ChatMode::Plan, ChatMode::All],
        models: true,
        chats: true,
        home_variable: None,
    }
}

#[test]
fn a_line_is_taken_apart_and_put_together() {
    let text = r#"--model opus "--add-dir=C:\x y\" '' 'a "b"'"#;
    let all = words(text).unwrap();
    assert_eq!(all, ["--model", "opus", r"--add-dir=C:\x y\", "", r#"a "b""#]);
    assert_eq!(words(&line(all.clone())).unwrap(), all);
    assert_eq!(words("a \"b"), None);
    let set = variables(r#"CLAUDE_CONFIG_DIR="C:\Users\Işık Ö\.claude" LANG=tr"#).unwrap();
    assert_eq!(set["CLAUDE_CONFIG_DIR"], r"C:\Users\Işık Ö\.claude");
    assert_eq!(variables(&of_variables(&set)).unwrap(), set);
    assert_eq!((variables("x"), variables("=x")), (None, None));
    assert_eq!(variables(" ").unwrap(), BTreeMap::new());
}

#[test]
fn a_second_account_has_a_folder_beside_the_first() {
    assert_eq!(second_folder(r"C:\Users\deniz", "claude-code", " Claude demo "), r"C:\Users\deniz\.claude-demo");
    assert_eq!(second_folder("/home/deniz/", "claude-code", "İş: ışık"), "/home/deniz/.claude-is-isik");
}

/// E-2, E-13, and D-2: without anything set each starts as before.
#[test]
fn a_new_terminal_offers_what_the_page_says() {
    let tool = |id: &str| Choice { id: id.into(), tool: id.into(), label: Some(id.into()), ..shell() };
    let list = || vec![shell(), tool("claude-code"), tool("codex"), tool("opencode")];
    let mut kept = AgentEntries {
        entries: vec![
            view("claude-code", "claude-code", "Claude Code"),
            view("codex", "codex", "Codex"),
            view("opencode", "opencode", "OpenCode"),
        ],
        ..AgentEntries::default()
    };
    assert_eq!(offered(list(), &kept), list());
    let own = view("one", "claude-code", "Claude demo");
    kept.entries.insert(1, own.clone());
    kept.entries[2].entry.off = true;
    kept.entries[3].entry.model = Some("x/y".into());
    let now = offered(list(), &kept);
    let ids: Vec<&str> = now.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, ["shell", "claude-code", "one", "opencode"]);
    assert_eq!(now[2], of_entry(&own));
    assert!(now[3].by_entry && !now[1].by_entry);
    // What holds for all counts where the tool has it.
    kept.may = Some(ChatMode::Plan);
    assert!(offered(list(), &kept)[1].by_entry);
    assert!(!is_set(&kept.entries[0], Some(ChatMode::Edits)));
}
