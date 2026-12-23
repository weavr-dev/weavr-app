//! How wide and how high the parts of the window are, and where a thing that is carried lands.
//! Lengths are as drawn, before the text size of Windows.

/// No tab is wider or, while there is room, narrower.
pub const TAB: f32 = 176.;
pub const LEAST_TAB: f32 = 116.;

pub const LEAST_COLUMN: f32 = 212.;
/// In a window that is not wide.
pub const USUAL_COLUMN: f32 = 232.;
pub const MOST_COLUMN: f32 = 480.;
/// What is always left for the terminals.
pub const LEAST_MAIN: f32 = 480.;
/// And beside a column that lies over them, to press on.
pub const LEAST_BESIDE: f32 = 80.;

/// The heading of the team's part and one row.
pub const LEAST_SHARES: f32 = 78.;
pub const LEAST_TREE: f32 = 110.;

/// The width of each of `count` tabs: the same for all. When they are too many for `room`, the
/// row is scrolled.
pub fn tab_width(room: f32, count: usize) -> f32 {
    let least = LEAST_TAB.min(room);
    (room / count.max(1) as f32).clamp(least, TAB.max(least))
}

/// The width of the left column in a window of this width; `None` while nobody chose one.
/// `over`: it lies over the terminals and takes no room from them.
pub fn column_width(kept: Option<u16>, window: f32, over: bool) -> f32 {
    let usual = if window < 1100. { USUAL_COLUMN } else { 268. };
    let rest = if over { LEAST_BESIDE } else { LEAST_MAIN };
    let most = (window - rest).clamp(LEAST_COLUMN, MOST_COLUMN);
    kept.map_or(usual, |kept| f32::from(kept).clamp(LEAST_COLUMN, most))
}

/// The height of the team's part, when it shares `room` with the list of terminals.
pub fn shares_height(kept: Option<u16>, room: f32) -> f32 {
    if room < LEAST_SHARES + LEAST_TREE {
        return LEAST_SHARES.min(room / 2.);
    }
    kept.map_or((room * 0.34).min(160.), f32::from).clamp(LEAST_SHARES, room - LEAST_TREE)
}

/// Between which parts something is let go, by the middles of those parts: 0 is before the first.
pub fn gap(middles: &[f32], at: f32) -> usize {
    middles.iter().filter(|middle| **middle < at).count()
}

/// The place of the thing at `from` once it is put into that gap.
pub fn landing(from: usize, gap: usize) -> usize {
    if gap > from { gap - 1 } else { gap }
}

pub fn moved<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut list = list.to_vec();
    if from < list.len() && to < list.len() {
        let one = list.remove(from);
        list.insert(to, one);
    }
    list
}

/// How much of a title that is too long has gone by, from 0 to 1, at this part of the time.
pub fn goes_by(time: f32) -> f32 {
    ((time - 0.2) / 0.6).clamp(0., 1.)
}

/// In seconds, for a title that is this much too long.
pub fn time_to_go_by(over: f32) -> f32 {
    // The rest at both ends is part of it.
    (over / 45.).max(1.) / 0.6
}
