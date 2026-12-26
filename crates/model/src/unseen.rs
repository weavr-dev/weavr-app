//! What a mod does without its owner having seen it first (`mods-3`): what has to be known before a
//! line goes into a terminal or an agent is started, how often that may be, and what was done.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use weavr_types::Stage;

pub const HOUR: i64 = 3_600_000;
/// So many terminals that mods started may be open, from all mods together: each of them is an
/// agent whose work nobody has read.
pub const OPEN_AT_ONCE: usize = 3;
/// The list has so many of each mod, and of each text so many signs.
pub const KEPT: usize = 100;
pub const TOLD: usize = 200;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A line for an agent that is there.
    #[default]
    Line,
    /// A new agent.
    Start,
}

impl Kind {
    /// So many go unseen in an hour, from all mods together. No mod can read or change it.
    pub const fn an_hour(self) -> usize {
        match self {
            Kind::Line => 20,
            Kind::Start => 6,
        }
    }
}

/// What the service says about a terminal. `None`: it does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The teammates it is shared live with, whether they are there or not.
    pub live: Option<Vec<String>>,
    /// A question of a teammate was accepted and is not answered yet.
    pub asked: Option<bool>,
    /// What its agent does.
    pub stage: Option<Stage>,
}

impl Facts {
    /// Of a terminal that is not there yet: only who could reach it.
    pub fn of_a_start(who: Option<Vec<String>>) -> Facts {
        Facts { live: who, asked: Some(false), stage: Some(Stage::Idle) }
    }
}

/// What the owner of a mod said to one line or start of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// Nothing: lines of this mod go without being shown.
    Unseen,
    /// It is shown to them, and they have not decided.
    Shown,
    /// Yes, and who saw the terminal then, as in [`Facts`].
    Yes(Option<Vec<String>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Its owner has to see it.
    Show,
    Wait,
    Go,
}

/// What becomes of a line or a start now. `allowed`: this mod may do that without its owner seeing it. What
/// nobody can tell counts as the case in which it does not go (3.3, D-5).
pub fn next(word: &Word, allowed: bool, facts: &Facts) -> Next {
    let is_known = match (word, &facts.live) {
        (Word::Shown, _) => false,
        (Word::Unseen, live) => allowed && live.as_ref().is_some_and(Vec::is_empty),
        (Word::Yes(knew), None) => knew.is_none(),
        (Word::Yes(knew), Some(live)) => live.iter().all(|login| knew.iter().flatten().any(|known| known == login)),
    };
    if !is_known {
        return Next::Show;
    }
    // A yes would not help: the line would run into the question, or be taken for the answer.
    let is_free = facts.asked == Some(false) && facts.stage == Some(Stage::Idle);
    if is_free { Next::Go } else { Next::Wait }
}

/// A line that a mod gave to an agent, or an agent that it started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deed {
    /// The id of the mod.
    pub of: String,
    #[serde(default)]
    pub kind: Kind,
    pub at_ms: i64,
    /// The id of the terminal, and what it was called. An agent that is only about to start has a
    /// mark in place of the id, for the record is written before.
    pub terminal: String,
    pub name: String,
    pub text: String,
    /// Its owner saw it first.
    pub seen: bool,
}

/// A terminal that a mod started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Started {
    id: String,
    /// An agent was seen in it.
    #[serde(default)]
    agent: bool,
}

/// What is in a terminal now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum There {
    Agent,
    /// It runs, and no agent is seen in it.
    Nobody,
    Ended,
}

/// What mods did, as it is kept on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deeds {
    /// The oldest first.
    done: Vec<Deed>,
    /// When a line went unseen in the last hour. It stays when the list is cleared.
    unseen: Vec<i64>,
    /// The same for agents that were started unseen.
    starts: Vec<i64>,
    /// The terminals that mods started, the oldest first. It stays, too.
    started: Vec<Started>,
}

impl Deeds {
    /// From its file. Nobody knows how many went if that cannot be read: as many as may.
    pub fn read(text: &str, now_ms: i64) -> Deeds {
        serde_json::from_str(text).unwrap_or_else(|_| Deeds::untold(now_ms))
    }

    pub fn untold(now_ms: i64) -> Deeds {
        let full = |kind: Kind| vec![now_ms; kind.an_hour()];
        Deeds { unseen: full(Kind::Line), starts: full(Kind::Start), ..Deeds::default() }
    }

    fn times(&mut self, kind: Kind) -> &mut Vec<i64> {
        match kind {
            Kind::Line => &mut self.unseen,
            Kind::Start => &mut self.starts,
        }
    }

    /// Whether as many went unseen in the last hour as may.
    pub fn are_enough(&self, kind: Kind, now_ms: i64) -> bool {
        let times = match kind {
            Kind::Line => &self.unseen,
            Kind::Start => &self.starts,
        };
        times.iter().filter(|at| **at > now_ms - HOUR).count() >= kind.an_hour()
    }

    pub fn note(&mut self, deed: Deed) {
        if !deed.seen {
            let times = self.times(deed.kind);
            times.retain(|at| *at > deed.at_ms - HOUR);
            times.push(deed.at_ms);
        }
        self.done.push(Deed { text: deed.text.chars().take(TOLD).collect(), ..deed });
        let mut many = BTreeMap::new();
        let mut keeps: Vec<bool> = (self.done.iter().rev())
            .map(|deed| {
                let so_far = many.entry(deed.of.clone()).or_insert(0);
                *so_far += 1;
                *so_far <= KEPT
            })
            .collect();
        self.done.retain(|_| keeps.pop().unwrap_or(true));
    }

    /// What this mod did, the newest first.
    pub fn of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Deed> {
        self.done.iter().rev().filter(move |deed| deed.of == id)
    }

    /// Takes the list of a mod away, and not what was counted.
    pub fn clear(&mut self, id: &str) {
        self.done.retain(|deed| deed.of != id);
    }

    /// The agent that was noted with this mark runs in this terminal.
    pub fn did_start(&mut self, mark: &str, id: &str, name: &str) {
        self.rename(mark, id);
        self.done.iter_mut().filter(|deed| deed.terminal == id).for_each(|deed| name.clone_into(&mut deed.name));
        self.started.push(Started { id: id.to_owned(), agent: false });
    }

    /// Nothing was started: it is as if it had not been noted.
    pub fn did_not_start(&mut self, mark: &str) {
        let Some(at) = self.done.iter().rposition(|deed| deed.terminal == mark) else { return };
        let deed = self.done.remove(at);
        if !deed.seen
            && let Some(at) = self.starts.iter().rposition(|time| *time == deed.at_ms)
        {
            self.starts.remove(at);
        }
    }

    fn rename(&mut self, old: &str, new: &str) -> bool {
        let ids = self.done.iter_mut().map(|deed| &mut deed.terminal).chain(self.started.iter_mut().map(|one| &mut one.id));
        let mut any = false;
        for id in ids.filter(|id| id.as_str() == old) {
            (any, *id) = (true, new.to_owned());
        }
        any
    }

    /// A terminal goes on under a new id after a restart, and is still the same one.
    pub fn goes_on(&mut self, old: &str, new: &str) -> bool {
        self.rename(old, new)
    }

    pub fn has_started(&self, id: &str) -> bool {
        self.started.iter().any(|one| one.id == id)
    }

    /// Notes where an agent is seen by now. `true` if that is new and has to be written down.
    pub fn look(&mut self, there: impl Fn(&str) -> There) -> bool {
        let mut any = false;
        for one in self.started.iter_mut().filter(|one| !one.agent && there(&one.id) == There::Agent) {
            (any, one.agent) = (true, true);
        }
        // What ended long ago goes, and never one that is open.
        while self.started.len() > KEPT {
            let Some(at) = self.started.iter().position(|one| there(&one.id) == There::Ended) else { break };
            self.started.remove(at);
        }
        any
    }

    /// Those that mods started and that are open: from the start until the terminal ends, or until
    /// its agent was seen and is gone.
    pub fn open<'a>(&'a self, there: impl Fn(&str) -> There + 'a) -> impl Iterator<Item = &'a str> {
        let is_open = move |one: &&Started| match there(&one.id) {
            There::Agent => true,
            There::Nobody => !one.agent,
            There::Ended => false,
        };
        self.started.iter().filter(is_open).map(|one| one.id.as_str())
    }
}
