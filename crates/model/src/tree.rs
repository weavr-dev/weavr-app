//! The left column: every terminal once, under its project. The order never depends on what an
//! agent does, so a place can be learned; what is pressing is said by signs.
use std::collections::HashSet;
use std::path::PathBuf;

use weavr_types::{Child, workspace_key};

use crate::team::Theirs;
use crate::watch::Mark;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Project {
    /// What the core stores it under.
    pub key: String,
    pub name: String,
    pub folder: PathBuf,
    /// Where its owner put it; `None`: nowhere yet, or it is only the folder of a terminal.
    pub place: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Terminal {
    pub id: String,
    pub name: String,
    /// The key and the folder of the project that lists it.
    pub project: String,
    pub folder: PathBuf,
    /// Where it runs, if that is another folder. A share follows this one.
    pub runs_in: Option<PathBuf>,
    /// The terminal from inside which it was started.
    pub starter: Option<String>,
    /// So many starters stand above it in the list.
    pub depth: usize,
    /// What it is for, in its owner's words.
    pub about: Option<String>,
    pub started_ms: i64,
    pub agent: Option<String>,
    /// What it is called after its agent, while nobody gave it a name.
    pub agent_name: Option<String>,
    pub mark: Option<Mark>,
    pub since: Option<i64>,
    /// What its agent still runs.
    pub children: Vec<Child>,
    /// Teammates may reach it now.
    pub shared: bool,
    /// The number of its tab, from 0, in the open project.
    pub tab: Option<usize>,
    /// The number of its tab in its own project, open or not: what the rows are ordered by.
    pub place: Option<usize>,
    /// The name of its project where it stands among the pinned ones and not below that project.
    pub pinned_from: Option<String>,
}

impl Terminal {
    /// `claude (cmd-3)`: with the name that commands and teammates use, where that is another one.
    pub fn full_name(&self) -> String {
        match &self.agent_name {
            Some(name) => format!("{name} ({})", self.name),
            None => self.name.clone(),
        }
    }

    /// The project whose share reaches it: that of the folder it runs in.
    pub fn shared_with(&self) -> String {
        self.runs_in.as_deref().map_or_else(|| self.project.clone(), workspace_key)
    }

    pub fn short_name(&self) -> &str {
        self.agent_name.as_deref().unwrap_or(&self.name)
    }
}

/// One whose program has ended and that still has a tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    pub id: String,
    pub name: String,
    pub project: String,
    /// These three as with one that runs.
    pub runs_in: Option<PathBuf>,
    pub starter: Option<String>,
    pub depth: usize,
    /// As with one that runs.
    pub tab: Option<usize>,
    pub place: Option<usize>,
    pub started_ms: i64,
    /// When it ended, as the service wrote it down; `None`: it does not say.
    pub ended_ms: Option<i64>,
    /// It ended with the service, not by itself.
    pub left: bool,
    /// With what code its program ended, if that is known.
    pub code: Option<i32>,
    pub pinned_from: Option<String>,
}

/// One piece of what an agent runs in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Background {
    /// Where that agent is, which one it is, and how far that terminal stands to the right.
    pub terminal: String,
    pub agent: Option<String>,
    pub depth: usize,
    pub child: Child,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// The heading over the pinned terminals.
    Pinned,
    Project {
        project: Project,
        running: usize,
        folded: bool,
    },
    Terminal(Terminal),
    Ended(Ended),
    Child(Background),
    /// The heading over what teammates share.
    TeamShares {
        count: usize,
        folded: bool,
    },
    Theirs(Theirs),
}

impl Row {
    /// How high it is drawn.
    pub fn height(&self) -> f32 {
        match self {
            Row::Pinned | Row::Project { .. } => 28.,
            Row::Terminal(terminal) if terminal.agent.is_none() => 28.,
            Row::Terminal(_) | Row::Ended(_) | Row::Theirs(_) => 42.,
            Row::Child(_) => 22.,
            Row::TeamShares { .. } => 30.,
        }
    }

    pub fn is_heading(&self) -> bool {
        matches!(self, Row::Pinned | Row::Project { .. })
    }

    /// The same for the same thing, wherever its row is.
    pub fn id(&self) -> String {
        match self {
            Row::Pinned => "pinned".to_owned(),
            Row::Project { project, .. } => format!("project {}", project.key),
            Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. }) => id.clone(),
            Row::TeamShares { .. } => "team shares".to_owned(),
            Row::Theirs(share) => format!("theirs {}", share.id),
            Row::Child(Background { terminal, child, .. }) => {
                format!("{terminal} {}", child.id.as_ref().or(child.name.as_ref()).map_or("", String::as_str))
            }
        }
    }
}

/// Puts them where every surface shows them: those with a place first, the others by name. Never
/// by time, so that opening one moves nothing.
pub fn sort(projects: &mut [Project]) {
    projects.sort_by_cached_key(|p| (p.place.unwrap_or(u32::MAX), p.name.to_lowercase(), p.folder.clone(), p.key.clone()));
}

/// With the folders in which only terminals are, in the order in which they are shown.
fn with_folders(projects: &[Project], terminals: &[Terminal]) -> Vec<Project> {
    let mut all = projects.to_vec();
    for t in terminals {
        if !all.iter().any(|p| p.key == t.project) {
            let name = t.folder.file_name().map_or_else(|| t.folder.display().to_string(), |n| n.to_string_lossy().into_owned());
            let name = if name.is_empty() { t.project.clone() } else { name };
            all.push(Project { key: t.project.clone(), name, folder: t.folder.clone(), place: None });
        }
    }
    sort(&mut all);
    all
}

/// The rows from top to bottom. `terminals` are the running ones; one that ended keeps its place.
/// `pinned` are ids, in their order; one that is nowhere takes no row.
pub fn rows(
    projects: &[Project],
    terminals: &[Terminal],
    ended: &[Ended],
    folded: &HashSet<String>,
    pinned: &[String],
) -> Vec<Row> {
    let projects = with_folders(projects, terminals);
    let mut out = pinned_rows(&projects, terminals, ended, pinned);
    for project in projects {
        let runs = terminals.iter().filter(|t| t.project == project.key);
        let running = runs.clone().count();
        let over = ended.iter().filter(|t| t.project == project.key).map(One::Ended);
        let inside = runs.map(One::Runs).chain(over).filter(|one| !pinned.contains(one.id())).collect();
        let folded = folded.contains(&project.key);
        out.push(Row::Project { project, running, folded });
        for (one, depth) in below_starters(inside) {
            match one {
                One::Runs(t) if folded => {
                    if t.mark == Some(Mark::Waiting) {
                        out.push(Row::Terminal(Terminal { depth: 0, ..t.clone() }));
                    }
                }
                One::Runs(t) => {
                    out.push(Row::Terminal(Terminal { depth, ..t.clone() }));
                    out.extend(children(t, depth));
                }
                One::Ended(t) if !folded => out.push(Row::Ended(Ended { depth, ..t.clone() })),
                One::Ended(_) => {}
            }
        }
    }
    out
}

/// One in the list, as far as its place there goes.
#[derive(Clone, Copy)]
enum One<'a> {
    Runs(&'a Terminal),
    Ended(&'a Ended),
}

impl<'a> One<'a> {
    fn id(self) -> &'a String {
        match self {
            One::Runs(t) => &t.id,
            One::Ended(t) => &t.id,
        }
    }

    fn order(self) -> (usize, i64, &'a String) {
        let (place, started_ms) = match self {
            One::Runs(t) => (t.place, t.started_ms),
            One::Ended(t) => (t.place, t.started_ms),
        };
        (place.unwrap_or(usize::MAX), started_ms, self.id())
    }

    /// Whether it stands below that one. What still runs does not stand below a starter that
    /// ended (`session-10` H-3); what ended with it or before it does.
    fn is_below(self, other: One) -> bool {
        let starter = match (self, other) {
            (One::Runs(_), One::Ended(_)) => None,
            (One::Runs(t), _) => t.starter.as_ref(),
            (One::Ended(t), _) => t.starter.as_ref(),
        };
        starter == Some(other.id())
    }
}

/// In their order, each helper behind its starter, with how many starters are above it.
fn below_starters(mut all: Vec<One>) -> Vec<(One, usize)> {
    all.sort_by_key(|one| one.order());
    let above: Vec<Option<usize>> = all.iter().map(|one| all.iter().position(|other| one.is_below(*other))).collect();
    // From the last to the first: the first one is taken from the stack next.
    let mut next: Vec<_> = (0..all.len()).rev().filter(|i| above[*i].is_none()).map(|i| (i, 0)).collect();
    let mut out = Vec::new();
    while let Some((i, depth)) = next.pop() {
        out.push((all[i], depth));
        next.extend((0..all.len()).rev().filter(|helper| above[*helper] == Some(i)).map(|helper| (helper, depth + 1)));
    }
    // Everyone has a row, also two that name each other.
    let left: Vec<_> = all.iter().filter(|one| out.iter().all(|(other, _): &(One, usize)| other.id() != one.id())).collect();
    out.extend(left.into_iter().map(|one| (*one, 0)));
    out
}

/// With their heading, if there is one of them.
fn pinned_rows(projects: &[Project], terminals: &[Terminal], ended: &[Ended], pinned: &[String]) -> Vec<Row> {
    let name_of = |key: &str| projects.iter().find(|p| p.key == key).map(|p| p.name.clone());
    let mut out = Vec::new();
    for id in pinned {
        if let Some(t) = terminals.iter().find(|t| t.id == *id) {
            out.push(Row::Terminal(Terminal { pinned_from: name_of(&t.project), ..t.clone() }));
            out.extend(children(t, 0));
        } else if let Some(t) = ended.iter().find(|t| t.id == *id) {
            out.push(Row::Ended(Ended { pinned_from: name_of(&t.project), ..t.clone() }));
        }
    }
    if !out.is_empty() {
        out.insert(0, Row::Pinned);
    }
    out
}

fn children(t: &Terminal, depth: usize) -> impl Iterator<Item = Row> {
    let row = move |child: &Child| Background { terminal: t.id.clone(), agent: t.agent.clone(), depth, child: child.clone() };
    t.children.iter().map(row).map(Row::Child)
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

/// The terminals as the weave shows them: `most` at most, from left to right as the list has them
/// from top to bottom. Where not all have room, the least pressing are left out.
pub fn bars<'a>(projects: &[Project], terminals: &'a [Terminal], pinned: &[String], most: usize) -> Vec<&'a Terminal> {
    let mut all: Vec<&Terminal> = pinned.iter().filter_map(|id| terminals.iter().find(|t| t.id == *id)).collect();
    for project in with_folders(projects, terminals) {
        let inside = terminals.iter().filter(|t| t.project == project.key && !pinned.contains(&t.id));
        let inside = below_starters(inside.map(One::Runs).collect()).into_iter();
        all.extend(inside.filter_map(|(one, _)| if let One::Runs(t) = one { Some(t) } else { None }));
    }
    let mut kept = all.clone();
    kept.sort_by_key(|t| calm(t));
    kept.truncate(most);
    all.retain(|t| kept.iter().any(|k| k.id == t.id));
    all
}

/// How little it presses.
fn calm(t: &Terminal) -> u8 {
    match t.mark {
        Some(Mark::Waiting) => 0,
        Some(m) if m.works() => 1,
        Some(_) => 2,
        None => 3,
    }
}

/// The most pressing first.
pub fn by_urgency(terminals: &[Terminal]) -> Vec<&Terminal> {
    let mut list: Vec<&Terminal> = terminals.iter().collect();
    list.sort_by_key(|t| calm(t));
    list
}
