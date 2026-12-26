//! Where the marks of the last prompts to an agent stand, on the rail beside its terminal.
use crate::rail::Rail;

/// So many of the last prompts have a mark.
pub const MOST: usize = 20;
/// From one mark to the next, in pixels, at least: each can be pressed.
pub const APART: f32 = 6.;

/// How high the marks of these rows stand, the oldest first. Each stands where its row lies; those
/// that lie close together are moved apart as little as that takes. Where the rail has no room for
/// all, only the newest have one: what comes back belongs to the last of `rows`.
pub fn places(rail: &Rail, rows: &[usize]) -> Vec<f32> {
    let room = (rail.high / APART).max(0.) as usize;
    let rows = &rows[rows.len().saturating_sub(room.min(MOST))..];
    let mut least = APART / 2.;
    let mut at = Vec::with_capacity(rows.len());
    for row in rows {
        let here = rail.height_of(*row).max(least);
        at.push(here);
        least = here + APART;
    }
    let mut most = rail.high - APART / 2.;
    for at in at.iter_mut().rev() {
        *at = at.min(most);
        most = *at - APART;
    }
    at
}
