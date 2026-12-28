//! When the core is told that somebody uses the window: until then it takes a terminal in it for
//! one that nobody sees, and their phones hear of its agent. It is told when a person does
//! something, never by a timer, and never because something was drawn.
use std::time::{Duration, Instant};

/// Not more often than this. It counts for two minutes there.
pub const EVERY: Duration = Duration::from_secs(20);

#[derive(Debug, Default)]
pub struct Here {
    told: Option<Instant>,
    /// Where the pointer was last.
    pointer: Option<(f32, f32)>,
    front: bool,
}

impl Here {
    /// Somebody did something in the window. Whether the core is to be told now.
    pub fn used(&mut self, now: Instant) -> bool {
        let due = self.told.is_none_or(|told| now.saturating_duration_since(told) >= EVERY);
        if due {
            self.told = Some(now);
        }
        due
    }

    /// The system says where the pointer is. It says so again when windows change, although nobody
    /// moved it. Whether somebody did.
    pub fn moved(&mut self, to: (f32, f32)) -> bool {
        self.pointer.replace(to).is_some_and(|before| before != to)
    }

    /// Whether the window is in front of the person now. `true` when it came there just now.
    pub fn came(&mut self, front: bool) -> bool {
        !std::mem::replace(&mut self.front, front) && front
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_at_once_and_then_at_most_every_twenty_seconds() {
        let (mut here, begin) = (Here::default(), Instant::now());
        let told = [0, 1, 19, 20, 21, 39, 40, 300].map(|second| here.used(begin + Duration::from_secs(second)));
        assert_eq!(told, [true, false, false, true, false, false, true, true]);
    }

    #[test]
    fn a_pointer_that_nobody_moved_says_nothing() {
        let mut here = Here::default();
        assert!(!here.moved((5., 5.)), "where it was before is not known");
        assert!(!here.moved((5., 5.)));
        assert!(here.moved((6., 5.)));
        assert!(!here.moved((6., 5.)));
    }

    #[test]
    fn the_window_comes_to_the_front_once() {
        let mut here = Here::default();
        let came = [true, true, false, false, true].map(|front| here.came(front));
        assert_eq!(came, [true, false, false, false, true]);
    }
}
