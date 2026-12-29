//! What each terminal's agent is doing, over time: from one look a second to "it finished" and
//! "it needs you", each said once.
use std::collections::{HashMap, HashSet};

use weavr_types::{Child, Stage};

/// Looks in a row that must agree before a person is told: a screen being redrawn can look
/// idle for a moment.
pub const SURE: u8 = 2;

/// One look at an agent; `None` when its screen said nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// The terminal's id.
    pub id: String,
    /// The agent's name for people.
    pub agent: String,
    pub stage: Option<Stage>,
    /// Its work in the background; `None` when the screen did not tell.
    pub background: Option<Vec<Child>>,
}

/// What is shown beside a terminal, the least pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    /// Its turn is over, but something it started still runs.
    Background,
    Working,
    Tool,
    Thinking,
    /// Finished, and nobody has looked yet.
    Done,
    Waiting,
}

impl Mark {
    pub fn works(self) -> bool {
        matches!(self, Mark::Background | Mark::Working | Mark::Tool | Mark::Thinking)
    }

    /// Its words in the catalog.
    pub fn text(self) -> &'static str {
        match self {
            Mark::Background => "stage.background",
            Mark::Working => "stage.working",
            Mark::Tool => "stage.tool",
            Mark::Thinking => "stage.thinking",
            Mark::Done => "stage.done",
            Mark::Waiting => "stage.waiting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Finished,
    NeedsYou,
}

struct Seen {
    agent: String,
    children: Vec<Child>,
    mark: Option<Mark>,
    /// When the mark became what it is, if that was seen. Thinking, tools and writing count as
    /// one: how long it has been working.
    since: Option<i64>,
    /// It worked since the last news, so becoming idle means it finished.
    worked: bool,
    /// Looks in a row with the same quiet stage.
    same: u8,
    last: (Stage, bool),
}

impl Seen {
    fn set(&mut self, now: i64, mark: Option<Mark>) {
        let kind = |m: Option<Mark>| m.map(|m| if m.works() { Mark::Working } else { m });
        if kind(self.mark) != kind(mark) {
            self.since = Some(now);
        }
        self.mark = mark;
    }

    fn next(&mut self, now: i64, stage: Stage) -> Option<News> {
        let look = (stage, !self.children.is_empty());
        self.same = if look == self.last { self.same.saturating_add(1) } else { 1 };
        self.last = look;
        match stage {
            Stage::Thinking => self.set(now, Some(Mark::Thinking)),
            Stage::Tool => self.set(now, Some(Mark::Tool)),
            Stage::Working => self.set(now, Some(Mark::Working)),
            Stage::Waiting | Stage::Idle if self.same != SURE => return None,
            Stage::Waiting => {
                self.set(now, Some(Mark::Waiting));
                self.worked = false;
                return Some(News::NeedsYou);
            }
            Stage::Idle if look.1 => self.set(now, Some(Mark::Background)),
            Stage::Idle => {
                let finished = std::mem::take(&mut self.worked);
                self.set(now, finished.then_some(Mark::Done));
                return finished.then_some(News::Finished);
            }
        }
        self.worked = true;
        None
    }

    /// The first look is how things already were: no news, and no time.
    fn first(sample: Sample, stage: Stage) -> Seen {
        let children = sample.background.unwrap_or_default();
        let busy = !children.is_empty();
        let mark = match stage {
            Stage::Thinking => Some(Mark::Thinking),
            Stage::Tool => Some(Mark::Tool),
            Stage::Working => Some(Mark::Working),
            Stage::Waiting => Some(Mark::Waiting),
            Stage::Idle => busy.then_some(Mark::Background),
        };
        let worked = mark.is_some_and(Mark::works);
        Seen { agent: sample.agent, children, mark, since: None, worked, same: SURE, last: (stage, busy) }
    }
}

#[derive(Default)]
pub struct Watch {
    seen: HashMap<String, Seen>,
    /// Remembered from the last window, until the agent is seen again.
    before: HashSet<String>,
}

impl Watch {
    /// Takes the latest look at all agents; returns what a person should hear about.
    pub fn observe(&mut self, now: i64, samples: Vec<Sample>) -> Vec<(String, News)> {
        self.seen.retain(|id, _| samples.iter().any(|s| s.id == *id));
        let mut news = Vec::new();
        for sample in samples {
            let Some(stage) = sample.stage else { continue };
            let Some(seen) = self.seen.get_mut(&sample.id) else {
                let id = sample.id.clone();
                let mut first = Seen::first(sample, stage);
                // It finished while no window was there, or just before.
                if self.before.remove(&id) && first.mark.is_none() {
                    first.mark = Some(Mark::Done);
                }
                self.seen.insert(id, first);
                continue;
            };
            // Untold, as while a menu covers the screen, it is as it was.
            if let Some(children) = sample.background {
                seen.children = children;
            }
            if let Some(told) = seen.next(now, stage) {
                news.push((sample.id, told));
            }
        }
        news
    }

    /// With what `unseen` said when the window was closed.
    pub fn remembering(unseen: Vec<String>) -> Watch {
        Watch { before: unseen.into_iter().collect(), ..Watch::default() }
    }

    /// Terminals whose agent finished and nobody looked, or is at work and may finish while no
    /// window is there.
    pub fn unseen(&self) -> Vec<String> {
        let open = |s: &Seen| s.mark.is_some_and(|mark| mark == Mark::Done || mark.works());
        let seen = self.seen.iter().filter(|(_, s)| open(s)).map(|(id, _)| id);
        let mut all: Vec<String> = seen.chain(&self.before).cloned().collect();
        all.sort();
        all
    }

    /// Those that finished and nobody looked.
    pub fn done(&self) -> HashSet<String> {
        self.seen.iter().filter(|(_, s)| s.mark == Some(Mark::Done)).map(|(id, _)| id.clone()).collect()
    }

    /// Of terminals that do not run any more nothing is remembered.
    pub fn only(&mut self, runs: impl Fn(&str) -> bool) {
        self.before.retain(|id| runs(id));
    }

    pub fn mark(&self, id: &str) -> Option<Mark> {
        self.seen.get(id)?.mark
    }

    /// When its mark became what it is; `None` if the change was not seen.
    pub fn since(&self, id: &str) -> Option<i64> {
        self.seen.get(id)?.since
    }

    /// The agent in the terminal.
    pub fn agent(&self, id: &str) -> Option<&str> {
        self.seen.get(id).map(|s| s.agent.as_str())
    }

    pub fn children(&self, id: &str) -> &[Child] {
        self.seen.get(id).map_or(&[], |s| &s.children)
    }

    /// A person sees the terminal: "finished" has been noticed. `true` if that was news.
    pub fn looked_at(&mut self, id: &str) -> bool {
        let done = self.seen.get_mut(id).filter(|seen| seen.mark == Some(Mark::Done));
        done.map(|seen| seen.mark = None).is_some()
    }
}
