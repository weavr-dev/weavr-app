//! Where the parts at the sides of the window stand and what they leave to the terminals
//! (`arrange-4`): the list, the team's messages and the panels of mods. Every length is as drawn,
//! before the text size of Windows.
use crate::design::{LEAST_HIGH, PANEL_STRIP, Room};
use crate::places::{LEAST_MAIN, strip_width};
use crate::settings::Strip;
use serde::{Deserialize, Serialize};

/// A window below this width shows one pane, and none of the parts.
pub const NARROW: f32 = 560.;
/// How high the strip with the signs of small parts is at the bottom.
pub const LOW_STRIP: f32 = 38.;
/// One share of a side, fine enough that a line between two parts stands where it was let go.
const SHARE: u16 = 1000;
/// So long stays a part at least when the line beside it is pulled.
pub const LEAST_LONG: f32 = 120.;
/// So much of the window at each of its edges takes a part that is let go there.
const OUTER: f32 = 0.3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
    Bottom,
}

/// The side at which a part is let go at a point of the window, of those it can have: the nearest one,
/// as a share of the window. Of two that are as near it is the first.
pub fn side_at((x, y): (f32, f32), (width, height): (f32, f32), of: &[Side]) -> Option<Side> {
    if !(0. ..width).contains(&x) || !(0. ..height).contains(&y) {
        return None;
    }
    let far = |side: &Side| match side {
        Side::Left => x / width,
        Side::Right => 1. - x / width,
        Side::Bottom => 1. - y / height,
    };
    let near = of.iter().copied().map(|side| (side, far(&side))).filter(|(_, far)| *far <= OUTER);
    near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(side, _)| side)
}

/// The shares of two parts beside each other, `long` together, once the first one is `first` long.
pub fn shares_at(parts: (&Part, &Part), long: f32, first: f32) -> (u16, u16) {
    let every = parts.0.shares() + parts.1.shares();
    let least = LEAST_LONG.min(long / 2.);
    let first = (every * first.clamp(least, long - least) / long).round();
    (first as u16, (every - first) as u16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The list of terminals, and what is seen of it while it is small.
    List(Strip),
    /// The team's messages, or a panel.
    Other,
}

/// One part as its owner left it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub what: What,
    pub side: Side,
    pub small: bool,
    /// Its width, at the bottom its height. Not below `least`.
    pub size: f32,
    /// What it needs to be open.
    pub least: f32,
    /// Its share of a side that it has with others, where a person pulled the line between them.
    pub share: Option<u16>,
}

impl Part {
    /// Three for the list and two for every other one, as long as nobody chose.
    fn shares(&self) -> f32 {
        let usual = if self.what == What::Other { 2 * SHARE } else { 3 * SHARE };
        f32::from(self.share.filter(|share| *share > 0).unwrap_or(usual))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stand {
    Open(Room),
    /// As its owner left it.
    Small,
    /// Small by itself: its owner left it open, and this window has no room for that.
    NoRoom,
}

/// The signs of the small parts at one side.
#[derive(Debug, Clone, PartialEq)]
pub struct Signs {
    pub side: Side,
    pub room: Room,
    /// Which parts, in their order. A list that shows nothing while it is small is not among them.
    pub parts: Vec<usize>,
}

/// All of the window, without a gap.
#[derive(Debug, Clone, PartialEq)]
pub struct Rooms {
    /// The title bar, with the line below it if there is one.
    pub head: Room,
    /// The terminals, with the panels above them.
    pub main: Room,
    /// One for each part, in the order in which they were given.
    pub parts: Vec<Stand>,
    pub strips: Vec<Signs>,
}

/// `parts` in the order in which they stand at a side; the list is always the first there.
/// `head` is the height of the title bar with the line below it.
pub fn rooms(parts: &[Part], width: f32, height: f32, head: f32) -> Rooms {
    let narrow = width < NARROW;
    let mut stood = Stood { parts, small: parts.iter().map(|part| part.small || narrow).collect(), narrow };
    // Nobody makes room at first, then those at the right, then those at the left.
    let beside = [None, Some(Side::Right), Some(Side::Left)].into_iter().find_map(|gives_way| {
        stood.make_small(gives_way);
        let free = width - LEAST_MAIN - stood.strip(Side::Left) - stood.strip(Side::Right);
        let left = stood.open_size(Side::Left, free)?;
        Some((left, stood.open_size(Side::Right, free - left)?))
    });
    let below = [None, Some(Side::Bottom)].into_iter().find_map(|gives_way| {
        stood.make_small(gives_way);
        stood.open_size(Side::Bottom, height - head - LEAST_HIGH - stood.strip(Side::Bottom))
    });
    let ((left, right), below) = (beside.unwrap_or_default(), below.unwrap_or_default());
    let strip = [Side::Left, Side::Right, Side::Bottom].map(|side| stood.strip(side));

    let x = strip[0] + left;
    let main = Room { x, y: head, width: width - x - right - strip[1], height: height - head - below - strip[2] };
    // Only the list goes up to the top of the window, and what shares its side with it.
    let (top, from) = if stood.has_list(Side::Left) { (0., x) } else { (head, 0.) };
    let (after, under) = (main.x + main.width, main.y + main.height);
    let (tall, rest) = (height - top, height - head);
    let mut stands: Vec<Stand> = parts.iter().map(|part| if part.small { Stand::Small } else { Stand::NoRoom }).collect();
    let mut strips = Vec::new();
    for (side, signs, open) in [
        (
            Side::Left,
            Room { x: 0., y: top, width: strip[0], height: tall },
            Room { x: strip[0], y: top, width: left, height: tall },
        ),
        (
            Side::Right,
            Room { x: width - strip[1], y: head, width: strip[1], height: rest },
            Room { x: after, y: head, width: right, height: rest },
        ),
        (
            Side::Bottom,
            Room { x, y: height - strip[2], width: main.width, height: strip[2] },
            Room { x, y: under, width: main.width, height: below },
        ),
    ] {
        let small = stood.signs(side);
        if !small.is_empty() {
            strips.push(Signs { side, room: signs, parts: small });
        }
        for (at, room) in stood.share(side, open) {
            stands[at] = Stand::Open(room);
        }
    }
    Rooms { head: Room { x: from, y: 0., width: width - from, height: head }, main, parts: stands, strips }
}

/// The parts, and which of them are small in this window.
struct Stood<'a> {
    parts: &'a [Part],
    small: Vec<bool>,
    narrow: bool,
}

impl Stood<'_> {
    /// The open or the small ones at a side, the list first.
    fn at(&self, side: Side, small: bool) -> Vec<usize> {
        let here = |at: &usize| self.parts[*at].side == side && self.small[*at] == small;
        let mut here: Vec<usize> = (0..self.parts.len()).filter(here).collect();
        here.sort_by_key(|at| self.parts[*at].what == What::Other);
        here
    }

    fn make_small(&mut self, side: Option<Side>) {
        for (small, part) in self.small.iter_mut().zip(self.parts) {
            *small |= Some(part.side) == side;
        }
    }

    /// How thick the sign of a small part is; nothing where none is seen.
    fn sign(&self, at: usize) -> f32 {
        let sign = match self.parts[at].what {
            What::List(strip) => strip_width(strip),
            What::Other => PANEL_STRIP,
        };
        match self.parts[at].side {
            _ if self.narrow || sign == 0. => 0.,
            // Signs also where names are chosen: there is no room for those (D-8).
            Side::Bottom => LOW_STRIP,
            _ => sign,
        }
    }

    fn signs(&self, side: Side) -> Vec<usize> {
        self.at(side, true).into_iter().filter(|at| self.sign(*at) > 0.).collect()
    }

    fn strip(&self, side: Side) -> f32 {
        self.signs(side).into_iter().map(|at| self.sign(at)).fold(0., f32::max)
    }

    fn has_list(&self, side: Side) -> bool {
        let seen = self.at(side, false).into_iter().chain(self.signs(side));
        seen.into_iter().any(|at| self.parts[at].what != What::Other)
    }

    /// What the open ones at a side get of this room: their size, or less as long as each has what
    /// it needs. `None`: they have to become small.
    fn open_size(&self, side: Side, free: f32) -> Option<f32> {
        let open = self.at(side, false);
        let most = |of: fn(&Part) -> f32| open.iter().map(|at| of(&self.parts[*at])).fold(0., f32::max);
        let size = most(|part| part.size).min(free);
        if open.is_empty() { Some(0.) } else { (size >= most(|part| part.least)).then_some(size) }
    }

    /// Their rooms, by their shares. Cut at whole numbers, and
    /// the last one ends where the side ends.
    fn share(&self, side: Side, room: Room) -> Vec<(usize, Room)> {
        let open = self.at(side, false);
        let share = |at: &usize| self.parts[*at].shares();
        let every: f32 = open.iter().map(share).sum();
        let long = if side == Side::Bottom { room.width } else { room.height };
        let mut shares = 0.;
        let mut cut = |more: f32| {
            shares += more;
            if shares == every { long } else { (long * shares / every).round() }
        };
        let mut from = 0.;
        let one = |at: usize| {
            let to = cut(share(&at));
            let start = std::mem::replace(&mut from, to);
            let room = match side {
                Side::Bottom => Room { x: room.x + start, width: to - start, ..room },
                _ => Room { y: room.y + start, height: to - start, ..room },
            };
            (at, room)
        };
        open.iter().copied().map(one).collect()
    }
}
