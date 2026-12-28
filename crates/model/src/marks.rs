//! Where marks stand on the rail beside a terminal: of the last prompts to an agent and of
//! pinned lines; and how long the line is lit that somebody went to (`marks-1`).
use crate::rail::Rail;

/// So many of the last prompts have a mark.
pub const MOST: usize = 20;
/// From one mark to the next, in pixels, at least: each can be pressed.
pub const APART: f32 = 6.;

/// In the order in which they get a place where there is little room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Pin,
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

/// So strong the line is lit that somebody went to, so many milliseconds ago; `None` when that is
/// over. `still` is for a person who asked for less motion: it does not fade.
pub fn light(ago: u64, still: bool) -> Option<f32> {
    const FULL: u64 = 600;
    const OVER: u64 = 1_300;
    let left = OVER.checked_sub(ago).filter(|left| *left > 0)?;
    let part = if still { 1. } else { left.min(OVER - FULL) as f32 / (OVER - FULL) as f32 };
    Some(0.3 * part)
}
