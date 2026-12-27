//! What a person takes hold of with the mouse: the lines between the parts of the window, and
//! tabs, terminals and workspaces that go to another place. The same moves without the mouse are
//! here too.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    ClickEvent, Context, Deferred, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString,
    Window, deferred, div, point, prelude::*, px,
};
use weavr_app_model::drop_place::{Held, Landing, Place, Refusal};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::moved::Moved;
use weavr_app_model::panes;
use weavr_app_model::places::{gap, landing, moved, shares_pulled};
use weavr_app_model::tree::{Ended, Project, Row, Terminal};
use weavr_client::Request;
use weavr_types::{PaneId, Panes, workspace_key};

use super::closing::Spot;
use super::parts::{cut, small};
use super::pulling::Pulled;
use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{c, t, tf, theme, u};

/// From this contract on the service keeps the places of workspaces.
const KEEPS_PLACES: u32 = 5;
/// A press that moves less is still a click.
const A_CLICK: f32 = 5.;
/// So far beside its row a thing can still be let go.
const BESIDE: f32 = 40.;
/// So much of the first workspace's heading still means the top of the list, while nothing is
/// pinned there.
const TOP: f32 = 10.;
/// Near an end of a long row it is scrolled, a little with every step.
const STEP: Duration = Duration::from_millis(16);
const NEAR: f32 = 24.;

pub enum Grip {
    /// A line that gives terminals another size once it is let go.
    Line(Pulled),
    /// The line over the team's part, the height that was chosen before, and how far below the line
    /// it was taken.
    Shares(Option<u16>, f32),
    Thing(Carry),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    Tab(Spot),
    /// The rows of the column that stand for this tab.
    Row(Spot),
    /// A terminal alone, by its id: one that is pinned, or that has no tab here.
    Terminal(String),
    Project(String),
}

#[derive(Clone)]
pub struct Carry {
    pub thing: Thing,
    /// The terminal whose row was taken: it can go to the pinned ones.
    terminal: Option<String>,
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

/// What letting go does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goal {
    /// From which place to which.
    Move(usize, usize),
    /// To this place among the pinned ones.
    Pin(usize),
    Unpin,
}

impl Shell {
    // ---- the sizes of terminals ----

    /// Whether something is held that no terminal may notice before it is let go. Whatever else
    /// moves meanwhile, also the window's own edge, every program keeps the size it has.
    pub fn holds_sizes(&self) -> bool {
        matches!(self.drag, Some(Grip::Line(_)))
    }

    /// With every frame, before the terminals get their places. It follows from what is in hand at
    /// that moment, so no way of letting go can forget to end it.
    pub fn tell_sizes_held(&self, cx: &mut Context<Self>) {
        let held = self.holds_sizes();
        for (view, _) in self.views.values() {
            view.update(cx, |view, _| view.sizes_held = held);
        }
    }

    // ---- with the mouse ----

    /// A press on the name of a tab or a workspace. It is taken with it, if it `moves`, but not
    /// with the second of two presses: that one changes the name.
    pub fn press_name(&mut self, thing: &Thing, name: &str, moves: bool, ev: &MouseDownEvent) {
        if ev.click_count > 1 {
            return;
        }
        self.clicked = Some(thing.clone());
        if moves {
            self.take(thing.clone(), name.to_owned(), ev.position);
        }
    }

    /// Whether this is the second click on that thing. After the first one another may have come to
    /// its place.
    pub fn is_second_click(&self, thing: &Thing, ev: &ClickEvent) -> bool {
        ev.click_count() == 2 && self.clicked.as_ref() == Some(thing)
    }

    /// A press on something that can be moved. Until the mouse goes further it is a click.
    pub fn take(&mut self, thing: Thing, name: impl Into<SharedString>, at: Point<Pixels>) {
        self.drag = Some(Grip::Thing(Carry { thing, terminal: None, name: name.into(), from: at, at, going: false }));
    }

    /// The same for the row of a terminal in the column.
    pub fn take_row(&mut self, id: String, thing: Thing, name: impl Into<SharedString>, at: Point<Pixels>) {
        self.drag = Some(Grip::Thing(Carry { thing, terminal: Some(id), name: name.into(), from: at, at, going: false }));
    }

    pub fn is_carried(&self, thing: &Thing) -> bool {
        matches!(&self.drag, Some(Grip::Thing(carry)) if carry.going && carry.thing == *thing)
    }

    /// Whether the row of this terminal goes with what is carried: its tab, or its project where
    /// it stands below that.
    pub fn goes_along(&self, thing: &Thing, project: &str, pinned: bool) -> bool {
        self.is_carried(thing) || !pinned && self.is_carried(&Thing::Project(project.to_owned()))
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
        match &mut self.drag {
            Some(Grip::Line(pulled)) => pulled.at = ev.position,
            Some(Grip::Shares(before, beside)) => {
                let (before, beside) = (*before, *beside);
                let asked = self.list_bottom(window) - f32::from(ev.position.y) / scale + beside;
                let (needs, room) = (self.column_needs(), self.list_room(window));
                self.settings.shares_height = shares_pulled(before, asked, &needs, room);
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
            Some(Grip::Line(pulled)) => self.put_line(&pulled, window, cx),
            Some(Grip::Shares(..)) => self.save_settings(cx),
            Some(Grip::Thing(carry)) if carry.going => {
                let goal = self.goes_to(&carry, window);
                match (goal, &carry.thing, &carry.terminal) {
                    (Some(Goal::Pin(to)), _, Some(id)) => self.pin(id, to, window, cx),
                    (Some(Goal::Unpin), _, Some(id)) => self.unpin(id, window, cx),
                    (Some(Goal::Move(_, to)), Thing::Project(key), _) => self.put_project(key, to, window, cx),
                    (Some(Goal::Move(from, to)), ..) => self.put_tab(from, to, window, cx),
                    _ => {}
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
            Some(Grip::Shares(before, _)) => self.settings.shares_height = before,
            Some(Grip::Line(_)) => {}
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
            Thing::Row(..) | Thing::Project(_) | Thing::Terminal(_) => {
                let rows = self.tree_rows();
                let moved = self.tree_scroll.offset().y;
                let of_projects = matches!(thing, Thing::Project(_));
                let of_pins = matches!(thing, Thing::Terminal(_));
                let mut slots: Vec<Slot> = Vec::new();
                let mut count = 0;
                // What is below a row belongs to it.
                let mut open = false;
                for (i, row) in rows.iter().enumerate() {
                    let Some(b) = self.tree_scroll.bounds_for_item(i) else { break };
                    let (from, to) = (f32::from(b.top() + moved), f32::from(b.bottom() + moved));
                    let place = match row {
                        Row::Terminal(Terminal { pinned_from: Some(_), .. }) | Row::Ended(Ended { pinned_from: Some(_), .. })
                            if of_pins =>
                        {
                            count += 1;
                            Some(count - 1)
                        }
                        Row::Project { .. } if of_pins => break,
                        Row::Project { .. } if of_projects => {
                            count += 1;
                            Some(count - 1)
                        }
                        Row::Terminal(Terminal { tab: Some(tab), pinned_from: None, .. })
                        | Row::Ended(Ended { tab: Some(tab), pinned_from: None, .. })
                            if !of_projects && !of_pins =>
                        {
                            Some(*tab)
                        }
                        Row::Child(_) => None,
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
            Thing::Row(..) | Thing::Project(_) | Thing::Terminal(_) if x <= (self.list_width(window) + BESIDE) * scale => y,
            _ => return None,
        };
        let middles: Vec<f32> = slots.iter().map(|slot| (slot.from + slot.to) / 2.).collect();
        Some(gap(&middles, along))
    }

    /// Where the pinned ones end, or would begin.
    fn pins_end(&self) -> Option<f32> {
        let rows = self.tree_rows();
        let first = rows.iter().position(|row| matches!(row, Row::Project { .. }))?;
        let bounds = self.tree_scroll.bounds_for_item(first)?;
        Some(f32::from(bounds.top() + self.tree_scroll.offset().y))
    }

    /// Whether a terminal is held over the pinned ones, or over the top of a list without any.
    fn over_the_pins(&self, carry: &Carry, window: &Window) -> bool {
        let scale = Self::scale(window);
        let top = f32::from(self.tree_scroll.bounds().top()) - BESIDE * scale;
        let more = if self.shown_pins().is_empty() { TOP * scale } else { 0. };
        self.pins_end().is_some_and(|end| (top..end + more).contains(&f32::from(carry.at.y)))
    }

    /// `None`: letting go there changes nothing.
    fn goes_to(&self, carry: &Carry, window: &Window) -> Option<Goal> {
        if let Some(id) = &carry.terminal {
            let pins = Thing::Terminal(id.clone());
            let gap = self.gap_for(&Carry { thing: pins.clone(), ..carry.clone() }, &self.slots(&pins), window)?;
            let from = self.shown_pins().iter().position(|one| one == id);
            if self.over_the_pins(carry, window) {
                let to = from.map_or(gap, |from| landing(from, gap));
                return (from != Some(to)).then_some(Goal::Pin(to));
            }
            if from.is_some() {
                return Some(Goal::Unpin);
            }
        }
        let slots = self.slots(&carry.thing);
        let gap = self.gap_for(carry, &slots, window)?;
        let from = match &carry.thing {
            Thing::Tab(spot) | Thing::Row(spot) => self.tab_at(spot)?,
            Thing::Project(key) => self.shown_projects().iter().position(|p| p.key == *key)?,
            Thing::Terminal(_) => return None,
        };
        let before = slots.get(gap).map_or(slots.last()?.place + 1, |slot| slot.place);
        let to = landing(from, before);
        (from != to).then_some(Goal::Move(from, to))
    }

    /// Where along the row, or down the column, the line is drawn for it.
    fn mark_at(&self, carry: &Carry, goal: Goal, window: &Window) -> Option<f32> {
        let among = match (goal, &carry.terminal) {
            (Goal::Unpin, _) => return None,
            (Goal::Pin(_), Some(id)) => Thing::Terminal(id.clone()),
            _ => carry.thing.clone(),
        };
        let slots = self.slots(&among);
        let gap = self.gap_for(&Carry { thing: among, ..carry.clone() }, &slots, window)?;
        let end = slots.last().map(|s| s.to).or_else(|| self.pins_end());
        slots.get(gap).map(|s| s.from).or(end)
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
            Grip::Line(pulled) => match self.draw_line(pulled, &t_, window)? {
                (line, true) => layer.cursor_col_resize().child(line),
                (line, false) => layer.cursor_row_resize().child(line),
            },
            Grip::Shares(..) => layer.cursor_row_resize(),
            Grip::Thing(carry) if carry.going => {
                let goal = self.goes_to(carry, window);
                let place = goal.and_then(|goal| self.mark_at(carry, goal, window));
                let does = match goal {
                    Some(Goal::Pin(_)) if carry.terminal.as_ref().is_some_and(|id| !self.is_pinned(id)) => Some("menu.pin"),
                    Some(Goal::Unpin) => Some("menu.unpin"),
                    _ => None,
                };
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
                            let among_rows = matches!(goal, Some(Goal::Pin(_))) || matches!(carry.thing, Thing::Row(..));
                            let small = self.list_width(window) < self.column_width(window);
                            let left = if among_rows && !small { 26. } else { 8. };
                            let width = self.list_width(window) - left - 8.;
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
                    .child(cut(carry.name.clone()))
                    .children(does.map(|key| small(cx).child(cut(t(cx, key)))));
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
        let Some(pane) = self.spot_of_tab(from).and_then(|spot| spot.pane()) else { return };
        // The gap is counted before the tab leaves its place.
        let _ = self.land(Panes::Tab(pane), Place::Row(if from < to { to + 1 } else { to }), window, cx);
    }

    /// A pane or a tab in hand, over the tabs as they are now. Without a window in the room that
    /// was drawn last.
    pub fn over_panes(&self, what: Panes, window: Option<&Window>) -> Option<Held<'_>> {
        let layout = &self.open.as_ref()?.layout;
        let (area, scale) = window.map_or(self.drawn_in.get(), |window| (self.panes_area(window), Self::scale(window)));
        Some(Held { what, layout, seen: layout.active_tab, alone: self.alone, area, scale })
    }

    /// Where a command of the menu would put a pane.
    fn command_place(
        &self,
        command: Command,
        pane: PaneId,
        window: Option<&Window>,
    ) -> Option<(Place, Result<Landing, Refusal>)> {
        let held = self.over_panes(Panes::One(pane), window)?;
        let place = match command {
            Command::OwnTab => held.own_tab(),
            Command::MovePane(side) => held.toward(side),
            _ => None,
        }?;
        Some((place, held.landing(place)))
    }

    /// Whether that command would do something, in the room that was drawn last.
    pub fn can_move(&self, command: Command, pane: PaneId) -> bool {
        self.command_place(command, pane, None).is_some_and(|(_, landing)| landing.is_ok())
    }

    /// The rows of the menu that move the pane of a terminal: those that would do something.
    pub fn pane_moves(&self, id: &str) -> Vec<Command> {
        let all = [
            Command::OwnTab,
            Command::MovePane(Side::Left),
            Command::MovePane(Side::Right),
            Command::MovePane(Side::Up),
            Command::MovePane(Side::Down),
        ];
        let Some(pane) = self.spot_of(id).and_then(|spot| spot.pane()) else { return Vec::new() };
        all.into_iter().filter(|command| self.can_move(*command, pane)).collect()
    }

    pub fn move_pane(&mut self, command: Command, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.command_place(command, pane, Some(window)).map(|(place, _)| place);
        // The window became smaller while the menu was open.
        if let Some(Err(Refusal::NoRoom(_))) = place.map(|place| self.land(Panes::One(pane), place, window, cx)) {
            self.say(t(cx, "move.no_room"), None, false, cx);
        }
        self.focus_terminal(window, cx);
    }

    /// Lets a pane or a tab go at a place, worked out from the tabs as they are at this moment:
    /// it is saved once, said, and can be taken back. The keyboard is for the caller to give.
    pub fn land(&mut self, what: Panes, place: Place, window: &mut Window, cx: &mut Context<Self>) -> Result<(), Refusal> {
        let landing = self.over_panes(what, Some(window)).map_or(Err(Refusal::Nothing), |held| held.landing(place))?;
        let Some(open) = &mut self.open else { return Err(Refusal::Nothing) };
        let before = std::mem::replace(&mut open.layout, landing.layout);
        let after = open.layout.clone();
        // A whole tab in the row changes nothing that is on the screen but its place there.
        let in_row = landing.room.is_none() && before.tabs.len() == after.tabs.len();
        if !in_row {
            self.alone = None;
        }
        if after.active_tab == landing.tab {
            self.tab_in_sight.set(None);
        }
        let (Panes::One(pane) | Panes::Tab(pane)) = what;
        let tab = before.tabs.iter().find(|tab| tab.root.leaf(pane).is_some()).filter(|_| in_row || what != Panes::One(pane));
        let name = match tab {
            Some(tab) => panes::shown_name(tab, |id| self.shown_name(id)).into(),
            None => self.pane_name(pane, cx),
        };
        let at = self.place_words(place, (landing.tab, in_row), cx);
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.remember_move(Moved::new(what, before, after), tf(cx, "told.moved", &[("name", &name), ("where", &at)]), cx);
        Ok(())
    }

    fn pane_name(&self, pane: PaneId, cx: &gpui::App) -> SharedString {
        let id = self.open.as_ref().and_then(|open| panes::terminal_at(&open.layout, pane));
        id.and_then(|id| self.shown_name(&id)).map_or_else(|| t(cx, "pane.empty"), SharedString::from)
    }

    /// Such as `Left of the pane “api”`. `tab`: where in the row it is, and whether it was one before.
    fn place_words(&self, place: Place, (tab, whole): (usize, bool), cx: &gpui::App) -> SharedString {
        let Place::Beside(side, of) = place else {
            let key = if whole { "move.tab_place" } else { "move.own_tab" };
            return tf(cx, key, &[("n", &(tab + 1).to_string())]);
        };
        let (one, all) = match side {
            Side::Left => ("move.left_of", "move.left_of_all"),
            Side::Right => ("move.right_of", "move.right_of_all"),
            Side::Up => ("move.above", "move.above_all"),
            Side::Down => ("move.below", "move.below_all"),
        };
        match of {
            Panes::One(pane) => tf(cx, one, &[("name", &self.pane_name(pane, cx))]),
            Panes::Tab(_) => t(cx, all),
        }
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
