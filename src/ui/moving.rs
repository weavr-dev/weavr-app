//! What a person takes hold of with the mouse: the lines between the parts of the window, and
//! tabs, terminals and workspaces that go to another place. The same moves without the mouse are
//! here too.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Anchor, Bounds, ClickEvent, Context, Deferred, Div, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Role, SharedString, Task, Window, anchored, deferred, div, point, prelude::*, px,
};
use weavr_app_model::drop_place::{self, Held, Landing, Pin, Place, Refusal, Step};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::moved::Moved;
use weavr_app_model::panes;
use weavr_app_model::pinned;
use weavr_app_model::places::{gap, landing, moved, shares_pulled};
use weavr_app_model::tree::{Background, Ended, Group, Project, Row, Terminal};
use weavr_client::Request;
use weavr_types::{PaneId, Panes, Rect, workspace_key};

use super::carried_part::CarriedPart;
use super::closing::Spot;
use super::eye::{Eye, still};
use super::keyboard::Away;
use super::mods_order;
use super::parts::{cut, said, small, wrap};
use super::pulling::Pulled;
use super::shell::{Shell, TITLE_HEIGHT, at};
use super::style::{c, t, tf, theme, u};

/// From this contract on the service keeps the places of workspaces.
const KEEPS_PLACES: u32 = 5;
/// A press that moves less is still a click.
pub const A_CLICK: f32 = 5.;
/// So far beside the list one of its rows can still be let go.
const BESIDE: f32 = 40.;
/// So much of the first workspace's heading still means the top of the list, while nothing is
/// pinned there.
const TOP: f32 = 10.;
/// Near an end of a long row it is scrolled, a little with every step.
const STEP: Duration = Duration::from_millis(16);
const NEAR: f32 = 24.;
/// A tab over which something rests so long comes to the front, to be looked at.
const REST: Duration = Duration::from_millis(550);
/// A painted room that is smaller has none for its words: they are at the pointer.
const FOR_WORDS: (f32, f32) = (150., 50.);
/// So much of a name stands among words about a place.
const NAME: usize = 24;

pub enum Grip {
    /// A line that gives terminals another size once it is let go.
    Line(Pulled),
    /// The line over the team's part, the height that was chosen before, and how far below the line
    /// it was taken.
    Shares(Option<u16>, f32),
    Thing(Carry),
    /// The list or a panel, as a whole.
    Part(CarriedPart),
    /// One of what stands in a column of a mod.
    Order(mods_order::Held),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    Tab(Spot),
    /// One pane, by its header.
    Pane(Spot),
    /// The rows of the column that stand for this tab.
    Row(Spot),
    /// A terminal alone, by its id: one that is pinned, or that has no tab here.
    Terminal(String),
    Project(String),
}

pub struct Carry {
    pub thing: Thing,
    /// The terminal whose row was taken: it can go to the pinned ones.
    terminal: Option<String>,
    name: SharedString,
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// It was moved far enough: from now on this is no click.
    going: bool,
    /// The tab over which it rests, by a pane of it, until the time is over.
    rests: Option<(PaneId, Task<()>)>,
    /// A tab that is looked at meanwhile, over the one in front: a pane of each. The layout knows
    /// nothing of it, so that it is gone with what is carried.
    looks: Option<(PaneId, PaneId)>,
    /// It is carried without the mouse.
    keys: Option<ByKeys>,
}

/// What is carried with the arrows.
struct ByKeys {
    /// Where they have brought it; `None`: it was only just taken.
    place: Option<Place>,
    /// Enter was pressed where it cannot be.
    refused: bool,
    /// Has the keyboard meanwhile, so that no program and no field gets anything.
    focus: FocusHandle,
    away: Away,
}

impl Carry {
    fn new(thing: Thing, terminal: Option<String>, name: SharedString, at: Point<Pixels>) -> Carry {
        Carry { thing, terminal, name, from: at, at, going: false, rests: None, looks: None, keys: None }
    }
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

/// What a move has changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landed {
    /// A whole tab is at another place of the row, and all else as before.
    InRow,
    /// It went into panes, or became a tab of its own.
    InPanes,
}

/// What letting a tab or a pane go would do.
struct Aim {
    what: Panes,
    place: Option<Place>,
    landing: Result<Landing, Refusal>,
}

impl Aim {
    fn new(held: &Held<'_>, place: Option<Place>) -> Aim {
        Aim { what: held.what, place, landing: place.map_or(Err(Refusal::Nothing), |place| held.landing(place)) }
    }
}

impl Shell {
    // ---- the sizes of terminals ----

    /// Whether something is held that no terminal may notice before it is let go. Whatever else
    /// moves meanwhile, also the window's own edge, every program keeps the size it has.
    pub fn holds_sizes(&self) -> bool {
        matches!(self.drag, Some(Grip::Line(_))) || self.carries_panes() || self.carries_part()
    }

    /// Whether a tab or a pane is on its way over the panes. Until it is let go nothing is attached.
    pub fn carries_panes(&self) -> bool {
        matches!(&self.drag, Some(Grip::Thing(Carry { going: true, thing: Thing::Tab(_) | Thing::Pane(_), .. })))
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
        self.put_back = SharedString::default();
        self.drag = Some(Grip::Thing(Carry::new(thing, None, name.into(), at)));
    }

    /// A press on the header of a pane, which has the focus already. The second of two shows it alone.
    pub fn press_header(&mut self, pane: PaneId, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of_focus().filter(|spot| ev.click_count == 1 && spot.pane() == Some(pane)) {
            self.take(Thing::Pane(spot), self.pane_name(pane, cx), ev.position);
        }
    }

    /// The same for the row of a terminal in the column.
    pub fn take_row(&mut self, id: String, thing: Thing, name: impl Into<SharedString>, at: Point<Pixels>) {
        self.drag = Some(Grip::Thing(Carry::new(thing, Some(id), name.into(), at)));
    }

    pub fn is_carried(&self, thing: &Thing) -> bool {
        matches!(&self.drag, Some(Grip::Thing(carry)) if carry.going && carry.thing == *thing)
    }

    pub fn is_carried_pane(&self, pane: PaneId) -> bool {
        matches!(&self.drag, Some(Grip::Thing(Carry { going: true, thing: Thing::Pane(spot), .. })) if spot.pane() == Some(pane))
    }

    /// Whether the row of this terminal goes with what is carried: its tab, or its project where
    /// it stands below that.
    pub fn goes_along(&self, thing: &Thing, project: &str, pinned: bool) -> bool {
        self.is_carried(thing) || !pinned && self.is_carried(&Thing::Project(project.to_owned()))
    }

    /// The mouse moved with something in hand.
    pub fn pull(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() || self.away().is_some() {
            return;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            // It was let go where the window did not see it.
            if !matches!(self.drag, Some(Grip::Thing(_) | Grip::Part(_) | Grip::Order(_))) {
                return self.put_down(ev.position, window, cx);
            }
            self.drop_it(window, cx);
            return;
        }
        let scale = Self::scale(window);
        match &mut self.drag {
            Some(Grip::Line(pulled)) => pulled.at = ev.position,
            Some(Grip::Part(hand)) => hand.pull(ev.position),
            Some(Grip::Order(held)) => {
                if held.pull(ev.position) {
                    self.scroll_at_the_ends(window, cx);
                }
            }
            Some(Grip::Shares(before, beside)) => {
                let (before, beside) = (*before, *beside);
                let asked = self.list_end(window) - f32::from(ev.position.y) / scale + beside;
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
                self.mind_rest(window, cx);
            }
            None => {}
        }
        cx.notify();
    }

    /// The button was let go there, which can be further than the last movement that was seen.
    pub fn put_down(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.away().is_some() {
            return;
        }
        match &mut self.drag {
            Some(Grip::Thing(carry)) => carry.at = at,
            Some(Grip::Part(hand)) => hand.at = at,
            Some(Grip::Order(held)) => held.at = at,
            _ => {}
        }
        // While it is still in hand: with it goes the tab that is looked at.
        let aim = match &self.drag {
            Some(Grip::Thing(carry)) if carry.going => self.aim(carry, window),
            _ => None,
        };
        match self.drag.take() {
            Some(Grip::Line(pulled)) => self.put_line(&pulled, window, cx),
            Some(Grip::Shares(..)) => self.save_settings(cx),
            Some(Grip::Part(hand)) => self.put_part_down(hand, window, cx),
            Some(Grip::Order(held)) => self.put_in_order(&held, window, cx),
            Some(Grip::Thing(carry)) if carry.going => {
                if matches!(carry.thing, Thing::Tab(_) | Thing::Pane(_)) {
                    return self.put_panes(&carry, aim, window, cx);
                }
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

    /// It is put down there. Whoever types into a terminal goes on in
    /// the one that was moved, but a tab that is only at another place of the row leaves that alone.
    fn put_panes(&mut self, carry: &Carry, aim: Option<Aim>, window: &mut Window, cx: &mut Context<Self>) {
        self.get_keys_back(carry, window, cx);
        let by_terminal = self.held(window, cx).by_terminal();
        let put = match aim {
            Some(Aim { what, place: Some(place), .. }) => self.land(what, place, window, cx),
            _ => Err(Refusal::Nothing),
        };
        match put {
            Ok(Landed::InPanes) if by_terminal => self.focus_terminal(window, cx),
            Ok(_) => {}
            Err(_) => self.leave_it(carry, window, cx),
        }
        cx.notify();
    }

    /// It is where it was, and nothing was sent.
    fn leave_it(&mut self, carry: &Carry, window: &mut Window, cx: &mut Context<Self>) {
        self.put_back = tf(cx, "told.put_back", &[("name", &carry.name)]);
        self.arrange(window, cx);
    }

    /// Before the window is drawn: nobody carries what is gone, as after it was closed elsewhere.
    pub fn mind_carry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Grip::Thing(Carry { thing: Thing::Tab(spot) | Thing::Pane(spot), .. })) = &self.drag
            && self.tab_at(spot).is_none()
        {
            let gone = self.drag.take();
            cx.defer_in(window, move |this, window, cx| {
                if let Some(Grip::Thing(carry)) = &gone {
                    this.get_keys_back(carry, window, cx);
                }
                this.arrange(window, cx);
            });
        }
        self.mind_part(window, cx);
        // A window that opened by itself has the keyboard now, and its keys are its own.
        if self.away().is_some() && self.overlay.is_some() && !self.carries_what_is_over() {
            self.drag = None;
            cx.defer_in(window, |this, window, cx| this.arrange(window, cx));
        }
    }

    /// Everything is again as it was before the press; `false` if there was nothing in hand that
    /// this is for.
    pub fn drop_it(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.drag.take() {
            Some(Grip::Shares(before, _)) => self.settings.shares_height = before,
            Some(Grip::Line(_)) => {}
            Some(Grip::Part(hand)) if hand.going => self.leave_part(hand, window, cx),
            Some(Grip::Order(held)) if held.going => self.leave_order(&held, cx),
            Some(Grip::Thing(carry)) if carry.going => {
                if matches!(carry.thing, Thing::Tab(_) | Thing::Pane(_)) {
                    self.get_keys_back(&carry, window, cx);
                    self.leave_it(&carry, window, cx);
                }
            }
            other => {
                self.drag = other.filter(|grip| !matches!(grip, Grip::Thing(_) | Grip::Part(_) | Grip::Order(_)));
                return false;
            }
        }
        cx.notify();
        true
    }

    fn slots(&self, thing: &Thing) -> Vec<Slot> {
        match thing {
            Thing::Tab(_) | Thing::Pane(_) => {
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
                        Row::Group(_) | Row::Child(_) => None,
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

    fn slots_of_tabs(&self) -> Vec<Slot> {
        self.spot_of_focus().map(|spot| self.slots(&Thing::Tab(spot))).unwrap_or_default()
    }

    /// The gap a thing would fall into.
    fn gap_for(&self, thing: &Thing, at: Point<Pixels>, slots: &[Slot], window: &Window) -> Option<usize> {
        let scale = Self::scale(window);
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        let list = self.column_room(window);
        let near = match self.list_at_right() {
            true => x >= (list.x - BESIDE) * scale,
            false => x <= (list.x + list.width + BESIDE) * scale,
        };
        let along = match thing {
            Thing::Row(..) | Thing::Project(_) | Thing::Terminal(_) if near => y,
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
            let gap = self.gap_for(&pins, carry.at, &self.slots(&pins), window)?;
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
        let gap = self.gap_for(&carry.thing, carry.at, &slots, window)?;
        let from = match &carry.thing {
            Thing::Row(spot) => self.tab_at(spot)?,
            Thing::Project(key) => self.shown_projects().iter().position(|p| p.key == *key)?,
            Thing::Terminal(_) | Thing::Tab(_) | Thing::Pane(_) => return None,
        };
        // Beside its own row it stays: tabs without a row lie there, and nobody sees them.
        let own = slots.iter().position(|slot| slot.place == from);
        if own.is_some_and(|own| gap == own || gap == own + 1) {
            return None;
        }
        let before = slots.get(gap).map_or(slots.last()?.place + 1, |slot| slot.place);
        let to = landing(from, before);
        (from != to).then_some(Goal::Move(from, to))
    }

    // ---- a tab or a pane over the panes ----

    /// It over the tabs as they are at this moment, and over the one that is looked at. `None`: it
    /// is gone, or was taken from the list.
    fn in_hand(&self, carry: &Carry, window: &Window) -> Option<Held<'_>> {
        let (Thing::Tab(spot) | Thing::Pane(spot)) = &carry.thing else { return None };
        let pane = self.pane_at(spot)?.1;
        let what = if matches!(carry.thing, Thing::Pane(_)) { Panes::One(pane) } else { Panes::Tab(pane) };
        let mut held = self.over_panes(what, Some(window))?;
        held.seen = self.tab_in_view().unwrap_or(held.seen);
        Some(held)
    }

    /// What letting it go would do now.
    fn aim(&self, carry: &Carry, window: &Window) -> Option<Aim> {
        let held = self.in_hand(carry, window)?;
        let place = carry.keys.as_ref().map_or_else(|| self.below(carry, &held, window), |keys| keys.place);
        Some(Aim::new(&held, place))
    }

    /// The place below the pointer.
    fn below(&self, carry: &Carry, held: &Held<'_>, window: &Window) -> Option<Place> {
        // All in pixels, from where the panes begin.
        let corner = self.panes_corner(window);
        let (left, top) = (f32::from(corner.x), f32::from(corner.y));
        let slots = self.slots(&carry.thing);
        let tabs: Vec<_> = slots.iter().map(|slot| (slot.from - left, slot.to - left)).collect();
        let row = drop_place::Row {
            left: self.side_width(window) * Self::scale(window) - left,
            top: -top,
            // Where the row is not on the screen it takes nothing.
            right: if tabs.is_empty() { f32::MIN } else { f32::from(window.viewport_size().width) - left },
            bottom: TITLE_HEIGHT * Self::scale(window) - top,
            tabs: &tabs,
        };
        let (mut x, y) = (f32::from(carry.at.x) - left, f32::from(carry.at.y) - top);
        // Beside a row that is longer than its room there are tabs that nobody sees.
        let sight = self.tabs.bounds();
        if (row.left..row.right).contains(&x) && y < row.bottom {
            x = x.clamp(f32::from(sight.left()) - left, f32::from(sight.right()) - left);
        }
        held.under((x, y), &row)
    }

    /// The tab that lies over the one in front while something is carried.
    pub fn tab_in_view(&self) -> Option<usize> {
        let Some(Grip::Thing(Carry { going: true, looks: Some((tab, over)), .. })) = &self.drag else { return None };
        let layout = &self.open.as_ref()?.layout;
        // Somebody went to another tab, with a key or in another window.
        layout.active()?.root.leaf(*over)?;
        layout.tabs.iter().position(|one| one.root.leaf(*tab).is_some()).filter(|at| *at != layout.active_tab)
    }

    /// The tab below the pointer that would come to the front, by a pane of it. Not one that is
    /// carried: it cannot go into its own panes.
    fn could_come(&self) -> Option<PaneId> {
        let Some(Grip::Thing(carry)) = &self.drag else { return None };
        if !self.carries_panes() || !self.tabs.bounds().contains(&carry.at) {
            return None;
        }
        let x = f32::from(carry.at.x);
        let place = self.slots(&carry.thing).into_iter().find(|slot| (slot.from..slot.to).contains(&x))?.place;
        let layout = &self.open.as_ref()?.layout;
        let own = matches!(&carry.thing, Thing::Tab(spot) if self.tab_at(spot) == Some(place));
        let there = place == self.tab_in_view().unwrap_or(layout.active_tab);
        layout.tabs.get(place).filter(|_| !own && !there).map(|tab| tab.focus)
    }

    /// The pointer or the row has moved. Over another tab the time begins anew.
    fn mind_rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let over = self.could_come();
        let Some(Grip::Thing(carry)) = &mut self.drag else { return };
        if carry.rests.as_ref().map(|(tab, _)| *tab) == over {
            return;
        }
        carry.rests = over.map(|tab| {
            let wait = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(REST).await;
                let _ = this.update(cx, |this, cx| this.look_at(tab, cx));
            });
            (tab, wait)
        });
    }

    fn look_at(&mut self, tab: PaneId, cx: &mut Context<Self>) {
        let front = self.open.as_ref().and_then(|open| open.layout.active()).map(|front| front.focus);
        if let (Some(Grip::Thing(carry)), Some(front)) = (&mut self.drag, front) {
            carry.looks = Some((tab, front));
            cx.notify();
        }
    }

    /// What will happen, or why nothing.
    fn aim_words(&self, carry: &Carry, aim: &Aim, window: &Window, cx: &gpui::App) -> SharedString {
        let key = match (&aim.landing, aim.place) {
            (Ok(landing), Some(place)) => {
                let among = self.open.as_ref().map_or(0, |open| open.layout.tabs.len());
                let words = self.place_words(place, (landing.tab, landing.layout.tabs.len() == among), cx);
                return landing.pin.map_or(words.clone(), |pin| format!("{words} · {}", t(cx, pin.text())).into());
            }
            (Err(Refusal::NoRoom(_)), _) => "move.no_room",
            (Err(Refusal::Here), _) => "move.here",
            _ if carry.keys.as_ref().is_some_and(|keys| keys.place.is_none()) => "move.how",
            _ if carry.keys.is_none() && self.over_another_project(carry.at, window) => "move.other_project",
            _ => "move.nowhere",
        };
        t(cx, key)
    }

    /// Whether a row of another workspace is there in the list.
    fn over_another_project(&self, at: Point<Pixels>, window: &Window) -> bool {
        let Some(open) = &self.open else { return false };
        if !self.column_beside(window) || !self.tree_scroll.bounds().contains(&at) {
            return false;
        }
        let y = at.y - self.tree_scroll.offset().y;
        let there = |i: usize| self.tree_scroll.bounds_for_item(i).is_some_and(|b| b.top() <= y && y < b.bottom());
        self.tree_rows().into_iter().enumerate().find(|(i, _)| there(*i)).is_some_and(|(_, row)| match row {
            Row::Project { project, .. } => project.key != open.key,
            Row::Terminal(Terminal { project, .. }) | Row::Ended(Ended { project, .. }) => project != open.key,
            Row::Group(Group { terminal, .. }) | Row::Child(Background { terminal, .. }) => {
                self.terminal(&terminal).is_some_and(|terminal| terminal.project != open.key)
            }
            Row::Pinned | Row::TeamShares { .. } | Row::Theirs(_) => false,
        })
    }

    /// The room it would take, or a dashed line around one that is too small. Always a plain
    /// rectangle over the panes: nothing below it moves.
    fn draw_landing(&self, aim: &Aim, words: &SharedString, window: &Window, cx: &gpui::App) -> Option<Div> {
        let room: Rect = match &aim.landing {
            Ok(landing) => landing.room?,
            Err(Refusal::NoRoom(room)) => *room,
            Err(_) => return None,
        };
        let place = at(room) + self.panes_corner(window);
        // Carried with the keys, the name with the words lies in the middle of it.
        Some(self.paint_room(place, aim.landing.is_ok(), words, self.away().is_none(), window, cx))
    }

    /// `with_words`: they stand in it too, if there is room for them.
    pub fn paint_room(
        &self,
        place: Bounds<Pixels>,
        lands: bool,
        words: &SharedString,
        with_words: bool,
        window: &Window,
        cx: &gpui::App,
    ) -> Div {
        let (t_, scale) = (theme(cx), Self::scale(window));
        let colour = if lands { t_.accent } else { t_.warning };
        let (wide, high) = (f32::from(place.size.width), f32::from(place.size.height));
        let fits = with_words && wide >= FOR_WORDS.0 * scale && high >= FOR_WORDS.1 * scale;
        let label = fits.then(|| {
            let label = div().max_w_full().px(u(10.)).py(u(4.)).bg(c(t_.raised)).border_1().border_color(c(colour));
            label.rounded(u(5.)).text_center().child(wrap(words.clone()))
        });
        let room = div().absolute().left(place.left()).top(place.top()).w(place.size.width).h(place.size.height);
        let room = room.p(u(6.)).flex().items_center().justify_center().overflow_hidden().border_2().border_color(c(colour));
        match lands {
            true => room.debug_selector(|| "landing".into()).bg(c(colour).opacity(0.18)).children(label),
            false => room.debug_selector(|| "no room".into()).border_dashed().children(label),
        }
    }

    /// The line in the row of tabs at that gap.
    fn draw_gap(&self, gap: usize, window: &Window, cx: &gpui::App) -> Option<Div> {
        let slots = self.slots(&self.spot_of_focus().map(Thing::Tab)?);
        let along = slots.get(gap).map(|slot| slot.from).or(slots.last().map(|slot| slot.to))?;
        let (row, scale) = (self.tabs.bounds(), Self::scale(window));
        // The end of a tab that is cut by the end of the row is out of sight.
        let left = (along - 2.5 * scale).min(f32::from(row.right()) - 3. * scale).max(f32::from(row.left()));
        Some(drop_mark(cx).left(px(left)).top(u(5.)).w(u(3.)).h(u(TITLE_HEIGHT - 6.)))
    }

    /// The sign of a terminal in hand that a teammate can reach.
    fn eye_in_hand(&self, what: Panes) -> Option<Eye> {
        let layout = &self.open.as_ref()?.layout;
        match what {
            Panes::One(pane) => self.eye_of(&panes::terminal_at(layout, pane)?),
            Panes::Tab(pane) => self.eye_of_tab(layout.tabs.iter().find(|tab| tab.root.leaf(pane).is_some())?),
        }
    }

    /// The place, and beside the pointer the name with what will happen.
    fn draw_aim(&self, carry: &Carry, window: &Window, cx: &gpui::App) -> Option<Div> {
        let t_ = theme(cx);
        let aim = self.aim(carry, window)?;
        let mut words = self.aim_words(carry, &aim, window, cx);
        let place = match (&aim.landing, aim.place) {
            (Ok(_), Some(Place::Row(gap))) => self.draw_gap(gap, window, cx),
            _ => self.draw_landing(&aim, &words, window, cx),
        };
        words = match (&carry.keys, &aim.landing, aim.place) {
            (Some(ByKeys { refused: true, .. }), Err(_), _) => tf(cx, "move.stays", &[("why", &words)]),
            // Two places after each other can be refused: each is said.
            (Some(_), Err(_), Some(to @ Place::Beside(..))) => {
                tf(cx, "told.about", &[("what", &self.place_words(to, (0, false), cx)), ("why", &words)])
            }
            _ => words,
        };
        let eye = self.eye_in_hand(aim.what).map(|eye| div().debug_selector(|| "carried eye".into()).child(still(&eye, 14., cx)));
        let colour = if aim.landing.is_ok() || aim.place.is_none() && carry.keys.is_some() { t_.muted } else { t_.warning };
        let held = HeldWords {
            sign: eye,
            name: carry.name.clone(),
            colour,
            at: if carry.keys.is_some() { self.beside_place(&aim, window) } else { carry.at },
            keys: carry.keys.as_ref().map(|keys| keys.focus.clone()),
        };
        Some(div().children(place).child(held.draw(words, cx)))
    }

    /// Where the name is shown without a pointer: in the middle of the painted room, below the line
    /// in the row, or in the middle of all panes.
    fn beside_place(&self, aim: &Aim, window: &Window) -> Point<Pixels> {
        let scale = Self::scale(window);
        let corner = self.panes_corner(window);
        let room = match (&aim.landing, aim.place) {
            (Ok(_), Some(Place::Row(gap))) => {
                let slots = self.slots_of_tabs();
                let along = slots.get(gap).map(|slot| slot.from).or(slots.last().map(|slot| slot.to));
                return point(px(along.unwrap_or_default()), px((TITLE_HEIGHT + 8.) * scale));
            }
            (Ok(landing), _) => landing.room,
            (Err(Refusal::NoRoom(room)), _) => Some(*room),
            _ => None,
        };
        let room = at(room.unwrap_or_else(|| self.panes_area(window))) + corner;
        point(room.center().x, (room.center().y - px(22. * scale)).max(room.top()))
    }

    /// Where along the row, or down the column, the line is drawn for it.
    fn mark_at(&self, carry: &Carry, goal: Goal, window: &Window) -> Option<f32> {
        let among = match (goal, &carry.terminal) {
            (Goal::Unpin, _) => return None,
            (Goal::Pin(_), Some(id)) => Thing::Terminal(id.clone()),
            _ => carry.thing.clone(),
        };
        let slots = self.slots(&among);
        let gap = self.gap_for(&among, carry.at, &slots, window)?;
        let end = slots.last().map(|s| s.to).or_else(|| self.pins_end());
        slots.get(gap).map(|s| s.from).or(end)
    }

    /// Over everything while something is carried: nothing below it is pointed at.
    pub fn draw_carried(&self, window: &Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let t_ = theme(cx);
        if self.drag.is_none() && !self.put_back.is_empty() {
            return Some(deferred(said(div().id("put back").absolute().size_0(), self.put_back.clone())));
        }
        let layer = div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| this.pull(ev, window, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, cx| this.put_down(ev.position, window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, cx| this.put_down(ev.position, window, cx)),
            );
        let layer = match self.drag.as_ref()? {
            Grip::Line(pulled) => match self.draw_line(pulled, &t_, window)? {
                (line, true) => layer.cursor_col_resize().child(line),
                (line, false) => layer.cursor_row_resize().child(line),
            },
            Grip::Shares(..) => layer.cursor_row_resize(),
            Grip::Order(held) => layer.cursor_grabbing().children(self.draw_order_in_hand(held, window, cx)),
            Grip::Part(hand) if hand.going => {
                let layer = match hand.away() {
                    Some(_) => layer.on_any_mouse_down(cx.listener(|this, ev, window, cx| this.press_with_part(ev, window, cx))),
                    None => layer.cursor_grabbing(),
                };
                layer.child(self.draw_part_in_hand(hand, window, cx))
            }
            Grip::Thing(carry) if carry.keys.is_some() => layer
                .on_any_mouse_down(cx.listener(|this, ev, window, cx| this.press_while_carried(ev, window, cx)))
                .children(self.draw_aim(carry, window, cx)),
            Grip::Thing(carry) if self.carries_panes() => layer.cursor_grabbing().children(self.draw_aim(carry, window, cx)),
            Grip::Thing(carry) if carry.going => {
                let goal = self.goes_to(carry, window);
                let place = goal.and_then(|goal| self.mark_at(carry, goal, window));
                let does = match goal {
                    Some(Goal::Pin(_)) if carry.terminal.as_ref().is_some_and(|id| !self.is_pinned(id)) => Some("menu.pin"),
                    Some(Goal::Unpin) => Some("menu.unpin"),
                    Some(Goal::Move(from, to)) if matches!(carry.thing, Thing::Row(_)) => self.pin_of_move(from, to, window),
                    _ => None,
                };
                let mark = place.map(|along| {
                    let among_rows = matches!(goal, Some(Goal::Pin(_))) || matches!(carry.thing, Thing::Row(..));
                    let list = self.column_room(window);
                    let small = list.width < self.column_width(window);
                    let left = if among_rows && !small { 26. } else { 8. };
                    let place = drop_mark(cx).top(px(along - 1.5 * Self::scale(window))).left(u(list.x + left));
                    place.h(u(3.)).w(u(list.width - left - 8.))
                });
                // From a list at the right it is on the other side of the pointer: there is room.
                let beside = window.viewport_size().width - carry.at.x;
                let name = held_name(cx)
                    .absolute()
                    .map(|d| match self.list_at_right() {
                        true => d.right(beside + px(12.)),
                        false => d.left(carry.at.x + px(12.)),
                    })
                    .top(carry.at.y + px(14.))
                    .max_w(u(240.))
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
                let goes_on = this.update_in(cx, |this, window, cx| {
                    let (at, in_tabs, row) = match &this.drag {
                        Some(Grip::Thing(Carry { at, thing: Thing::Tab(_) | Thing::Pane(_), .. })) => {
                            (*at, true, this.tabs.clone())
                        }
                        Some(Grip::Thing(carry)) => (carry.at, false, this.tree_scroll.clone()),
                        Some(Grip::Order(held)) => match this.scroll_of_order(held) {
                            Some(scroll) => (held.at, false, scroll),
                            None => return true,
                        },
                        _ => return false,
                    };
                    // Beside a pane at the left edge it is not at the end of the row.
                    if in_tabs && at.y > px(TITLE_HEIGHT * Self::scale(window)) {
                        return true;
                    }
                    let (place, offset, most) = (row.bounds(), row.offset(), row.max_offset());
                    let by = |at: Pixels, from: Pixels, to: Pixels| match () {
                        () if at < from + px(NEAR) => px(6.),
                        () if at > to - px(NEAR) => px(-6.),
                        () => px(0.),
                    };
                    let next = if in_tabs {
                        point((offset.x + by(at.x, place.left(), place.right())).clamp(-most.x, px(0.)), offset.y)
                    } else {
                        point(offset.x, (offset.y + by(at.y, place.top(), place.bottom())).clamp(-most.y, px(0.)))
                    };
                    if next != offset {
                        row.set_offset(next);
                        this.mind_rest(window, cx);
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

    // ---- with the keyboard ----

    /// Who has the keyboard back once nothing is carried with the keys; `None` while nothing is.
    pub fn away(&self) -> Option<&Away> {
        match &self.drag {
            Some(Grip::Thing(Carry { keys: Some(keys), .. })) => Some(&keys.away),
            Some(Grip::Part(hand)) => hand.away(),
            _ => None,
        }
    }

    /// Whether "Move…" could end anywhere, in the room that was drawn last.
    pub fn can_carry(&self, what: Panes) -> bool {
        self.over_panes(what, None).is_some_and(|held| held.could_land())
    }

    /// "Move…": takes a pane or a tab in hand, to be carried with the arrows.
    pub fn carry(&mut self, thing: Thing, window: &mut Window, cx: &mut Context<Self>) {
        let (Thing::Tab(spot) | Thing::Pane(spot)) = &thing else { return };
        // Something is held with the mouse.
        if self.drag.is_some() {
            return;
        }
        let Some((tab, pane)) = self.pane_at(spot) else { return };
        let (what, name) = match &thing {
            Thing::Pane(_) => (Panes::One(pane), self.pane_name(pane, cx)),
            _ => (Panes::Tab(pane), self.tab_name(tab)),
        };
        // The window became smaller while the menu was open.
        if !self.over_panes(what, Some(window)).is_some_and(|held| held.could_land()) {
            return self.say(t(cx, "move.no_room"), None, false, cx);
        }
        self.put_back = SharedString::default();
        self.column_over = false;
        let focus = cx.focus_handle();
        let away = self.take_keyboard(&focus, window, cx);
        let keys = Some(ByKeys { place: None, refused: false, focus, away });
        self.drag = Some(Grip::Thing(Carry { going: true, keys, ..Carry::new(thing, None, name, Point::default()) }));
        cx.notify();
    }

    /// Every key while something is carried that way: the others do nothing. `false`: nothing is.
    pub fn carry_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Grip::Thing(carry @ Carry { keys: Some(_), .. })) = &self.drag else {
            return self.part_key(ev, window, cx);
        };
        if ev.prefer_character_input || ev.keystroke.modifiers.modified() {
            return true;
        }
        let side = match ev.keystroke.key.as_str() {
            "left" => Side::Left,
            "right" => Side::Right,
            "up" => Side::Up,
            "down" => Side::Down,
            key @ ("pageup" | "pagedown") => {
                let step = self.in_hand(carry, window).and_then(|held| held.page(key == "pagedown"));
                self.step_to(step, cx);
                return true;
            }
            "enter" => {
                self.put_by_key(window, cx);
                return true;
            }
            _ => return true,
        };
        let at = carry.keys.as_ref().and_then(|keys| keys.place);
        let step = self.in_hand(carry, window).and_then(|held| held.arrow(at, side));
        self.step_to(step, cx);
        true
    }

    /// `None`: there is nothing further that way.
    fn step_to(&mut self, step: Option<Step>, cx: &mut Context<Self>) {
        let Some(step) = step else { return };
        let seen = self.open.as_ref().and_then(|open| open.layout.tabs.get(step.seen)).map(|tab| tab.focus);
        if let Some(seen) = seen {
            self.look_at(seen, cx);
        }
        if let Some(Grip::Thing(Carry { keys: Some(keys), .. })) = &mut self.drag {
            (keys.place, keys.refused) = (Some(step.place), false);
        }
        cx.notify();
    }

    /// Enter. Where it cannot be, that is said and it stays in hand; where it was taken it is left.
    fn put_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Grip::Thing(carry)) = &self.drag else { return };
        let aim = self.aim(carry, window);
        match aim {
            Some(Aim { place: Some(_), landing: Err(_), .. }) => {
                if let Some(Grip::Thing(Carry { keys: Some(keys), .. })) = &mut self.drag {
                    keys.refused = true;
                }
                cx.notify();
            }
            Some(Aim { place: Some(_), .. }) => self.put_there(aim, window, cx),
            _ => {
                self.drop_it(window, cx);
            }
        }
    }

    fn put_there(&mut self, aim: Option<Aim>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Grip::Thing(carry)) = self.drag.take() {
            self.put_panes(&carry, aim, window, cx);
        }
    }

    /// The mouse ends it: what is carried goes to the place below the pointer, if that takes it.
    fn press_while_carried(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.prevent_default();
        if ev.button != MouseButton::Left {
            self.drop_it(window, cx);
            return;
        }
        if let Some(Grip::Thing(carry)) = &mut self.drag {
            carry.at = ev.position;
        }
        let Some(Grip::Thing(carry)) = &self.drag else { return };
        let aim = self.in_hand(carry, window).map(|held| Aim::new(&held, self.below(carry, &held, window)));
        self.put_there(aim, window, cx);
    }

    fn get_keys_back(&self, carry: &Carry, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(keys) = &carry.keys {
            self.give_keyboard_back(&keys.away, window, cx);
        }
    }

    /// The tab beside the line in the row, or the one that the keys have brought to the front: a
    /// long row shows it.
    pub fn tab_beside_gap(&self) -> Option<usize> {
        let Some(Grip::Thing(Carry { keys: Some(keys), .. })) = &self.drag else { return None };
        let last = self.open.as_ref()?.layout.tabs.len().checked_sub(1)?;
        match keys.place {
            Some(Place::Row(gap)) => Some(gap.min(last)),
            _ => self.tab_in_view(),
        }
    }

    // ---- without either ----

    /// Puts a tab of the open project to another place; the one in front stays in front.
    pub fn put_tab(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.spot_of_tab(from).and_then(|spot| spot.pane()) else { return };
        let _ = self.land(Panes::Tab(pane), gap_before(from, to), window, cx);
    }

    /// The words about the pin of a tab whose row in the list is carried there.
    fn pin_of_move(&self, from: usize, to: usize, window: &Window) -> Option<&'static str> {
        let pane = self.spot_of_tab(from)?.pane()?;
        let landing = self.over_panes(Panes::Tab(pane), Some(window))?.landing(gap_before(from, to)).ok()?;
        landing.pin.map(Pin::text)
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
        let carry = self.can_carry(Panes::One(pane)).then_some(Command::CarryPane);
        carry.into_iter().chain(all.into_iter().filter(|command| self.can_move(*command, pane))).collect()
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
    pub fn land(&mut self, what: Panes, place: Place, window: &mut Window, cx: &mut Context<Self>) -> Result<Landed, Refusal> {
        let landing = self.over_panes(what, Some(window)).map_or(Err(Refusal::Nothing), |held| held.landing(place))?;
        let Some(open) = &mut self.open else { return Err(Refusal::Nothing) };
        let pin = landing.pin.map(|pin| if pin == Pin::Set { "told.now_pinned" } else { "told.now_unpinned" });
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
        let text = tf(cx, "told.moved", &[("name", &name), ("where", &at)]);
        let text = pin.map_or(text.clone(), |pin| format!("{text} {}", t(cx, pin)).into());
        self.remember_move(Moved::new(what, before, after), text, cx);
        Ok(if in_row { Landed::InRow } else { Landed::InPanes })
    }

    fn tab_name(&self, tab: usize) -> SharedString {
        let tab = self.open.as_ref().and_then(|open| open.layout.tabs.get(tab));
        tab.map(|tab| panes::shown_name(tab, |id| self.shown_name(id))).unwrap_or_default().into()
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
            Panes::One(pane) => {
                let mut name = self.pane_name(pane, cx).to_string();
                // Not the words about the place are cut.
                if let Some((end, _)) = name.char_indices().nth(NAME) {
                    name.replace_range(end.., "…");
                }
                tf(cx, one, &[("name", &name)])
            }
            Panes::Tab(_) => t(cx, all),
        }
    }

    /// Where a tab comes to that is moved one place; `None` at the end, also of the pinned ones.
    pub fn beside_tab(&self, at: usize, side: Side) -> Option<usize> {
        pinned::step(&self.open.as_ref()?.layout, at, side)
    }

    /// The same for its row in the list: over the next one that is seen there. Tabs between them
    /// have none.
    pub fn beside_row(&self, rows: &[Row], at: usize, side: Side) -> Option<usize> {
        let layout = &self.open.as_ref()?.layout;
        let seen = |tab: usize| {
            rows.iter().any(|row| match row {
                Row::Terminal(Terminal { tab: own, pinned_from: None, .. })
                | Row::Ended(Ended { tab: own, pinned_from: None, .. }) => *own == Some(tab),
                _ => false,
            })
        };
        std::iter::successors(pinned::step(layout, at, side), |to| pinned::step(layout, *to, side)).find(|to| seen(*to))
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

/// The name of what is in hand with what will happen, beside the pointer or at the place where the
/// keys have brought it.
pub struct HeldWords {
    /// Of a terminal that a teammate can reach.
    pub sign: Option<Div>,
    pub name: SharedString,
    /// Of the words.
    pub colour: u32,
    pub at: Point<Pixels>,
    /// It is carried with the keys, and has the keyboard.
    pub keys: Option<FocusHandle>,
}

impl HeldWords {
    pub fn draw(self, words: SharedString, cx: &gpui::App) -> Div {
        let HeldWords { sign, name, colour, at, keys } = self;
        let holding = tf(cx, "move.holding", &[("name", &name)]);
        let label = held_name(cx).max_w(u(260.)).debug_selector(|| "carried".into());
        let name = div().flex().items_center().gap(u(6.)).children(sign).child(cut(name));
        let label = label.child(name).child(small(cx).text_color(c(colour)).child(wrap(words.clone())));
        let there = match &keys {
            Some(_) => anchored().anchor(Anchor::TopCenter).position(at),
            None => anchored().position(at + point(px(12.), px(14.))),
        };
        let taken = div().id("taken").absolute().size_0();
        // With the keys it has the keyboard, and so its name is read.
        let taken = match &keys {
            Some(keys) => taken.track_focus(keys).role(Role::Group).aria_label(holding),
            None => said(taken, holding),
        };
        let place = said(div().id("place").absolute().size_0(), words);
        div().child(there.snap_to_window_with_margin(px(4.)).child(label)).child(taken).child(place)
    }
}

pub fn drop_mark(cx: &gpui::App) -> Div {
    div().absolute().bg(c(theme(cx).accent)).rounded(u(2.)).debug_selector(|| "drop mark".into())
}

/// The name of what is carried, beside the pointer.
pub fn held_name(cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    div().px(u(10.)).py(u(4.)).bg(c(t_.raised)).border_1().border_color(c(t_.accent)).rounded(u(5.)).shadow_md()
}

/// The place of a tab as a gap of the row, counted before it leaves its own.
fn gap_before(from: usize, to: usize) -> Place {
    Place::Row(if from < to { to + 1 } else { to })
}

fn beside(at: usize, side: Side) -> Option<usize> {
    match side {
        Side::Left | Side::Up => at.checked_sub(1),
        Side::Right | Side::Down => Some(at + 1),
    }
}
