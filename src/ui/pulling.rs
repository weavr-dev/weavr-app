//! The lines that give terminals another size: between two panes, at the edge of the list and at
//! the edge of a mod's panel. While one is pulled only the line moves. Where it stands, and what
//! letting go there would change, is worked out on a copy of what is there at that moment.
use gpui::{Bounds, Context, Div, Pixels, Point, Window, div, point, prelude::*, px, size};
use weavr_app_model::design::Room;
use weavr_app_model::mods::Side;
use weavr_app_model::panes;
use weavr_app_model::places::column_width;
use weavr_app_model::theme::Theme;
use weavr_types::{Layout, PaneNode, SplitDir, Tab};

use super::moving::Grip;
use super::peek::Peeked;
use super::shell::{Shell, TITLE_HEIGHT, at};
use super::style::c;

/// Which line it is.
pub enum Line {
    /// Between two panes.
    Border(Border),
    /// The edge of the list.
    Column,
    /// The edge of a mod's panel.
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
    Column(u16),
    Panel(String, u16),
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
            Some(Change::Column(width)) => {
                self.settings.column_width = Some(width);
                self.save_settings(cx);
            }
            Some(Change::Panel(id, size)) => {
                self.mods.decided.mods.entry(id).or_default().size = Some(size);
                self.keep_decisions(cx);
            }
            None => {}
        }
    }

    /// `None`: the line is gone.
    fn outcome(&self, pulled: &Pulled, window: &Window) -> Option<Outcome> {
        let to = (pulled.at != pulled.from).then_some(pulled.at);
        match &pulled.line {
            Line::Border(border) => self.border_to(border, to, window),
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

    fn column_to(&self, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let (scale, narrow) = (Self::scale(window), Self::narrow(window));
        if !(self.column_beside(window) || self.peeks_at(&Peeked::Column) || narrow && self.column_over) {
            return None;
        }
        let whole = |length: f32| length.round().clamp(1., 60_000.) as u16;
        let before = self.column_width(window);
        let pulled = |to: Point<Pixels>| column_width(Some(whole(f32::from(to.x) / scale)), Self::width(window), narrow);
        let after = to.map_or(before, pulled);
        let line = Bounds::new(point(px(after * scale - 1.), px(0.)), size(px(1.), window.viewport_size().height));
        Some(Outcome { line, change: (after != before).then(|| Change::Column(whole(after))) })
    }

    fn panel_to(&self, id: &str, to: Option<Point<Pixels>>, window: &Window) -> Option<Outcome> {
        let (scale, corner) = (Self::scale(window), self.corner(window));
        let before = self.dock(window).0.into_iter().find(|docked| docked.id == id)?;
        let Room { x, y, width, height } = before.room;
        let size_at = |to: Point<Pixels>| {
            let to = (to - corner) / scale;
            let (to_x, to_y) = (f32::from(to.x), f32::from(to.y));
            let size = match before.side {
                Side::Left => to_x - x,
                Side::Right => x + width - to_x,
                Side::Top => to_y - y,
                Side::Bottom | Side::Window => y + height - to_y,
            };
            before.side.within(size.max(0.) as u32)
        };
        let asked = to.map(size_at);
        // As far as there is room for it, beside the other panels.
        let room = match asked {
            Some(size) => self.dock_as(Some((id, size)), window).0.into_iter().find(|docked| docked.id == id)?.room,
            None => before.room,
        };
        let one = 1. / scale;
        let edge = match before.side {
            Side::Left => Room { x: room.x + room.width - one, width: one, ..room },
            Side::Right => Room { width: one, ..room },
            Side::Top => Room { y: room.y + room.height - one, height: one, ..room },
            Side::Bottom | Side::Window => Room { height: one, ..room },
        };
        let whole = |length: f32| px(length * scale);
        let place = corner + point(whole(edge.x), whole(edge.y));
        let change = asked.filter(|_| room != before.room).map(|size| Change::Panel(id.to_owned(), size));
        Some(Outcome { line: Bounds::new(place, size(whole(edge.width), whole(edge.height))), change })
    }

    /// From where the rooms of panels and terminals are measured, in the window.
    fn corner(&self, window: &Window) -> Point<Pixels> {
        let top = TITLE_HEIGHT + self.band_height(window);
        point(px(self.side_width(window)), px(top)) * Self::scale(window)
    }

    /// From where the places of the panes are measured, in the window.
    pub fn panes_corner(&self, window: &Window) -> Point<Pixels> {
        let room = self.dock(window).1;
        self.corner(window) + point(px(room.x), px(room.y)) * Self::scale(window)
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
