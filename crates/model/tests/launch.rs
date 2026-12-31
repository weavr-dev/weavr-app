#![allow(clippy::unwrap_used)]
use std::collections::BTreeMap;
use std::path::PathBuf;

use weavr_app_model::launch::{Choice, choices, renewed, tools};
use weavr_client::OtherTool;
use weavr_types::{Provider, tool_in};

fn others(names: &[(&str, &str)]) -> Vec<OtherTool> {
    let one = |(id, name): &(&str, &str)| OtherTool { id: (*id).into(), name: (*name).into(), program: (*id).into() };
    names.iter().map(one).collect()
}

fn often(counts: &[(&str, u32)]) -> BTreeMap<String, u32> {
    counts.iter().map(|(id, n)| ((*id).to_owned(), *n)).collect()
}

fn ids(choices: &[Choice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.id.as_str()).collect()
}

/// `adapter-15`, AC-1, AC-2.
#[test]
fn only_what_is_installed_is_offered_and_the_service_starts_the_others() {
    let here = |p: Provider| (p.id() == "opencode").then(|| PathBuf::from("opencode"));
    let offered = choices(here, &others(&[("copilot", "GitHub Copilot")]), &often(&[]));
    assert_eq!(ids(&offered), ["shell", "opencode", "copilot"]);
    assert!(offered[0].is_shell() && offered[0].program.is_none() && !offered[0].by_service);
    assert!(!offered[1].by_service && offered[1].program.is_some());
    assert!(offered[2].by_service && offered[2].program.is_none());
    assert_eq!(offered[2].label.as_deref(), Some("GitHub Copilot"));
    assert_eq!(ids(&choices(|_| None, &[], &often(&[]))), ["shell"]);
}

/// `adapter-15`, AC-11.
#[test]
fn what_was_started_most_often_stands_first() {
    let all = |p: Provider| Some(PathBuf::from(p.program()));
    let more = others(&[("copilot", "GitHub Copilot"), ("qwen", "Qwen Code")]);
    let before = ["shell", "claude-code", "antigravity", "opencode", "codex", "copilot", "qwen"];
    assert_eq!(ids(&choices(all, &more, &often(&[]))), before);
    // One that is gone is not offered however often it was used; equals keep the usual order.
    let counts = often(&[("copilot", 7), ("opencode", 2), ("codex", 2), ("shell", 1), ("gone", 90)]);
    let after = ["copilot", "opencode", "codex", "shell", "claude-code", "antigravity", "qwen"];
    assert_eq!(ids(&choices(all, &more, &counts)), after);
}

/// `adapter-15`, AC-3.
#[test]
fn a_late_answer_moves_no_row_that_is_seen() {
    let here = |p: Provider| (p.id() == "claude-code").then(|| PathBuf::from("claude"));
    let counts = often(&[("copilot", 7), ("claude-code", 2)]);
    let seen = choices(here, &others(&[("qwen", "Qwen Code")]), &counts);
    assert_eq!(ids(&seen), ["claude-code", "shell", "qwen"]);
    let now = choices(here, &others(&[("copilot", "GitHub Copilot")]), &counts);
    assert_eq!(ids(&renewed(&seen, now)), ["claude-code", "shell", "copilot"]);
}

/// A file of the person's own names it; the row stays one row and reads as it is written.
#[test]
fn the_name_of_another_tool_has_no_signs_that_change_the_row() {
    let offered = choices(|_| None, &others(&[("own", "Pla\u{202e}n\u{7}ner")]), &often(&[]));
    assert_eq!(offered[1].label.as_deref(), Some("Planner"));
}

/// Otherwise its conversation could never be taken up again.
#[test]
fn the_service_recognises_every_tool_that_is_started_here() {
    let file = |p: Provider| Some(PathBuf::from(format!("C:\\Tools of mine\\{}.cmd", p.program())));
    let offered = choices(file, &[], &often(&[]));
    for (tool, provider) in offered[1..].iter().zip(Provider::ALL) {
        assert_eq!(tool_in(tool.program.as_deref(), &tool.args).unwrap().0, provider);
    }
}

/// What a mod can start is on this computer, and the service knows how to give it a task.
#[test]
fn a_mod_is_offered_what_is_installed_and_what_the_service_starts() {
    let here = |p: Provider| (p.id() != "codex").then(|| PathBuf::from(p.program()));
    let starting = ["opencode", "codex", "claude-code", "qwen"].map(str::to_owned);
    let offered = tools(here, &starting);
    let ids: Vec<&str> = offered.iter().map(|tool| tool.id.as_str()).collect();
    assert_eq!(ids, ["claude-code", "opencode"]);
    assert_eq!((offered[1].name.as_str(), offered[1].program.as_str()), ("OpenCode", "opencode"));
    // An older service says nothing about it.
    assert!(tools(here, &[]).is_empty());
}
