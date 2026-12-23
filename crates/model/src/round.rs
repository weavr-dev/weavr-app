//! The round: one key goes to everything that waits for its person, one after another, and then
//! back to where they were.
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    /// Waits for an answer; otherwise it finished.
    pub waiting: bool,
    /// Since when, if known. What waited before the app came is the oldest.
    pub since: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Go(String),
    Back(String),
    Nothing,
}

#[derive(Debug, Default)]
pub struct Round {
    home: Option<String>,
    visited: HashSet<String>,
}

impl Round {
    /// Where the round leads back to, while one is on.
    pub fn home(&self) -> Option<&str> {
        self.home.as_deref()
    }

    /// The person went somewhere by themselves.
    pub fn end(&mut self) {
        *self = Round::default();
    }

    pub fn next(&mut self, here: Option<&str>, candidates: &[Candidate]) -> Step {
        self.visited.extend(here.map(str::to_owned));
        let mut left: Vec<&Candidate> = candidates.iter().filter(|c| !self.visited.contains(&c.id)).collect();
        left.sort_by_key(|c| (!c.waiting, c.since.unwrap_or(i64::MIN)));
        if let Some(next) = left.first() {
            if self.home.is_none() {
                self.home = here.map(str::to_owned);
            }
            return Step::Go(next.id.clone());
        }
        let home = self.home.take().filter(|h| Some(h.as_str()) != here);
        self.end();
        home.map_or(Step::Nothing, Step::Back)
    }
}
