//! Where a pane or a tab lands that is taken to another place (`arrange-2`), by mouse, by keyboard
//! or from a menu. The move is done on a copy of the layout, so what is painted is what is saved.
use weavr_types::{Layout, PaneId, Panes, Rect, Tab};

use crate::keymap::Side;
use crate::panes::places;
use crate::pinned;
use crate::places::gap;

/// No pane is made smaller than this by a move, times the text size of the system.
pub const LEAST_PANE: (f32, f32) = (150., 84.);
/// Nearer than this to the edge of several panes means beside all of them.
pub const EDGE: f32 = 16.;

/// Which pane is beside which does not depend on the room, but in a small one some have no width.
const ROOMY: Rect = Rect { x: 0, y: 0, width: u16::MAX, height: u16::MAX };

/// A place in the tabs and panes. It is named by panes: the number of a tab changes while others
/// come and go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// At this side of one pane, or of all panes of the tab that has this one.
    Beside(Side, Panes),
    /// Between two tabs: 0 is before the first, the number of tabs is behind the last.
    Row(usize),
}

/// What comes of letting go.
#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    /// To be saved as it is.
    pub layout: Layout,
    /// The tab in it that has what was moved.
    pub tab: usize,
    /// What that takes of the room of the panes, to be painted. `None` in the row of tabs.
    pub room: Option<Rect>,
    /// What becomes of its pin (`arrange-3`). It is said with the place.
    pub pin: Option<Pin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// It has a pinned tab then, and had none of its own.
    Set,
    /// It is all of a pinned tab, and has none then.
    Gone,
}

impl Pin {
    /// Its words in the catalog.
    pub fn text(self) -> &'static str {
        match self {
            Pin::Set => "move.pins",
            Pin::Gone => "move.unpins",
        }
    }
}

/// Why something cannot land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A pane would be too small. This room is outlined.
    NoRoom(Rect),
    /// It is here already.
    Here,
    /// Nothing can land here, or what is held is gone.
    Nothing,
}

/// The row of tabs on the screen, in the same lengths as the point.
#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Where each tab begins and ends, as far as the row is scrolled now.
    pub tabs: &'a [(f32, f32)],
}

/// Where the keyboard has brought it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The tab that is looked at now.
    pub seen: usize,
    pub place: Place,
}

/// A pane or a tab that is held, over the tabs and panes as they are at this moment.
#[derive(Debug, Clone, Copy)]
pub struct Held<'a> {
    pub what: Panes,
    pub layout: &'a Layout,
    /// The tab that is looked at. The one in front in `layout` stays that until something lands.
    pub seen: usize,
    /// The pane that is shown alone, if one is. Nothing lands beside it.
    pub alone: Option<PaneId>,
    /// Of all panes, in pixels, as [`places`] divides it.
    pub area: Rect,
    /// The text size of the system: 1 is as drawn.
    pub scale: f32,
}

fn pane_of(of: Panes) -> PaneId {
    let (Panes::One(pane) | Panes::Tab(pane)) = of;
    pane
}

fn tab_of(layout: &Layout, pane: PaneId) -> Option<usize> {
    layout.tabs.iter().position(|tab| tab.root.leaf(pane).is_some())
}

/// How far the point is from each side of a room; below 0 it is outside.
fn from_sides(r: Rect, (x, y): (f32, f32)) -> [(Side, f32); 4] {
    let (left, up) = (x - f32::from(r.x), y - f32::from(r.y));
    [(Side::Left, left), (Side::Right, f32::from(r.width) - left), (Side::Up, up), (Side::Down, f32::from(r.height) - up)]
}

/// Of two that are as near the first one: left, right, up, down.
fn nearest(sides: [(Side, f32); 4]) -> (Side, f32) {
    let [first, others @ ..] = sides;
    others.into_iter().fold(first, |best, one| if one.1 < best.1 { one } else { best })
}

/// The room around several.
fn around(rooms: impl Iterator<Item = Rect>) -> Option<Rect> {
    rooms.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        let (right, bottom) = ((a.x + a.width).max(b.x + b.width), (a.y + a.height).max(b.y + b.height));
        Rect { x, y, width: right - x, height: bottom - y }
    })
}

/// The next pane at that side of `from`, in the tab in front.
fn beyond(layout: &Layout, from: PaneId, side: Side) -> Option<PaneId> {
    let mut layout = layout.clone();
    let front = layout.active_tab;
    layout.tabs.get_mut(front)?.focus = from;
    layout.move_focus(side.into(), ROOMY);
    layout.active().map(|tab| tab.focus).filter(|next| *next != from)
}

/// At that side of all panes of the tab in front, seen from one of them.
fn beside_all(rest: &Layout, from: PaneId, side: Side) -> Place {
    let several = rest.active().is_some_and(|tab| tab.root.leaves().len() > 1);
    Place::Beside(side, if several { Panes::Tab(from) } else { Panes::One(from) })
}

impl Held<'_> {
    /// What comes of putting it there, or why it cannot be.
    pub fn landing(&self, place: Place) -> Result<Landing, Refusal> {
        let held = pane_of(self.what);
        let home = self.home().ok_or(Refusal::Nothing)?;
        let mut layout = self.layout.clone();
        let (into, moved) = match place {
            Place::Row(gap) if gap <= layout.tabs.len() => (None, layout.move_to_row(self.what, gap)),
            Place::Row(_) => return Err(Refusal::Nothing),
            Place::Beside(side, of) => {
                let into = tab_of(&layout, pane_of(of)).map(|tab| &self.layout.tabs[tab]);
                let into = into.filter(|tab| !self.is_alone(tab)).ok_or(Refusal::Nothing)?;
                (Some(into), layout.move_beside(self.what, side.into(), of))
            }
        };
        if !moved {
            return Err(Refusal::Here);
        }
        let tab = tab_of(&layout, held).ok_or(Refusal::Nothing)?;
        let was = self.is_whole() && self.layout.tabs[home].pinned;
        let Some(into) = into else {
            let pin = match (was, layout.tabs[tab].pinned) {
                (false, true) => Some(Pin::Set),
                (true, false) => Some(Pin::Gone),
                _ => None,
            };
            return Ok(Landing { layout, tab, room: None, pin });
        };

        let taken = |pane: PaneId| match self.what {
            Panes::One(one) => one == pane,
            Panes::Tab(_) => self.layout.tabs[home].root.leaf(pane).is_some(),
        };
        let (before, after) = (places(into, self.area), places(&layout.tabs[tab], self.area));
        // One that was small already and loses nothing is no reason to refuse.
        let as_before = |pane, now: Rect| {
            let was = before.iter().find(|(p, _)| *p == pane && !taken(pane));
            was.is_some_and(|(_, was)| was.width <= now.width && was.height <= now.height)
        };
        let small = |r: Rect| f32::from(r.width) < LEAST_PANE.0 * self.scale || f32::from(r.height) < LEAST_PANE.1 * self.scale;
        let tight = after.iter().any(|(pane, now)| small(*now) && !as_before(*pane, *now));
        let room = around(after.iter().filter(|(pane, _)| taken(*pane)).map(|(_, r)| *r)).ok_or(Refusal::Nothing)?;
        if tight {
            Err(Refusal::NoRoom(room))
        } else {
            Ok(Landing { layout, tab, room: Some(room), pin: was.then_some(Pin::Gone) })
        }
    }

    // ---- with the mouse ----

    /// The place below the pointer. `at` and `row` are in pixels, like the room of the panes and
    /// from where that begins.
    pub fn under(&self, at: (f32, f32), row: &Row) -> Option<Place> {
        let (x, y) = at;
        if (row.left..row.right).contains(&x) && (row.top..row.bottom).contains(&y) {
            let middles: Vec<f32> = row.tabs.iter().map(|(from, to)| (from + to) / 2.).collect();
            return Some(Place::Row(gap(&middles, x)));
        }
        let tab = self.layout.tabs.get(self.seen).filter(|tab| !self.is_alone(tab))?;
        let sides = from_sides(self.area, at);
        let [(_, left), (_, right), (_, up), (_, down)] = sides;
        if left < 0. || right <= 0. || up < 0. || down <= 0. {
            return None;
        }
        let (side, edge) = nearest(sides);
        let panes = places(tab, self.area);
        if edge < EDGE && panes.len() > 1 {
            return Some(Place::Beside(side, Panes::Tab(tab.focus)));
        }
        // On the line between two it is over neither: then the nearer one.
        let inside = |r: Rect| nearest(from_sides(r, at)).1;
        let (pane, room) = panes.into_iter().max_by(|a, b| inside(a.1).total_cmp(&inside(b.1)))?;
        // As a part of the pane: in a wide one the left half is not all "above" and "below".
        let parts = from_sides(room, at).map(|(side, far)| match side {
            Side::Left | Side::Right => (side, far / f32::from(room.width.max(1))),
            Side::Up | Side::Down => (side, far / f32::from(room.height.max(1))),
        });
        Some(Place::Beside(nearest(parts).0, Panes::One(pane)))
    }

    // ---- from a menu ----

    /// Beside the next pane at that side, or beside all where there is none. `None` for a whole
    /// tab, and while the pane is shown alone.
    pub fn toward(&self, side: Side) -> Option<Place> {
        let home = self.home()?;
        let rest = self.rest(home)?;
        let mut with_it = self.layout.clone();
        with_it.active_tab = home;
        Some(match beyond(&with_it, pane_of(self.what), side) {
            Some(next) => Place::Beside(side, Panes::One(next)),
            None => beside_all(&rest, rest.tabs[home].focus, side),
        })
    }

    /// In the row, right after the tab that it is in. Out of a pinned one it goes behind all that
    /// are pinned: nobody asked for one more of them.
    pub fn own_tab(&self) -> Option<Place> {
        let after = self.home()? + 1;
        Some(Place::Row(if self.is_whole() { after } else { after.max(pinned::count(self.layout)) }))
    }

    // ---- with the keyboard ----

    /// Whether there is any place at all where it would land, in whichever tab.
    pub fn could_land(&self) -> bool {
        let tabs = &self.layout.tabs;
        let beside = |of: Panes| [Side::Left, Side::Right, Side::Up, Side::Down].map(|side| Place::Beside(side, of));
        let panes = tabs.iter().flat_map(|tab| tab.root.leaves()).map(|(pane, _)| Panes::One(pane));
        let all = panes.chain(tabs.iter().map(|tab| Panes::Tab(tab.focus))).flat_map(beside);
        (0..=tabs.len()).map(Place::Row).chain(all).any(|place| self.landing(place).is_ok())
    }

    /// Where an arrow brings it from `at`; `None` there: it was only just taken. `None` as the
    /// answer: there is nothing further that way.
    pub fn arrow(&self, at: Option<Place>, side: Side) -> Option<Step> {
        let home = self.home()?;
        let above = |seen| if side == Side::Up { self.step_to_row(seen) } else { None };
        match at {
            Some(Place::Row(gap)) => self.along(gap, side),
            Some(Place::Beside(now, of)) if tab_of(self.layout, pane_of(of)).is_some() => {
                let tab = tab_of(self.layout, pane_of(of))?;
                let Some(rest) = self.rest(tab) else { return self.step_to_row(tab) };
                let chosen = &rest.tabs[tab];
                let pane = if chosen.root.leaf(pane_of(of)).is_some() { pane_of(of) } else { chosen.focus };
                let place = self.on_from_pane(&rest, pane, (now, matches!(of, Panes::Tab(_))), side);
                place.map(|place| Step { seen: tab, place }).or_else(|| above(tab))
            }
            _ if self.is_whole() => self.along(home, side),
            _ => match self.rest(self.seen) {
                None => self.step_to_row(self.seen),
                Some(_) if home == self.seen => {
                    let place = self.toward(side).filter(|place| self.is_place(*place));
                    place.map(|place| Step { seen: home, place }).or_else(|| above(home))
                }
                Some(rest) => self.step_to_pane(self.seen, rest.tabs[self.seen].focus, side),
            },
        }
    }

    /// Page Down (`true`) and Page Up: the tab after or before comes to the front, the first one
    /// after the last. `None`: there is no other.
    pub fn page(&self, down: bool) -> Option<Step> {
        let (home, count) = (self.home()?, self.layout.tabs.len());
        if count < 2 {
            return None;
        }
        let seen = (self.seen + if down { 1 } else { count - 1 }) % count;
        match self.rest(seen) {
            Some(rest) => self.step_to_pane(seen, rest.tabs[seen].focus, Side::Right),
            // In its own tab it is where it is.
            None if self.is_whole() && seen == home => Some(Step { seen, place: Place::Row(home) }),
            None => self.step_to_row(seen),
        }
    }

    /// One more arrow from a side of `pane`, or of all panes: to that side of the pane, to the
    /// pane beyond it, to that side of all.
    fn on_from_pane(&self, rest: &Layout, pane: PaneId, (now, of_all): (Side, bool), side: Side) -> Option<Place> {
        if of_all {
            return if side == now { None } else { self.at_pane(pane, side) };
        }
        let here = Place::Beside(side, Panes::One(pane));
        if side != now && self.is_place(here) {
            return Some(here);
        }
        match beyond(rest, pane, side) {
            Some(next) => self.at_pane(next, side),
            None => Some(beside_all(rest, pane, side)).filter(|all| *all != here && self.is_place(*all)),
        }
    }

    /// At that side of a pane or, where it is already, at another one. Every pane can be reached
    /// like that, and from any side of it the others.
    fn at_pane(&self, pane: PaneId, side: Side) -> Option<Place> {
        let sides = [side, Side::Right, Side::Down, Side::Left, Side::Up];
        sides.map(|side| Place::Beside(side, Panes::One(pane))).into_iter().find(|place| self.is_place(*place))
    }

    fn step_to_pane(&self, seen: usize, pane: PaneId, side: Side) -> Option<Step> {
        self.at_pane(pane, side).map(|place| Step { seen, place })
    }

    /// From one gap of the row to the next in which something would change; down to the panes.
    fn along(&self, gap: usize, side: Side) -> Option<Step> {
        let changes = |gap: &usize| self.is_place(Place::Row(*gap));
        let to = match side {
            Side::Left => (0..gap).rev().find(changes),
            Side::Right => (gap + 1..=self.layout.tabs.len()).find(changes),
            Side::Up => None,
            Side::Down => return self.down_to_panes(),
        };
        to.map(|gap| Step { seen: self.seen, place: Place::Row(gap) })
    }

    /// To the panes that are looked at. A tab does not go into itself: then to those of its neighbour.
    fn down_to_panes(&self) -> Option<Step> {
        let own = self.is_whole() && self.home() == Some(self.seen);
        let beside = [Some(self.seen + 1), self.seen.checked_sub(1)];
        let tabs = if own { beside } else { [Some(self.seen), None] };
        let (tab, rest) = tabs.into_iter().flatten().find_map(|tab| Some((tab, self.rest(tab)?)))?;
        self.step_to_pane(tab, rest.tabs[tab].focus, Side::Right)
    }

    /// Into the row, as near as can be to the place after this tab.
    fn step_to_row(&self, seen: usize) -> Option<Step> {
        let gaps = (0..=self.layout.tabs.len()).filter(|gap| self.is_place(Place::Row(*gap)));
        gaps.min_by_key(|gap| gap.abs_diff(seen + 1)).map(|gap| Step { seen, place: Place::Row(gap) })
    }

    // ---- what is there ----

    /// The tab that has what is held.
    fn home(&self) -> Option<usize> {
        tab_of(self.layout, pane_of(self.what))
    }

    /// Whether what is held is all of its tab.
    fn is_whole(&self) -> bool {
        let one = |home: usize| self.layout.tabs[home].root.leaves().len() == 1;
        matches!(self.what, Panes::Tab(_)) || self.home().is_some_and(one)
    }

    fn is_alone(&self, tab: &Tab) -> bool {
        self.alone.is_some_and(|pane| tab.root.leaf(pane).is_some())
    }

    /// Whether the keyboard goes there: something would change. That there is not enough room is
    /// only said there.
    fn is_place(&self, place: Place) -> bool {
        !matches!(self.landing(place), Err(Refusal::Here | Refusal::Nothing))
    }

    /// The tabs without what is held, with this one in front. `None` where nothing can land beside
    /// a pane of it.
    fn rest(&self, tab: usize) -> Option<Layout> {
        self.layout.tabs.get(tab).filter(|tab| !self.is_alone(tab))?;
        let mut rest = self.layout.clone();
        if self.home() == Some(tab) {
            if self.is_whole() {
                return None;
            }
            rest.close(pane_of(self.what));
        }
        rest.active_tab = tab;
        Some(rest)
    }
}
