//! Helpers that finished leave the list by themselves: some time after they ended without an
//! error, unless a person keeps them or a helper of their own is still in the list.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::tree::{Ended, Terminal};

/// So long one stays after its end, for a person to see that it is done.
pub const STAYS: Duration = Duration::from_secs(30);

/// Whether one that ended leaves at all. `terminals` and `ended` are all that the list has.
pub fn may_leave(over: &Ended, terminals: &[Terminal], ended: &[Ended]) -> bool {
    let without_error = over.code == Some(0) && !over.left;
    let mut starters = terminals.iter().map(|t| &t.starter).chain(ended.iter().map(|t| &t.starter));
    over.starter.is_some() && without_error && !starters.any(|starter| starter.as_ref() == Some(&over.id))
}

/// One that ended, at one look at it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Finished {
    pub id: String,
    /// When it ended, as the service wrote it down; `None`: it does not say.
    pub ended_ms: Option<i64>,
    /// A person looks at it, or has pinned it.
    pub kept: bool,
}

/// When the time of each is over; `None` while a person keeps it.
#[derive(Default)]
pub struct Leaving(HashMap<String, Option<Instant>>);

impl Leaving {
    /// Takes how things are at `now`, which nobody can set. `clock_ms` is the clock by which the
    /// service writes its times. It can be set, so it is read once for each: what it says later
    /// changes nothing.
    pub fn see(&mut self, now: Instant, clock_ms: i64, all: &[Finished]) {
        self.0.retain(|id, _| all.iter().any(|one| one.id == *id));
        for one in all {
            let at = match self.0.get(&one.id) {
                _ if one.kept => None,
                Some(Some(at)) => Some(*at),
                // Nobody keeps it any more.
                Some(None) => Some(now + STAYS),
                None => Some(now + STAYS.saturating_sub(since(one.ended_ms, clock_ms))),
            };
            self.0.insert(one.id.clone(), at);
        }
    }

    pub fn at(&self, id: &str) -> Option<Instant> {
        *self.0.get(id)?
    }
}

/// How long ago it ended: nothing where that is not known, or lies ahead.
fn since(ended_ms: Option<i64>, clock_ms: i64) -> Duration {
    let passed = ended_ms.map_or(0, |ended| clock_ms.saturating_sub(ended));
    Duration::from_millis(u64::try_from(passed).unwrap_or_default())
}
