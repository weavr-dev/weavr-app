//! What a new terminal can start: a shell, or an installed agent.
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use weavr_client::{EntryView, OtherTool};
use weavr_types::{Provider, below_a_shell};

use crate::text::printable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Kept to offer the same one next time.
    pub id: String,
    /// The tool's own name; `None` for the shell, whose name is in the catalog.
    pub label: Option<String>,
    pub program: Option<String>,
    pub args: Vec<String>,
    /// The service knows how it is started, and this app only its name (`adapter-15`).
    pub by_service: bool,
    /// Started as its person set it on the page of the agents (`adapter-20`).
    pub by_entry: bool,
    /// The stable name of its tool; empty for the shell.
    pub tool: String,
    /// What the terminal is called at first.
    pub name: Option<String>,
}

impl Choice {
    pub fn is_shell(&self) -> bool {
        self.label.is_none()
    }
}

/// Below a shell, which is left when the tool ends. The service knows a tool that was started in
/// this way, and can tell later whether its conversation goes on.
fn tool(provider: Provider, found: &Path) -> Choice {
    let shell = std::env::var("SHELL").ok();
    let (program, args) = below_a_shell(provider, cfg!(windows), found, shell.as_deref());
    let name = provider.program().to_owned();
    let label = Some(provider.name().to_owned());
    let id = provider.id().to_owned();
    Choice { tool: id.clone(), id, label, program: Some(program), args, by_service: false, by_entry: false, name: Some(name) }
}

fn other(tool: &OtherTool) -> Choice {
    // The person's own file may have named it: one row, as it is written.
    let on_one_row = |text: &str| printable(text).split_whitespace().collect::<Vec<_>>().join(" ");
    let (label, name) = (Some(on_one_row(&tool.name)), Some(on_one_row(&tool.program)));
    let id = tool.id.clone();
    Choice { tool: id.clone(), id, label, program: None, args: Vec::new(), by_service: true, by_entry: false, name }
}

/// The person's own shell.
pub fn shell() -> Choice {
    Choice {
        id: "shell".into(),
        label: None,
        program: None,
        args: Vec::new(),
        by_service: false,
        by_entry: false,
        tool: String::new(),
        name: None,
    }
}

/// One that is started as its person set it.
pub fn of_entry(view: &EntryView) -> Choice {
    let one = &view.entry;
    Choice {
        id: one.id.clone(),
        label: Some(one.name.clone()),
        program: None,
        args: Vec::new(),
        by_service: true,
        by_entry: true,
        tool: one.tool.clone(),
        name: Some(one.name.clone()),
    }
}

/// An agent that a mod can start (`mods-3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    /// The tool's own name, and that of its program.
    pub name: String,
    pub program: String,
}

/// Those that a new terminal offers and that the service starts with a task. `starting`: what it
/// says about that.
pub fn tools(find: impl Fn(Provider) -> Option<PathBuf>, starting: &[String]) -> Vec<Tool> {
    let there = Provider::ALL.into_iter().filter(|provider| starting.iter().any(|id| id == provider.id()));
    let one = |p: Provider| Tool { id: p.id().to_owned(), name: p.name().to_owned(), program: p.program().to_owned() };
    there.filter(|provider| find(*provider).is_some()).map(one).collect()
}

/// What can be started: the shell, the installed tools, of which `find` knows the file, and the
/// `others` that the service found. What was started most often stands first; else the order is
/// always the same.
pub fn choices(find: impl Fn(Provider) -> Option<PathBuf>, others: &[OtherTool], started: &BTreeMap<String, u32>) -> Vec<Choice> {
    let shell = shell();
    let adapted = Provider::ALL.into_iter().filter_map(|provider| Some(tool(provider, &find(provider)?)));
    let mut all: Vec<_> = std::iter::once(shell).chain(adapted).chain(others.iter().map(other)).collect();
    all.sort_by_key(|choice| Reverse(started.get(&choice.id).copied().unwrap_or(0)));
    all
}

/// `now` for a list that somebody looks at: what is `shown` keeps its place, so that no row moves
/// under a click or a number, and what is new comes below.
pub fn renewed(shown: &[Choice], now: Vec<Choice>) -> Vec<Choice> {
    let mut now = now;
    now.sort_by_key(|new| shown.iter().position(|old| old.id == new.id).unwrap_or(shown.len()));
    now
}
