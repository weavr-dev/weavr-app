//! The left column: every terminal once, under its project. The order never depends on what an
//! agent does, so a place can be learned; what is pressing is said by signs.
use std::collections::HashSet;
use std::path::PathBuf;

use crate::watch::Mark;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Project {
    /// What the core stores it under.
    pub key: String,
    pub name: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Terminal {
    pub id: String,
    pub name: String,
    /// Its project's key and folder.
    pub project: String,
    pub folder: PathBuf,
    /// What it is for, in its owner's words.
    pub about: Option<String>,
    pub started_ms: i64,
    pub agent: Option<String>,
    pub mark: Option<Mark>,
    pub since: Option<i64>,
    /// What its agent still runs, by name where that is known.
    pub children: Vec<Option<String>>,
    /// Teammates may reach it now.
    pub shared: bool,
    /// The number of its tab, from 0, in the open project.
    pub tab: Option<usize>,
}

/// One whose program has ended and whose last screen is still in a tab of the open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub id: String,
    pub name: String,
    pub project: String,
    pub tab: usize,
    pub started_ms: i64,
    /// It ended with the service, not by itself.
    pub left: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Project { project: Project, running: usize, folded: bool },
    Terminal(Terminal),
    Ended(Ended),
    Child { terminal: String, name: Option<String> },
}

impl Row {
    /// The same for the same thing, wherever its row is.
    pub fn id(&self) -> String {
        match self {
            Row::Project { project, .. } => format!("project {}", project.key),
            Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. }) => id.clone(),
            Row::Child { terminal, name } => format!("{terminal} {}", name.as_deref().unwrap_or_default()),
        }
    }
}

/// The rows from top to bottom. `terminals` are the running ones; one that ended keeps its place.
pub fn rows(projects: &[Project], terminals: &[Terminal], ended: &[Ended], folded: &HashSet<String>) -> Vec<Row> {
    let mut all = projects.to_vec();
    for t in terminals {
        if !all.iter().any(|p| p.key == t.project) {
            let name = t.folder.file_name().map_or_else(|| t.folder.display().to_string(), |n| n.to_string_lossy().into_owned());
            all.push(Project { key: t.project.clone(), name, folder: t.folder.clone() });
        }
    }
    let mut out = Vec::new();
    for project in all {
        let mut inside: Vec<&Terminal> = terminals.iter().filter(|t| t.project == project.key).collect();
        inside.sort_by_key(|t| order(t));
        let mut over: Vec<&Ended> = ended.iter().filter(|t| t.project == project.key).collect();
        over.sort_by_key(|t| (t.tab, t.started_ms, &t.id));
        let folded = folded.contains(&project.key);
        out.push(Row::Project { project, running: inside.len(), folded });
        if folded {
            over.clear();
        }
        let mut over = over.into_iter().peekable();
        for t in inside {
            while let Some(before) = over.next_if(|e| (e.tab, e.started_ms, &e.id) < order(t)) {
                out.push(Row::Ended(before.clone()));
            }
            if folded && t.mark != Some(Mark::Waiting) {
                continue;
            }
            out.push(Row::Terminal(t.clone()));
            if !folded {
                out.extend(t.children.iter().map(|name| Row::Child { terminal: t.id.clone(), name: name.clone() }));
            }
        }
        out.extend(over.cloned().map(Row::Ended));
    }
    out
}

fn order(t: &Terminal) -> (usize, i64, &String) {
    (t.tab.unwrap_or(usize::MAX), t.started_ms, &t.id)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub waiting: usize,
    pub working: usize,
    pub finished: usize,
}

pub fn counts(terminals: &[Terminal]) -> Counts {
    let count = |f: fn(Mark) -> bool| terminals.iter().filter(|t| t.mark.is_some_and(f)).count();
    Counts { waiting: count(|m| m == Mark::Waiting), working: count(Mark::works), finished: count(|m| m == Mark::Done) }
}

/// The terminals as the weave shows them: most pressing first, else as in the tree.
pub fn by_urgency(terminals: &[Terminal]) -> Vec<&Terminal> {
    let mut list: Vec<&Terminal> = terminals.iter().collect();
    list.sort_by_key(|t| match t.mark {
        Some(Mark::Waiting) => 0,
        Some(m) if m.works() => 1,
        Some(_) => 2,
        None => 3,
    });
    list
}
