//! Where the list, the panels of mods and the terminals stand: what their owner chose, put into the
//! rooms of the model (`arrange-4`). All in the lengths of `u`, from the corner of the window.
use gpui::{Div, Window, div, prelude::*};
use weavr_app_model::design::Room;
use weavr_app_model::mods;
use weavr_app_model::places::{self, LEAST_BESIDE, LEAST_COLUMN, MOST_COLUMN};
use weavr_app_model::settings::Strip;
use weavr_app_model::sides::{Part, Rooms, Side, Signs, Stand, What, rooms, shares_at};

use super::changes::{LIST, column_at_right};
use super::part_menu::side_of_panel;
use super::peek::Peeked;
use super::shell::{Shell, TITLE_HEIGHT};
use super::style::u;

/// The place of the letters of a small panel in a strip.
pub const LETTERS: f32 = 42.;

/// The parts that can stand at a side, and the rooms of this window.
pub struct Sides {
    parts: Vec<(Peeked, Part)>,
    pub rooms: Rooms,
    /// Where the list of changes stands instead of the parts at the right.
    pub changes: Option<Room>,
}

impl Sides {
    fn at(&self, part: &Peeked) -> Option<usize> {
        self.parts.iter().position(|(one, _)| one == part)
    }

    /// Its room, if it is open.
    pub fn open(&self, part: &Peeked) -> Option<Room> {
        match self.rooms.parts[self.at(part)?] {
            Stand::Open(room) => Some(room),
            _ => None,
        }
    }

    pub fn side_of(&self, part: &Peeked) -> Option<Side> {
        Some(self.parts[self.at(part)?].1.side)
    }

    /// The shares of two that stand beside each other, `long` together, with the line between them `at`.
    pub fn shares_at(&self, first: &Peeked, second: &Peeked, long: f32, at: f32) -> Option<(u16, u16)> {
        let part = |one| Some(&self.parts[self.at(one)?].1);
        Some(shares_at((part(first)?, part(second)?), long, at))
    }

    /// Whether its owner left it open and this window has no room for that.
    pub fn gave_way(&self, part: &Peeked) -> bool {
        self.at(part).is_some_and(|at| self.rooms.parts[at] == Stand::NoRoom)
    }

    /// The strip with its sign, if it is small.
    pub fn strip_of(&self, part: &Peeked) -> Option<&Signs> {
        let at = self.at(part)?;
        self.rooms.strips.iter().find(|signs| signs.parts.contains(&at))
    }

    pub fn open_at(&self, side: Side) -> impl Iterator<Item = (&Peeked, Room)> {
        let here = self.parts.iter().filter(move |(_, part)| part.side == side);
        here.filter_map(|(one, _)| Some((one, self.open(one)?)))
    }

    /// The place of its letters or its sign or, of the list, of all its signs, if it is small.
    fn small_room(&self, part: &Peeked) -> Option<Room> {
        let signs = self.strip_of(part)?;
        let (list, letters) = self.split(signs);
        let id = match part {
            Peeked::Column => return Some(list),
            Peeked::Messages => return self.sign_of_messages(),
            Peeked::Panel(id) => id,
        };
        let before = self.letters_in(signs).position(|one| one == id)? as f32 * LETTERS;
        // Below the list is a line between them.
        let line = if self.strip_of(&Peeked::Column) == Some(signs) { 1. } else { 0. };
        Some(match signs.side {
            Side::Bottom => Room { x: letters.x + before, width: LETTERS, ..letters },
            _ => Room { y: letters.y + line + before, height: LETTERS, ..letters },
        })
    }

    /// What the open ones at a side have together.
    pub fn room_at(&self, side: Side) -> Option<Room> {
        self.open_at(side).map(|(_, room)| room).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let (right, bottom) = ((a.x + a.width).max(b.x + b.width), (a.y + a.height).max(b.y + b.height));
            Room { x, y, width: right - x, height: bottom - y }
        })
    }

    /// The panels with letters in a strip.
    pub fn letters_in<'a>(&'a self, signs: &'a Signs) -> impl Iterator<Item = &'a str> {
        signs.parts.iter().filter_map(|at| match &self.parts[*at].0 {
            Peeked::Panel(id) => Some(id.as_str()),
            Peeked::Column | Peeked::Messages => None,
        })
    }

    /// The two parts of a strip: that of the list, or what is left free beside the title bar, and
    /// the letters of panels. The sign of the messages stands between them.
    pub fn split(&self, signs: &Signs) -> (Room, Room) {
        let strip = signs.room;
        // With the line above them.
        let high = |count: usize| if count == 0 { 0. } else { count as f32 * LETTERS + 1. };
        let sign = high(usize::from(self.strip_of(&Peeked::Messages) == Some(signs)));
        let letters = high(self.letters_in(signs).count()) + sign;
        let above = match signs.side {
            Side::Bottom => 0.,
            _ if self.strip_of(&Peeked::Column) == Some(signs) => strip.height - letters.min(strip.height / 2.),
            _ => self.rooms.main.y - strip.y,
        };
        let below = (above + sign).min(strip.height);
        (Room { height: above, ..strip }, Room { y: strip.y + below, height: strip.height - below, ..strip })
    }

    /// Where the sign of the messages is, while they are small.
    pub fn sign_of_messages(&self) -> Option<Room> {
        let (above, letters) = self.split(self.strip_of(&Peeked::Messages)?);
        let y = above.y + above.height;
        Some(Room { y, height: letters.y - y, ..above })
    }
}

pub fn side_of(side: mods::Side) -> Option<Side> {
    match side {
        mods::Side::Left => Some(Side::Left),
        mods::Side::Right => Some(Side::Right),
        mods::Side::Bottom => Some(Side::Bottom),
        mods::Side::Top | mods::Side::Window => None,
    }
}

pub fn placed(room: Room) -> Div {
    div().absolute().left(u(room.x)).top(u(room.y)).w(u(room.width)).h(u(room.height))
}

/// The line of something at a side towards the terminals.
pub fn lined<D: Styled>(d: D, side: Side) -> D {
    match side {
        Side::Left => d.border_r_1(),
        Side::Right => d.border_l_1(),
        Side::Bottom => d.border_t_1(),
    }
}

impl Shell {
    pub fn sides(&self, window: &Window) -> Sides {
        self.sides_if(|_, _| (), window)
    }

    /// The same if parts were not as they are.
    pub fn sides_if(&self, change: impl Fn(&Peeked, &mut Part), window: &Window) -> Sides {
        let mut parts = self.parts(None, window);
        parts.iter_mut().for_each(|(one, part)| change(one, part));
        self.sides_of(parts, window)
    }

    /// The room that a part would have at a side, open or small as it is. `None`: nothing of it
    /// would be seen, as of a list that shows nothing while it is small.
    pub fn room_there(&self, part: &Peeked, side: Side, window: &Window) -> Option<Room> {
        let sides = self.sides_of(self.parts(Some((part, side)), window), window);
        sides.open(part).or_else(|| sides.small_room(part))
    }

    /// All of them, one of them as if it was put to a side.
    fn parts(&self, put: Option<(&Peeked, Side)>, window: &Window) -> Vec<(Peeked, Part)> {
        let width = Self::width(window);
        let goes = |part: &Peeked| put.filter(|(one, _)| *one == part).map(|(_, side)| side);
        let list = Part {
            what: What::List(self.settings.strip),
            side: goes(&Peeked::Column).unwrap_or(self.settings.list_side),
            small: !self.settings.column,
            size: places::column_width(self.settings.column_width, width, false),
            least: LEAST_COLUMN,
            share: None,
        };
        let panel = |(id, panel): (String, mods::Panel)| {
            let small = self.mods.kept(&id).small;
            let part = Peeked::Panel(id);
            let there = |side| self.mods.panel_there(part.panel()?, side_of_panel(side));
            let panel = goes(&part).map_or(Some(panel), there)?;
            let side = side_of(panel.side)?;
            let (size, least) = (f32::from(panel.size), f32::from(panel.side.within(0)));
            Some((part, Part { what: What::Other, side, small, size, least, share: None }))
        };
        let panels = self.mods.shown().into_iter().map(|(m, panel)| (m.id().to_owned(), panel)).filter_map(panel);
        let messages = goes(&Peeked::Messages).map(|side| self.talk_part_at(side)).or_else(|| self.talk_part());
        let messages = messages.map(|part| (Peeked::Messages, part));
        let all = std::iter::once((Peeked::Column, list)).chain(messages).chain(panels);
        let shared = |(one, part): (Peeked, Part)| {
            let share = self.settings.side_shares.get(&one.key()).copied();
            (one, Part { share, ..part })
        };
        all.map(shared).collect()
    }

    fn sides_of(&self, parts: Vec<(Peeked, Part)>, window: &Window) -> Sides {
        let (width, height) = (Self::width(window), Self::height(window));
        let all: Vec<Part> = parts.iter().map(|(_, part)| *part).collect();
        // How wide everything is does not depend on the line over the terminals, whose height does
        // depend on how wide it is.
        let head = rooms(&all, width, height, TITLE_HEIGHT).head.width;
        let top = TITLE_HEIGHT + self.band_in(head, window);
        let mut room = rooms(&all, width, height, top);
        let mut changes = None;
        if self.changes.is_some() {
            changes = column_at_right(&all, &room);
            if changes.is_some() {
                // The list stands where they were, so nothing of them is drawn or has the keyboard.
                for (part, stand) in all.iter().zip(&mut room.parts) {
                    if part.side == Side::Right && matches!(stand, Stand::Open(_)) {
                        *stand = Stand::NoRoom;
                    }
                }
            } else {
                // Where there is nothing wide enough at the right, the terminals give it room.
                let head = room.head;
                room = rooms(&all, width - LIST, height, top);
                room.head = head;
                changes = Some(Room { x: width - LIST, y: room.main.y, width: LIST, height: height - room.main.y });
            }
        }
        Sides { parts, rooms: room, changes }
    }

    /// Where a small part at the left or the right lies while it is looked at: beside its strip, so that
    /// from there the pointer reaches every other sign.
    pub fn beside_its_strip(&self, part: &Peeked, size: f32, window: &Window) -> Option<Room> {
        let sides = self.sides(window);
        let signs = sides.strip_of(part).filter(|signs| signs.side != Side::Bottom)?;
        let (strip, main) = (signs.room, sides.rooms.main);
        let at_left = signs.side == Side::Left;
        // What the list takes at its side has the strip in it.
        let with_list = if at_left { sides.rooms.head.x } else { self.list_from_right(window) };
        let strip_too = if with_list > 0. { 0. } else { strip.width };
        let width = size.min(self.main_width(window) - self.list_from_right(window) - strip_too - LEAST_BESIDE);
        let x = if at_left { strip.x + strip.width } else { strip.x - width };
        Some(Room { x, y: main.y, width, height: strip.y + strip.height - main.y })
    }

    /// Whether this window can keep a part open.
    pub fn has_room(&self, part: &Peeked, window: &Window) -> bool {
        self.sides_if(|one, it| it.small &= one != part, window).open(part).is_some()
    }

    /// Within what a part can be, at the side where it is.
    pub fn within(&self, part: &Peeked, size: f32) -> u16 {
        match part {
            Peeked::Column => size.round().clamp(LEAST_COLUMN, MOST_COLUMN) as u16,
            Peeked::Messages => Self::talk_within(size),
            Peeked::Panel(id) => {
                let side = self.mods.panel(id).map_or(mods::Side::Right, |panel| panel.side);
                side.within(size.round().max(0.) as u32)
            }
        }
    }

    // ---- the list ----

    /// Whether anything of the list is seen beside the terminals.
    pub fn list_is_seen(&self, window: &Window) -> bool {
        let sides = self.sides(window);
        sides.open(&Peeked::Column).is_some() || sides.strip_of(&Peeked::Column).is_some()
    }

    pub fn list_at_right(&self) -> bool {
        self.settings.list_side == Side::Right
    }

    /// Where a list at the right begins, from the right edge of the window: what lies over the
    /// terminals from that side stands beside it.
    pub fn list_from_right(&self, window: &Window) -> f32 {
        let sides = self.sides(window);
        let strip = || sides.strip_of(&Peeked::Column).map(|signs| signs.room);
        let room = sides.open(&Peeked::Column).or_else(strip).filter(|_| self.list_at_right());
        room.map_or(0., |room| Self::width(window) - room.x)
    }

    /// Whether the list has a place of its own beside the terminals.
    pub fn column_beside(&self, window: &Window) -> bool {
        self.sides(window).open(&Peeked::Column).is_some()
    }

    /// What is seen of the list while it is small.
    pub fn strip(&self, window: &Window) -> Option<Strip> {
        self.sides(window).strip_of(&Peeked::Column).map(|_| self.settings.strip)
    }

    /// Whether the open list covers terminals: it is looked at, or it was asked for in a window that
    /// has no room for it.
    pub fn column_covers(&self, window: &Window) -> bool {
        self.peeks_at(&Peeked::Column) || self.column_over && !self.has_room(&Peeked::Column, window)
    }

    /// How wide the open list is, whatever it lies over.
    pub fn column_width(&self, window: &Window) -> f32 {
        let beside = self.sides(window).open(&Peeked::Column).map(|room| room.width);
        beside.unwrap_or_else(|| {
            let over = !self.has_room(&Peeked::Column, window);
            places::column_width(self.settings.column_width, Self::width(window), over)
        })
    }

    /// Where the list is drawn: beside the terminals, open or small, or over them.
    pub fn column_room(&self, window: &Window) -> Room {
        let sides = self.sides(window);
        if let Some(room) = sides.open(&Peeked::Column) {
            return room;
        }
        let width = self.column_width(window);
        // It widens towards the terminals.
        let over = |from: Room| if self.list_at_right() { from.x + from.width - width } else { from.x };
        match sides.strip_of(&Peeked::Column).map(|signs| sides.split(signs).0) {
            Some(strip) if self.column_covers(window) => Room { x: over(strip), width, ..strip },
            Some(strip) => strip,
            None => {
                // At the right the title bar goes on above it.
                let y = if self.list_at_right() { sides.rooms.main.y } else { 0. };
                let window = Room { x: 0., y, width: Self::width(window), height: Self::height(window) - y };
                Room { x: over(window), width, ..window }
            }
        }
    }

    // ---- what the sides leave ----

    /// Where the title bar begins.
    pub fn side_width(&self, window: &Window) -> f32 {
        self.sides(window).rooms.head.x
    }

    /// Of the title bar.
    pub fn main_width(&self, window: &Window) -> f32 {
        self.sides(window).rooms.head.width
    }
}
