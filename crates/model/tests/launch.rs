#![allow(clippy::unwrap_used)]
use std::path::PathBuf;

use weavr_app_model::launch::{choices, tools};
use weavr_types::{Provider, tool_in};

#[test]
fn the_shell_is_first_and_only_installed_tools_are_offered() {
    let (offered, missing) = choices(|p| (p.id() == "opencode").then(|| PathBuf::from("opencode")));
    assert_eq!(offered.len(), 2);
    assert!(offered[0].is_shell());
    assert_eq!(offered[0].program, None);
    assert_eq!(offered[1].id, "opencode");
    assert_eq!(missing.len(), Provider::ALL.len() - 1);
}

/// Otherwise its conversation could never be taken up again.
#[test]
fn the_service_recognises_every_tool_that_is_started_here() {
    let (offered, _) = choices(|p| Some(PathBuf::from(format!("C:\\Tools of mine\\{}.cmd", p.program()))));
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
