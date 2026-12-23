//! What a person takes hold of with the mouse: the lines between the parts of the window, and
//! tabs, terminals and workspaces that go to another place. The same moves without the mouse are
//! here too.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Context, Deferred, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Window, deferred, div, point,
    prelude::*, px,
};
use weavr_app_model::keymap::Side;
use weavr_app_model::places::{gap, landing, moved};
use weavr_app_model::tree::{Ended, Project, Row, Terminal};
use weavr_client::Request;
use weavr_types::{SplitHandle, workspace_key};

use super::closing::Spot;
use super::parts::cut;
use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{c, t, theme, u};

/// From this contract on the service keeps the places of workspaces.
const KEEPS_PLACES: u32 = 5;
/// A press that moves less is still a click.
const A_CLICK: f32 = 5.;
/// So far beside its row a thing can still be let go.
const BESIDE: f32 = 40.;
/// Near an end of a long row it is scrolled, a little with every step.
const STEP: Duration = Duration::from_millis(16);
const NEAR: f32 = 24.;

pub enum Grip {
    /// Between two panes.
    Border(SplitHandle),
    /// The edge of the column, and the width that was chosen before.
    Column(Option<u16>),
    /// The line over the team's part, and the height that was chosen before.
    Shares(Option<u16>),
    Thing(Carry),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    Tab(Spot),
    /// The rows of the column that stand for this tab.
    Row(Spot),
    Project(String),
}

pub struct Carry {
    pub thing: Thing,
    name: SharedString,
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// It was moved far enough: from now on this is no click.
    going: bool,
}

/// Places that the service has not told back yet.
pub struct Order {
    paths: Vec<PathBuf>,
    /// So many looks may still be from before; `None` while the service has not answered.
    looks: Option<u8>,
}

/// Where a thing can go: the place it would take, and where it begins and ends along the row.
struct Slot {
    place: usize,
    from: f32,
    to: f32,
}

impl Shell {
    // ---- with the mouse ----

    /// A press on something that can be moved. Until the mouse goes further it is a click.
    pub fn take(&mut self, thing: Thing, name: impl Into<SharedString>, at: Point<Pixels>) {
        self.drag = Some(Grip::Thing(Carry { thing, name: name.into(), from: at, at, going: false }));
    }

    pub fn is_carried(&self, thing: &Thing) -> bool {
        matches!(&self.drag, Some(Grip::Thing(carry)) if carry.going && carry.thing == *thing)
    }

    /// Whether a row of this project goes with what is carried.
    pub fn goes_along(&self, thing: Option<&Thing>, project: &str) -> bool {
        thing.is_some_and(|thing| self.is_carried(thing)) || self.is_carried(&Thing::Project(project.to_owned()))
    }

    /// The mouse moved with something in hand.
    pub fn pull(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            // It was let go where the window did not see it.
            if !matches!(self.drag, Some(Grip::Thing(_))) {
                return self.put_down(window, cx);
            }
            self.drop_it(cx);
            return;
        }
        let scale = Self::scale(window);
        let whole = |length: f32| length.round().clamp(1., 60_000.) as u16;
        match &mut self.drag {
            Some(Grip::Border(_)) => return self.drag_to(ev.position, window, cx),
            Some(Grip::Column(_)) => {
                self.settings.column_width = Some(whole(f32::from(ev.position.x) / scale));
                self.settings.column_width = Some(whole(self.column_width(window)));
            }
            Some(Grip::Shares(_)) => {
                let height = self.list_bottom(window) - f32::from(ev.position.y) / scale;
                self.settings.shares_height = Some(whole(height));
                self.settings.shares_height = Some(whole(self.shares_height(window)));
            }
            Some(Grip::Thing(carry)) => {
                carry.at = ev.position;
                let way = carry.at - carry.from;
                if !carry.going && f32::from(way.x).hypot(f32::from(way.y)) >= A_CLICK {
                    carry.going = true;
                    self.scroll_at_the_ends(window, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    /// The button was let go.
    pub fn put_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(Grip::Border(_)) => self.save_layout(window, cx),
            Some(Grip::Column(_) | Grip::Shares(_)) => self.save_settings(cx),
            Some(Grip::Thing(carry)) if carry.going => {
                if let Some((from, to)) = self.goes_to(&carry, window).filter(|(from, to)| from != to) {
                    match &carry.thing {
                        Thing::Tab(_) | Thing::Row(..) => self.put_tab(from, to, window, cx),
                        Thing::Project(key) => self.put_project(key, to, window, cx),
                    }
                }
            }
            Some(Grip::Thing(_)) | None => return,
        }
        cx.notify();
    }

    /// Everything is again as it was before the press; `false` if there was nothing in hand that
    /// this is for.
    pub fn drop_it(&mut self, cx: &mut Context<Self>) -> bool {
        match self.drag.take() {
            Some(Grip::Column(before)) => self.settings.column_width = before,
            Some(Grip::Shares(before)) => self.settings.shares_height = before,
            Some(Grip::Thing(carry)) if carry.going => {}
            other => {
                self.drag = other.filter(|grip| !matches!(grip, Grip::Thing(_)));
                return false;
            }
        }
        cx.notify();
        true
    }

    fn slots(&self, thing: &Thing) -> Vec<Slot> {
        match thing {
            Thing::Tab(_) => {
                let count = self.open.as_ref().map_or(0, |o| o.layout.tabs.len());
                let moved = self.tabs.offset().x;
                let one = |place| {
                    let b = self.tabs.bounds_for_item(place)?;
                    Some(Slot { place, from: f32::from(b.left() + moved), to: f32::from(b.right() + moved) })
                };
                (0..count).filter_map(one).collect()
            }
            Thing::Row(..) | Thing::Project(_) => {
                let rows = self.tree_rows();
                let moved = self.tree_scroll.offset().y;
                let of_projects = matches!(thing, Thing::Project(_));
                let mut slots: Vec<Slot> = Vec::new();
                let mut projects = 0;
                // What is below a row belongs to it.
                let mut open = false;
                for (i, row) in rows.iter().enumerate() {
                    let Some(b) = self.tree_scroll.bounds_for_item(i) else { break };
                    let (from, to) = (f32::from(b.top() + moved), f32::from(b.bottom() + moved));
                    let place = match row {
                        Row::Project { .. } if of_projects => {
                            projects += 1;
                            Some(projects - 1)
                        }
                        Row::Terminal(Terminal { tab: Some(tab), .. }) | Row::Ended(Ended { tab: Some(tab), .. })
                            if !of_projects =>
                        {
                            Some(*tab)
                        }
                        Row::Child { .. } => None,
                        Row::TeamShares { .. } => break,
                        _ => {
                            open &= of_projects;
                            None
                        }
                    };
                    match (place, slots.last_mut()) {
                        (Some(place), Some(last)) if last.place == place => last.to = to,
                        (Some(place), _) => {
                            slots.push(Slot { place, from, to });
                            open = true;
                        }
                        (None, Some(last)) if open => last.to = to,
                        _ => {}
                    }
                }
                slots
            }
        }
    }

    /// The gap a thing would fall into.
    fn gap_for(&self, carry: &Carry, slots: &[Slot], window: &Window) -> Option<usize> {
        let scale = Self::scale(window);
        let (x, y) = (f32::from(carry.at.x), f32::from(carry.at.y));
        let along = match carry.thing {
            Thing::Tab(_) if y <= (TITLE_HEIGHT + BESIDE) * scale => x,
            Thing::Row(..) | Thing::Project(_) if x <= (self.column_width(window) + BESIDE) * scale => y,
            _ => return None,
        };
        let middles: Vec<f32> = slots.iter().map(|slot| (slot.from + slot.to) / 2.).collect();
        Some(gap(&middles, along))
    }

    /// From which place to which.
    fn goes_to(&self, carry: &Carry, window: &Window) -> Option<(usize, usize)> {
        let slots = self.slots(&carry.thing);
        let gap = self.gap_for(carry, &slots, window)?;
        let from = match &carry.thing {
            Thing::Tab(spot) | Thing::Row(spot) => self.tab_at(spot)?,
            Thing::Project(key) => self.shown_projects().iter().position(|p| p.key == *key)?,
        };
        let before = slots.get(gap).map_or(slots.last()?.place + 1, |slot| slot.place);
        Some((from, landing(from, before)))
    }

    /// Over everything while something is carried: nothing below it is pointed at.
    pub fn draw_carried(&self, window: &Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let t_ = theme(cx);
        let layer = div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| this.pull(ev, window, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.put_down(window, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.put_down(window, cx)));
        let layer = match self.drag.as_ref()? {
            Grip::Column(_) => layer.cursor_col_resize(),
            Grip::Shares(_) => layer.cursor_row_resize(),
            Grip::Thing(carry) if carry.going => {
                let goes = self.goes_to(carry, window).is_some_and(|(from, to)| from != to);
                let slots = self.slots(&carry.thing);
                let gap = self.gap_for(carry, &slots, window).filter(|_| goes);
                let place = gap.and_then(|gap| slots.get(gap).map(|s| s.from).or(slots.last().map(|s| s.to)));
                let scale = Self::scale(window);
                let mark = place.map(|along| {
                    let mark = div().absolute().bg(c(t_.accent)).rounded(u(2.)).debug_selector(|| "drop mark".into());
                    match carry.thing {
                        Thing::Tab(_) => mark
                            .left(px((along - 2.5 * scale).max(f32::from(self.tabs.bounds().left()))))
                            .top(u(5.))
                            .w(u(3.))
                            .h(u(TITLE_HEIGHT - 6.)),
                        _ => {
                            let left = if matches!(carry.thing, Thing::Row(..)) { 26. } else { 8. };
                            let width = self.column_width(window) - left - 8.;
                            mark.top(px(along - 1.5 * scale)).left(u(left)).h(u(3.)).w(u(width))
                        }
                    }
                });
                let name = div()
                    .absolute()
                    .left(carry.at.x + px(12.))
                    .top(carry.at.y + px(14.))
                    .max_w(u(240.))
                    .px(u(10.))
                    .py(u(4.))
                    .bg(c(t_.raised))
                    .border_1()
                    .border_color(c(t_.accent))
                    .rounded(u(5.))
                    .shadow_md()
                    .child(cut(carry.name.clone()));
                layer.cursor_grabbing().children(mark).child(name)
            }
            _ => return None,
        };
        Some(deferred(layer).with_priority(3))
    }

    /// A row that is longer than its place goes on while something is held at its end.
    fn scroll_at_the_ends(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let goes_on = this.update_in(cx, |this, _, cx| {
                    let Some(Grip::Thing(carry)) = &this.drag else { return false };
                    let row = if matches!(carry.thing, Thing::Tab(_)) { &this.tabs } else { &this.tree_scroll };
                    let (place, offset, most) = (row.bounds(), row.offset(), row.max_offset());
                    let by = |at: Pixels, from: Pixels, to: Pixels| match () {
                        () if at < from + px(NEAR) => px(6.),
                        () if at > to - px(NEAR) => px(-6.),
                        () => px(0.),
                    };
                    let next = if matches!(carry.thing, Thing::Tab(_)) {
                        point((offset.x + by(carry.at.x, place.left(), place.right())).clamp(-most.x, px(0.)), offset.y)
                    } else {
                        point(offset.x, (offset.y + by(carry.at.y, place.top(), place.bottom())).clamp(-most.y, px(0.)))
                    };
                    if next != offset {
                        row.set_offset(next);
                        cx.notify();
                    }
                    true
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    // ---- without it ----

    /// Puts a tab of the open project to another place; the one in front stays in front.
    pub fn put_tab(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut().filter(|open| from != to && from.max(to) < open.layout.tabs.len()) else { return };
        open.layout.move_tab(from, to);
        if open.layout.active_tab == to {
            self.tab_in_sight.set(None);
        }
        self.save_layout(window, cx);
    }

    /// Where a tab comes to that is moved one place; `None` at the end.
    pub fn beside_tab(&self, at: usize, side: Side) -> Option<usize> {
        let count = self.open.as_ref()?.layout.tabs.len();
        beside(at, side).filter(|to| *to < count)
    }

    pub fn beside_project(&self, key: &str, side: Side) -> Option<usize> {
        let shown = self.shown_projects();
        // The folder of a terminal alone has no place that could be kept.
        self.look.workspaces.iter().find(|w| workspace_key(&w.path) == key)?;
        beside(shown.iter().position(|p| p.key == key)?, side).filter(|to| *to < shown.len())
    }

    pub fn move_project(&mut self, path: &Path, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let key = workspace_key(path);
        if let Some(to) = self.beside_project(&key, side) {
            self.put_project(&key, to, window, cx);
        }
    }

    /// The workspaces from top to bottom, with folders that only have terminals.
    fn shown_projects(&self) -> Vec<Project> {
        let one = |row| match row {
            Row::Project { project, .. } => Some(project),
            _ => None,
        };
        self.tree_rows().into_iter().filter_map(one).collect()
    }

    /// Puts a workspace to another place in the column. It is there at once, and the service keeps
    /// the places of all.
    pub fn put_project(&mut self, key: &str, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.look.contract < KEEPS_PLACES {
            return self.say(t(cx, "refused.older"), None, true, cx);
        }
        let shown = self.shown_projects();
        let Some(from) = shown.iter().position(|p| p.key == key).filter(|from| *from != to) else { return };
        let stored = |p: &Project| self.look.workspaces.iter().find(|w| workspace_key(&w.path) == p.key).map(|w| w.path.clone());
        let paths: Vec<PathBuf> = moved(&shown, from, to).iter().filter_map(stored).collect();
        let before: Vec<_> = self.look.workspaces.iter().map(|w| (w.path.clone(), w.place)).collect();
        self.order = Some(Order { paths: paths.clone(), looks: None });
        self.keep_order();
        self.try_ask(Request::OrderWorkspaces { paths: paths.clone() }, window, cx, move |this, reply, _, cx| {
            // Another move may have come after it.
            let Some(order) = this.order.as_mut().filter(|order| order.paths == paths) else { return };
            match reply {
                Ok(_) => order.looks = Some(2),
                Err(code) => {
                    this.order = None;
                    for w in &mut this.look.workspaces {
                        w.place = before.iter().find(|(path, _)| *path == w.path).and_then(|(_, place)| *place);
                    }
                    this.say_refusal(&code, cx);
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    /// What a person moved stays there until the service says so too.
    pub fn keep_order(&mut self) {
        let Some(order) = &mut self.order else { return };
        let place = |path: &PathBuf| order.paths.iter().position(|p| p == path).and_then(|at| u32::try_from(at).ok());
        let told = self.look.workspaces.iter().all(|w| w.place == place(&w.path));
        match order.looks {
            Some(_) if told => return self.order = None,
            Some(0) => return self.order = None,
            Some(looks) => order.looks = Some(looks - 1),
            None => {}
        }
        for w in &mut self.look.workspaces {
            w.place = order.paths.iter().position(|p| *p == w.path).and_then(|at| u32::try_from(at).ok());
        }
    }
}

fn beside(at: usize, side: Side) -> Option<usize> {
    match side {
        Side::Left | Side::Up => at.checked_sub(1),
        Side::Right | Side::Down => Some(at + 1),
    }
}
