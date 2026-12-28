//! Where marks stand on the rail beside a terminal: of the last prompts to an agent, of pinned
//! places and of places somebody copied from (`marks-1`).
use crate::rail::Rail;

/// So many of the last prompts have a mark.
pub const MOST: usize = 20;
/// So many of the last places that text was copied from have one.
pub const COPIES: usize = 5;
/// From one mark to the next, in pixels, at least: each can be pressed.
pub const APART: f32 = 6.;

/// In the order in which they get a place where there is little room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Pin,
    Copy,
    Prompt,
}

/// The marks, by kind and row and of each kind the newest first, with the height of each; the oldest
/// row first. Each stands where its row lies; those that lie close together are moved apart as
/// little as that takes. Where the rail has no room for all, the first kinds have one, and of a kind
/// the newest.
pub fn stand(rail: &Rail, mut marks: Vec<(Kind, usize)>) -> Vec<(Kind, usize, f32)> {
    marks.sort_by_key(|(kind, _)| *kind);
    marks.truncate((rail.high / APART).max(0.) as usize);
    marks.sort_by_key(|(kind, row)| (*row, *kind));
    let mut least = APART / 2.;
    let mut at = Vec::with_capacity(marks.len());
    for (kind, row) in marks {
        let here = rail.height_of(row).max(least);
        at.push((kind, row, here));
        least = here + APART;
    }
    let mut most = rail.high - APART / 2.;
    for (.., at) in at.iter_mut().rev() {
        *at = at.min(most);
        most = *at - APART;
    }
    at
}
