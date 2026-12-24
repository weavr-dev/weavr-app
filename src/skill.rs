//! The skill that teaches agents to use Weavr. The `weavr` program beside the app has its text
//! and writes it (`adapter-12`); the app only asks what is there, and for it to be written.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;
use weavr_types::Provider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Missing,
    Current,
    /// Of another version of Weavr, and not changed since.
    Outdated,
    /// By a person, or something that this version does not know: it is left alone.
    #[serde(other)]
    Changed,
}

/// A file in which tools look for the skill.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Place {
    pub tools: Vec<String>,
    pub state: State,
}

impl Place {
    pub fn is_for(&self, tool: Provider) -> bool {
        self.tools.iter().any(|id| id == tool.id())
    }
}

/// The program that is asked; it answers what it wrote, or nothing if it could not be run.
pub trait Ask: Fn(&[&str]) -> Option<String> + Send + Sync {}
impl<F: Fn(&[&str]) -> Option<String> + Send + Sync> Ask for F {}

/// What is there now; `None` if nobody can say.
pub fn look(ask: &dyn Ask) -> Option<Vec<Place>> {
    serde_json::from_str(&ask(&["skill", "--json"])?).ok()
}

/// Has it written for every tool that is installed. A copy a person changed stays as it is.
pub fn install(ask: &dyn Ask) -> Option<Vec<Place>> {
    ask(&["skill", "install"]);
    look(ask)
}

/// The `weavr` program in the folder of this one, if there is one.
pub fn beside(app: &Path) -> Option<PathBuf> {
    let program = app.with_file_name(format!("weavr{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

/// Runs `program` without a window of its own. It takes a moment.
pub fn run(program: &Path, words: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(words).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    String::from_utf8(command.output().ok()?.stdout).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn it_understands_what_weavr_says_and_leaves_alone_what_it_does_not_know() {
        let said = r#"[{"path": "C:\\x\\SKILL.md", "tools": ["claude-code"], "state": "missing"},
            {"path": "y", "tools": ["codex", "opencode"], "state": "outdated"},
            {"path": "z", "tools": [], "state": "something_new"}]"#;
        let places = look(&|words: &[&str]| (words == ["skill", "--json"]).then(|| said.to_owned())).unwrap();
        assert!(places[0].is_for(Provider::ClaudeCode) && places[0].state == State::Missing);
        assert!(places[1].is_for(Provider::OpenCode) && places[1].state == State::Outdated);
        assert_eq!(places[2].state, State::Changed);
        for nothing in [None, Some(String::new()), Some("Weavr".to_owned())] {
            assert_eq!(look(&move |_: &[&str]| nothing.clone()), None);
        }
    }

    #[test]
    fn a_program_that_is_not_there_answers_nothing() {
        let folder = std::env::temp_dir().join(format!("weavr-skill-{}", std::process::id()));
        assert_eq!(beside(&folder.join("weavr-app")), None);
        assert_eq!(run(&folder.join("weavr"), &["skill"]), None);
    }
}
