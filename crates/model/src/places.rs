//! How wide and how high the parts of the window are, and where a thing that is carried lands.
//! Lengths are as drawn, before the text size of Windows.
use crate::keymap::Side;
use crate::settings::Strip;

/// No tab is wider or, while there is room, narrower.
pub const TAB: f32 = 176.;
pub const LEAST_TAB: f32 = 116.;
/// The button at an end of the row that says how many tabs are hidden there. It lies over the row.
pub const BEYOND: f32 = 34.;
/// Between two of them a tab is never narrower: a short name can still be read in it.
pub const LEAST_BETWEEN: f32 = 104.;
/// Less than this is no part of a tab: lengths are rounded to whole pixels.
const ROUNDED: f32 = 1.;

pub const LEAST_COLUMN: f32 = 212.;
/// In a window that is not wide.
pub const USUAL_COLUMN: f32 = 232.;
pub const MOST_COLUMN: f32 = 480.;
/// What is always left for the terminals.
pub const LEAST_MAIN: f32 = 480.;
/// And beside a column that lies over them, to press on.
pub const LEAST_BESIDE: f32 = 80.;

/// The heading of the team's part and one row.
pub const LEAST_SHARES: f32 = shares_full(1);
pub const LEAST_TREE: f32 = 110.;

/// The heading of the part with the mods, and each of its rows.
pub const MODS_HEAD: f32 = 24.;
pub const MODS_ROW: f32 = 28.;
/// More than these are scrolled.
const MOST_MODS: usize = 5;

/// What the parts of the column would take if nothing of them were scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Needs {
    /// The workspaces and their terminals.
    pub tree: f32,
    /// What teammates share, with its heading; 0 if there is nothing.
    pub team: f32,
    /// How many mods there are.
    pub mods: usize,
}

impl Needs {
    /// What the terminals always keep.
    fn least_tree(&self) -> f32 {
        self.tree.min(LEAST_TREE)
    }
}

/// How many mods are seen at once in a column that has `room` for them and its lists. In a low
/// window there are none: the terminals and what teammates share come first. What these leave
/// blank is theirs.
pub fn mods_rows(needs: &Needs, room: f32) -> usize {
    let beside = |taken: f32| (((room - taken - mods_height(1)) / MODS_ROW).floor() + 1.).max(0.) as usize;
    let usual = beside(needs.least_tree() + needs.team.min(LEAST_SHARES)).min(MOST_MODS);
    needs.mods.min(usual.max(beside(needs.tree + needs.team)))
}

/// Of their part, with the line above it and what is around the rows.
pub fn mods_height(rows: usize) -> f32 {
    if rows == 0 { 0. } else { 1. + 4. + MODS_HEAD + rows as f32 * MODS_ROW + 6. }
}

/// The width of each of `count` tabs: the same for all. When they are too many for `room`, the
/// row is scrolled.
pub fn tab_width(room: f32, count: usize) -> f32 {
    let between = room - 2. * BEYOND;
    // One is whole between the buttons, where there is room for them.
    let least = LEAST_TAB.min(if count > 1 && between >= LEAST_BETWEEN { between } else { room });
    (room / count.max(1) as f32).clamp(least, TAB.max(least))
}

/// The tabs of the title bar in their place, and how far they are scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabRow {
    pub room: f32,
    /// Of one tab.
    pub width: f32,
    pub count: usize,
    /// So much of the row is beyond the left edge.
    pub at: f32,
}

impl TabRow {
    /// How far it can be scrolled.
    fn end(&self) -> f32 {
        (self.count as f32 * self.width - self.room).max(0.)
    }

    /// In the smallest window with the largest text the tab in front needs all the room there is.
    pub fn has_buttons(&self) -> bool {
        self.width + 2. * BEYOND <= self.room + ROUNDED
    }

    /// What a button covers.
    fn covered(&self) -> f32 {
        if self.has_buttons() { BEYOND } else { 0. }
    }

    /// How many tabs are not wholly seen on the left and on the right.
    pub fn hidden(&self) -> (usize, usize) {
        let (at, end) = (self.at.clamp(0., self.end()), self.end());
        let (from, to) = (at + self.covered() - ROUNDED, at + self.room - self.covered() + ROUNDED);
        let edge = |tab: usize| tab as f32 * self.width;
        let left = (0..self.count).filter(|tab| at > ROUNDED && edge(*tab) < from).count();
        let right = (0..self.count).filter(|tab| at < end - ROUNDED && edge(tab + 1) > to).count();
        (left, right)
    }

    /// How far it is scrolled once this tab is wholly seen, beside the buttons.
    pub fn with_in_sight(&self, tab: usize) -> f32 {
        let beside = |more: bool| if more { self.covered() } else { 0. };
        let most = tab as f32 * self.width - beside(tab > 0);
        let least = (tab + 1) as f32 * self.width - self.room + beside(tab + 1 < self.count);
        self.at.max(least).min(most).clamp(0., self.end())
    }

    /// How far it is scrolled after a click on one of the buttons: the first tab that was hidden
    /// there is then the one farthest from it.
    pub fn turned(&self, side: Side) -> f32 {
        let (left, right) = self.hidden();
        let to = match side {
            Side::Left | Side::Up => left as f32 * self.width - self.room + self.covered(),
            Side::Right | Side::Down => (self.count - right) as f32 * self.width - self.covered(),
        };
        to.clamp(0., self.end())
    }
}

/// The width of the left column in a window of this width; `None` while nobody chose one.
/// `over`: it lies over the terminals and takes no room from them.
pub fn column_width(kept: Option<u16>, window: f32, over: bool) -> f32 {
    let usual = if window < 1100. { USUAL_COLUMN } else { 268. };
    let rest = if over { LEAST_BESIDE } else { LEAST_MAIN };
    let most = (window - rest).clamp(LEAST_COLUMN, MOST_COLUMN);
    kept.map_or(usual, |kept| f32::from(kept).clamp(LEAST_COLUMN, most))
}

/// What the column takes from the window while it is small.
pub fn strip_width(strip: Strip) -> f32 {
    match strip {
        Strip::Icons => 46.,
        Strip::Names => 112.,
        Strip::Hidden => 0.,
    }
}

/// The team's part with all of its rows: the line above it, its heading and what is around them.
pub const fn shares_full(rows: usize) -> f32 {
    1. + 4. + 30. + rows as f32 * 42. + 6.
}

/// How high the team's part may be, when it shares `room` with the list of terminals: as somebody
/// made it, or up to a third and all that the terminals leave blank.
fn shares_most(kept: Option<u16>, needs: &Needs, room: f32) -> f32 {
    let (most, blank) = (room - needs.least_tree(), room - needs.tree);
    if most < LEAST_SHARES {
        return LEAST_SHARES.min(blank.max(room / 2.));
    }
    kept.map_or((room * 0.34).min(160.).max(blank), f32::from).clamp(LEAST_SHARES, most)
}

/// The height of the team's part: never more than what is in it.
pub fn shares_height(kept: Option<u16>, needs: &Needs, room: f32) -> f32 {
    shares_most(kept, needs, room).min(needs.team)
}

/// What is kept once its edge was pulled to make it `asked` high. All of it is seen from some
/// height on: beyond that only more than before is a new choice.
pub fn shares_pulled(before: Option<u16>, asked: f32, needs: &Needs, room: f32) -> Option<u16> {
    let asked = asked.round().clamp(1., 60_000.) as u16;
    let high = shares_most(Some(asked), needs, room);
    if high >= needs.team && shares_most(before, needs, room) >= high { before } else { Some(high as u16) }
}

/// Whether its edge can be pulled anywhere.
pub fn can_pull_shares(needs: &Needs, room: f32) -> bool {
    needs.team.min(room - needs.least_tree()) > LEAST_SHARES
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

/// A piece of the ribbon of a tab, in the lengths of its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub from: f32,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ribbon {
    pub pieces: [Piece; 2],
    /// Moved this far, with one more of each piece as far before it, it looks the same again.
    pub period: f32,
}

/// The ribbon of a tab in which something works, in a place this wide. There is a gap after the
/// second piece too: wherever it has moved to, it is not in one part.
pub fn ribbon(wide: f32, gap: f32) -> Ribbon {
    let first = Piece { from: 0., width: (wide * 0.58).round() };
    let from = first.width + gap;
    Ribbon { pieces: [first, Piece { from, width: (wide - from).max(1.) }], period: wide + gap }
}
