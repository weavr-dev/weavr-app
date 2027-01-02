//! The lines that give terminals another size: between two panes, at the edge of a side and at the
//! edge of a mod's panel above them. While one is pulled only the line moves. Where it stands, and what
//! letting go there would change, is worked out on a copy of what is there at that moment.
use gpui::{
    AnyElement, Bounds, Context, Div, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Window, div, point, prelude::*,
    px, size,
};
use weavr_app_model::design::Room;
use weavr_app_model::panes;
use weavr_app_model::places::column_width;
use weavr_app_model::sides::{self, Part};
use weavr_app_model::theme::Theme;
use weavr_types::{Layout, PaneNode, SplitDir, Tab};

use super::mods_panel::Docked;
use super::moving::Grip;
use super::peek::Peeked;
use super::shell::{Shell, at};
use super::style::{c, theme, u};

/// Which line it is.
pub enum Line {
    /// Between two panes.
    Border(Border),
    /// The edge of a side, with every open part there.
    Side(sides::Side),
    /// Between two parts that share a side: the one before it and the one after it.
    Between(Peeked, Peeked),
    /// The edge of the list while it covers terminals.
    Column,
    /// The edge of a mod's panel above the terminals.
    Panel(String),
}

/// A line between two panes, as long as its tab is divided as it was.
pub struct Border {
    project: String,
    divided: PaneNode,
    /// Among the lines of the tab.
    place: usize,
}

/// A line in hand.
pub struct Pulled {
    line: Line,
    /// Where it was taken, which can be a little beside it.
    from: Point<Pixels>,
    pub at: Point<Pixels>,
}

enum Change {
    Layout(Layout),
    Sizes(Vec<(Peeked, u16)>),
    Shares([(Peeked, u16); 2]),
}

struct Outcome {
    /// Where the line stands, one pixel wide, in the window.
    line: Bounds<Pixels>,
    /// `None`: it stands where it stood.
    change: Option<Change>,
}

impl Shell {
    pub fn hold_line(&mut self, line: Line, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.drag = Some(Grip::Line(Pulled { line, from: at, at }));
        cx.notify();
    }

    /// The line at this place among those of the tab in front.
    pub fn border_at(&self, place: usize) -> Option<Line> {
        let open = self.open.as_ref()?;
        let divided = panes::divided(open.layout.active()?);
        Some(Line::Border(Border { project: open.key.clone(), divided, place }))
    }

    /// Before the window is drawn: nobody holds a line that is gone, as after its pane was closed
    /// elsewhere.
    pub fn mind_line(&mut self, window: &Window) {
        if let Some(Grip::Line(pulled)) = &self.drag
            && self.outcome(pulled, window).is_none()
        {
            self.drag = None;
        }
    }

    /// The button was let go: once, and only if something is different then.
    pub fn put_line(&mut self, pulled: &Pulled, window: &mut Window, cx: &mut Context<Self>) {
        match self.outcome(pulled, window).and_then(|outcome| outcome.change) {
            Some(Change::Layout(layout)) => {
                if let Some(open) = &mut self.open {
                    open.layout = layout;
                }
                self.save_layout(window, cx);
            }
            Some(Change::Sizes(of)) => self.keep_sizes(of.into_iter().map(|(part, size)| (part, Some(size))), cx),
            Some(Change::Shares(of)) => {
                self.settings.side_shares.extend(of.map(|(part, share)| (part.key(), share)));
                self.save_settings(cx);
            }
            None => {}
        }
    }

    /// `None`: the line is gone.
    fn outcome(&self, pulled: &Pulled, window: &Window) -> Option<Outcome> {
        let to = (pulled.at != pulled.from).then_some(pulled.at);
        match &pulled.line {
            Line::Border(border) => self.border_to(border, to, window),
            Line::Side(side) => self.side_to(*side, to, window),
            Line::Between(first, second) => self.between_to(first, second, to, window),
            Line::Column => self.column_to(to, window),
            Line::Panel(id) => self.panel_to(id, to, window),
        }
    }

    fn border_to(&self, border: &Border, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let open = self.open.as_ref().filter(|open| open.key == border.project && self.alone.is_none())?;
        let area = self.panes_area(window);
        let line_in = |tab: &Tab| panes::borders(tab, area).get(border.place).copied();
        let tab = open.layout.active().filter(|tab| panes::divided(tab) == border.divided)?;
        let (dir, before) = line_in(tab)?;
        let corner = self.panes_corner(window);
        let mut layout = open.layout.clone();
        if let Some(to) = to {
            let whole = |length: Pixels| f32::from(length).clamp(0., 60_000.) as u16;
            let (x, y) = (whole(to.x - corner.x), whole(to.y - corner.y));
            layout.drag_split(&panes::split_of(tab, area, border.place)?, x, y);
        }
        let (_, after) = line_in(layout.active()?)?;
        let stays = match dir {
            SplitDir::SideBySide => after.x == before.x,
            SplitDir::Stacked => after.y == before.y,
        };
        Some(Outcome { line: at(after) + corner, change: (!stays).then_some(Change::Layout(layout)) })
    }

    /// The edge of the list while it covers terminals.
    fn column_to(&self, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        if !self.column_covers(window) {
            return None;
        }
        let (scale, list) = (Self::scale(window), self.column_room(window));
        let over = !self.has_room(&Peeked::Column, window);
        let whole = |length: f32| length.round().clamp(1., 60_000.) as u16;
        // How wide it is with its edge there. The other one stays.
        let to_edge = |x: f32| if self.list_at_right() { list.x + list.width - x } else { x - list.x };
        let pulled =
            |to: Point<Pixels>| column_width(Some(whole(to_edge(f32::from(to.x) / scale))), Self::width_of_parts(window), over);
        let after = to.map_or(list.width, pulled);
        let one = 1. / scale;
        let x = if self.list_at_right() { list.x + list.width - after } else { list.x + after - one };
        let edge = Room { x, width: one, ..list };
        let change = (after != list.width).then(|| Change::Sizes(vec![(Peeked::Column, whole(after))]));
        Some(Outcome { line: in_window(edge, scale), change })
    }

    /// The edge of a side: every open part there gets the size, within what each can be.
    fn side_to(&self, side: sides::Side, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let (scale, sides) = (Self::scale(window), self.sides(window));
        let before = sides.room_at(side)?;
        let one = 1. / scale;
        let thick = |room: Room| if side == sides::Side::Bottom { room.height } else { room.width };
        let asked = to.map(|to| {
            let (x, y) = (f32::from(to.x) / scale, f32::from(to.y) / scale);
            match side {
                sides::Side::Left => x - before.x,
                sides::Side::Right => before.x + before.width - x,
                sides::Side::Bottom => before.y + before.height - y,
            }
        });
        let of: Vec<(Peeked, u16)> = asked
            .map_or(Vec::new(), |size| sides.open_at(side).map(|(part, _)| (part.clone(), self.within(part, size))).collect());
        let sized = |part: &Peeked, it: &mut Part| {
            if let Some((_, size)) = of.iter().find(|(one, _)| one == part) {
                it.size = f32::from(*size);
            }
        };
        // As far as there is room for it.
        let after = self.sides_if(sized, window).room_at(side)?;
        let edge = match side {
            sides::Side::Left => Room { x: after.x + after.width - one, width: one, ..after },
            sides::Side::Right => Room { width: one, ..after },
            sides::Side::Bottom => Room { height: one, ..after },
        };
        let most = thick(after) as u16;
        let of = of.into_iter().map(|(part, size)| (part, size.min(most))).collect();
        let change = (thick(after) != thick(before)).then_some(Change::Sizes(of));
        Some(Outcome { line: in_window(edge, scale), change })
    }

    /// The line between two parts at one side: what one gets the other gives, and no terminal has
    /// another size by it.
    fn between_to(&self, first: &Peeked, second: &Peeked, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let (scale, sides) = (Self::scale(window), self.sides(window));
        let (a, b) = (sides.open(first)?, sides.open(second)?);
        let below = sides.side_of(first)? != sides::Side::Bottom;
        let apart = if below { b.y - a.y - a.height } else { b.x - a.x - a.width };
        if sides.side_of(second) != sides.side_of(first) || apart.abs() >= 1. {
            return None;
        }
        let asked = to.and_then(|to| {
            let (x, y) = (f32::from(to.x) / scale, f32::from(to.y) / scale);
            let (long, at) = if below { (a.height + b.height, y - a.y) } else { (a.width + b.width, x - a.x) };
            sides.shares_at(first, second, long, at)
        });
        let shared = |part: &Peeked, it: &mut Part| {
            if let Some((one, other)) = asked {
                it.share = if part == first {
                    Some(one)
                } else if part == second {
                    Some(other)
                } else {
                    it.share
                };
            }
        };
        let after = self.sides_if(shared, window).open(second)?;
        let one = 1. / scale;
        let line = if below { Room { height: one, ..after } } else { Room { width: one, ..after } };
        let change = asked.filter(|_| after != b).map(|(x, y)| Change::Shares([(first.clone(), x), (second.clone(), y)]));
        Some(Outcome { line: in_window(line, scale), change })
    }

    /// What takes the lines between parts that share a side.
    pub fn draw_between(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sides = self.sides(window);
        let mut out = Vec::new();
        for side in [sides::Side::Left, sides::Side::Right, sides::Side::Bottom] {
            let open: Vec<_> = sides.open_at(side).collect();
            for pair in open.windows(2) {
                let [(first, _), (second, room)] = pair else { continue };
                let (first, second) = ((*first).clone(), (*second).clone());
                let name = SharedString::from(format!("line over {}", second.key()));
                let grip = div().id(name.clone()).debug_selector(|| name.to_string()).absolute().occlude();
                let grip = match side {
                    sides::Side::Bottom => {
                        grip.left(u(room.x)).ml(px(-3.)).w(px(7.)).top(u(room.y)).h(u(room.height)).cursor_col_resize()
                    }
                    _ => grip.top(u(room.y)).mt(px(-3.)).h(px(7.)).left(u(room.x)).w(u(room.width)).cursor_row_resize(),
                };
                let grip = grip.hover(|d| d.bg(c(theme(cx).accent).opacity(0.5))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        let line = Line::Between(first.clone(), second.clone());
                        if ev.click_count == 2 {
                            this.forget_size(&line, window, cx);
                        } else {
                            this.hold_line(line, ev.position, cx);
                        }
                    }),
                );
                out.push(grip.into_any_element());
            }
        }
        out
    }

    /// The edge of a panel above the terminals.
    fn panel_to(&self, id: &str, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let scale = Self::scale(window);
        let room_of = |docked: Vec<Docked>| Some(docked.into_iter().find(|docked| docked.id == id)?.room);
        let before = room_of(self.tops(None, window).0)?;
        let part = Peeked::Panel(id.to_owned());
        let asked = to.map(|to| self.within(&part, f32::from(to.y) / scale - before.y));
        let after = match asked {
            Some(size) => room_of(self.tops(Some((id, size)), window).0)?,
            None => before,
        };
        let one = 1. / scale;
        let change = asked.filter(|_| after != before).map(|size| Change::Sizes(vec![(part, size)]));
        Some(Outcome { line: in_window(Room { y: after.y + after.height - one, height: one, ..after }, scale), change })
    }

    /// Pressed twice: what has its size by this line is as at first.
    pub fn forget_size(&mut self, line: &Line, window: &Window, cx: &mut Context<Self>) {
        if let Line::Between(first, second) = line {
            for part in [first, second] {
                self.settings.side_shares.remove(&part.key());
            }
            self.save_settings(cx);
            return cx.notify();
        }
        let of = match line {
            Line::Side(side) => self.sides(window).open_at(*side).map(|(part, _)| part.clone()).collect(),
            Line::Column => vec![Peeked::Column],
            Line::Panel(id) => vec![Peeked::Panel(id.clone())],
            Line::Border(_) | Line::Between(..) => Vec::new(),
        };
        self.keep_sizes(of.into_iter().map(|part| (part, None)), cx);
    }

    fn keep_sizes(&mut self, sizes: impl Iterator<Item = (Peeked, Option<u16>)>, cx: &mut Context<Self>) {
        let (mut list, mut panels) = (false, false);
        for (part, size) in sizes {
            match part {
                Peeked::Column => (self.settings.column_width, list) = (size, true),
                Peeked::Messages => (self.settings.talk_width, list) = (size, true),
                Peeked::Panel(id) => (self.mods.decided.mods.entry(id).or_default().size, panels) = (size, true),
            }
        }
        if list {
            self.save_settings(cx);
        }
        if panels {
            self.keep_decisions(cx);
        }
    }

    /// From where the places of the panes are measured, in the window.
    pub fn panes_corner(&self, window: &Window) -> Point<Pixels> {
        let room = self.dock(window).1;
        point(px(room.x), px(room.y)) * Self::scale(window)
    }

    /// The line itself, and whether it stands upright.
    pub fn draw_line(&self, pulled: &Pulled, t: &Theme, window: &Window) -> Option<(Div, bool)> {
        let line = self.outcome(pulled, window)?.line;
        let upright = line.size.height > line.size.width;
        // Whatever a program has painted beside it, one of the two is seen: the line or its rim.
        let around = |by: Pixels, colour: u32| {
            let (beside, below) = if upright { (by, px(0.)) } else { (px(0.), by) };
            let place = div().absolute().left(line.left() - beside).top(line.top() - below);
            place.w(line.size.width + beside * 2.).h(line.size.height + below * 2.).bg(c(colour))
        };
        let thick = around(px(1.), t.accent).debug_selector(|| "held line".into());
        Some((div().child(around(px(2.), t.screen)).child(thick), upright))
    }
}

pub fn in_window(room: Room, scale: f32) -> Bounds<Pixels> {
    let whole = |length: f32| px(length * scale);
    Bounds::new(point(whole(room.x), whole(room.y)), size(whole(room.width), whole(room.height)))
}
