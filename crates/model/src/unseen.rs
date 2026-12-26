//! What a mod does without its owner having seen it first (`mods-3`): what has to be known about a
//! terminal before a line goes into it, how many may go, and what was done.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use weavr_types::Stage;

pub const HOUR: i64 = 3_600_000;
/// So many lines go unseen in an hour, from all mods together. No mod can read or change it.
pub const LINES_AN_HOUR: usize = 20;
/// The list has so many of each mod, and of each text so many signs.
pub const KEPT: usize = 100;
pub const TOLD: usize = 200;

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

/// What the owner of a mod said to one line of it.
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

/// What becomes of a line now. `allowed`: this mod may write without its owner seeing it. What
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

/// A line that a mod gave to an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deed {
    /// The id of the mod.
    pub of: String,
    pub at_ms: i64,
    /// The id of the terminal, and what it was called.
    pub terminal: String,
    pub name: String,
    pub text: String,
    /// Its owner saw it first.
    pub seen: bool,
}

/// What mods did, as it is kept on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deeds {
    /// The oldest first.
    done: Vec<Deed>,
    /// When something went unseen in the last hour. It stays when the list is cleared.
    unseen: Vec<i64>,
}

impl Deeds {
    /// From its file. Nobody knows how many went if that cannot be read: as many as may.
    pub fn read(text: &str, now_ms: i64) -> Deeds {
        serde_json::from_str(text).unwrap_or_else(|_| Deeds::untold(now_ms))
    }

    pub fn untold(now_ms: i64) -> Deeds {
        Deeds { done: Vec::new(), unseen: vec![now_ms; LINES_AN_HOUR] }
    }

    /// Whether as many went unseen in the last hour as may.
    pub fn are_enough(&self, now_ms: i64) -> bool {
        self.unseen.iter().filter(|at| **at > now_ms - HOUR).count() >= LINES_AN_HOUR
    }

    pub fn note(&mut self, deed: Deed) {
        if !deed.seen {
            self.unseen.retain(|at| *at > deed.at_ms - HOUR);
            self.unseen.push(deed.at_ms);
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
}
