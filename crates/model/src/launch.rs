//! What a new terminal can start: a shell, or an installed agent.
use std::path::{Path, PathBuf};

use weavr_types::{Provider, below_a_shell};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Kept to offer the same one next time.
    pub id: String,
    /// The tool's own name; `None` for the shell, whose name is in the catalog.
    pub label: Option<&'static str>,
    pub program: Option<String>,
    pub args: Vec<String>,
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
    Choice { id: provider.id().to_owned(), label: Some(provider.name()), program: Some(program), args, name: Some(name) }
}

/// What can be started, the shell first, and the names of the tools that are not installed;
/// `find` knows the file of one that is. The order is always the same, so that the numbers can
/// be learned.
pub fn choices(find: impl Fn(Provider) -> Option<PathBuf>) -> (Vec<Choice>, Vec<&'static str>) {
    let shell = Choice { id: "shell".into(), label: None, program: None, args: Vec::new(), name: None };
    let (mut offered, mut missing) = (vec![shell], Vec::new());
    for provider in Provider::ALL {
        match find(provider) {
            Some(file) => offered.push(tool(provider, &file)),
            None => missing.push(provider.name()),
        }
    }
    (offered, missing)
}
