//! What stands in a column of a mod, put in another order by its owner (`mods-5`, 3.3): dragged by a
//! handle that the app draws before each of them, or with Alt and the arrows. The mod hears from
//! where to where, and shows the new order itself.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, Role, ScrollHandle,
    SharedString, Stateful, Window, canvas, div, prelude::*, px,
};
use serde_json::json;
use weavr_app_model::parts::{Group, Part};
use weavr_app_model::places::{gap, landing};

use super::mods_panel::first_words;
use super::moving::{A_CLICK, Grip, drop_mark, held_name};
use super::parts::{cut, icon, tip};
use super::shell::Shell;
use super::stops::{draw_again, go_to, stop_in};
use super::style::{c, t, tf, theme, u};

/// So far beside the column something can still be let go.
const BESIDE: f32 = 40.;
/// Between a handle and what it moves.
const GAP: f32 = 4.;
/// How thick the line is where something would land.
const LINE: f32 = 3.;

/// A column that can be put in order: the mod, and the how manieth of them it is in its panel.
type Column = (String, usize);

/// What is known of the columns, and of the parts around them that scroll, from the last time they
/// were drawn. What was not drawn then is forgotten.
#[derive(Default)]
pub struct Columns {
    there: RefCell<HashMap<Column, Drawn>>,
    scrolls: RefCell<HashMap<SharedString, (ScrollHandle, bool)>>,
}

#[derive(Default)]
struct Drawn {
    /// Where each of what is in it stands in the window.
    rows: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    scroll: Option<ScrollHandle>,
    /// It is in the frame that is drawn now, or was in the last one.
    now: Cell<bool>,
}

impl Columns {
    /// The scrolling part with this id keeps its place from one frame to the next.
    pub fn scroll(&self, id: SharedString) -> ScrollHandle {
        let mut scrolls = self.scrolls.borrow_mut();
        let (scroll, drawn) = scrolls.entry(id).or_insert_with(|| (ScrollHandle::new(), true));
        *drawn = true;
        scroll.clone()
    }

    fn begin(&self) {
        self.there.borrow_mut().retain(|_, drawn| drawn.now.replace(false));
        self.scrolls.borrow_mut().retain(|_, (_, drawn)| std::mem::take(drawn));
    }
}

/// One of them in hand.
pub struct Held {
    column: Column,
    from: usize,
    /// So many were there. With another number nobody can tell which place is meant.
    among: usize,
    name: String,
    start: Point<Pixels>,
    pub at: Point<Pixels>,
    /// It was moved far enough: before that it is only a press.
    pub going: bool,
}

impl Held {
    /// `true` when it begins to go.
    pub fn pull(&mut self, to: Point<Pixels>) -> bool {
        self.at = to;
        let (way, went) = (to - self.start, self.going);
        self.going |= f32::from(way.x).hypot(f32::from(way.y)) >= A_CLICK;
        self.going && !went
    }
}

/// Whether there is a column in it whose order can be changed.
pub fn has_order(part: &Part) -> bool {
    matches!(part, Part::Group(group) if group.order.is_some() || group.of.iter().any(has_order))
}

/// The column with this number, counted as they are drawn: the outer one before those in it.
fn find<'a>(part: &'a Part, nth: &mut usize) -> Option<&'a Group> {
    let Part::Group(group) = part else { return None };
    if group.order.is_some() {
        if *nth == 0 {
            return Some(group);
        }
        *nth -= 1;
    }
    group.of.iter().find_map(|part| find(part, nth))
}

/// What a person would call it: its first words, or the number of its place.
fn name_of(group: &Group, at: usize) -> String {
    let words = match group.of.get(at) {
        Some(Part::Text(text)) => Some(text.text.clone()),
        Some(Part::Button(button)) => Some(button.text.clone()),
        Some(Part::Group(inner)) => first_words(inner),
        _ => None,
    };
    words.filter(|words| !words.is_empty()).unwrap_or_else(|| (at + 1).to_string())
}

fn handle_id((of, nth): &Column, at: usize) -> SharedString {
    format!("order of {of}: {nth} {at}").into()
}

impl Shell {
    fn ordered(&self, (of, nth): &Column) -> Option<&Group> {
        find(self.mods.get(of)?.view.as_ref()?, &mut nth.clone())
    }

    /// Before the window is drawn: nobody holds what is gone, or what is another thing by now.
    pub fn mind_order(&mut self) {
        self.mods.columns.begin();
        let Some(Grip::Order(held)) = &self.drag else { return };
        let is_there = self.mods.columns.there.borrow().contains_key(&held.column);
        let same = |group: &Group| group.of.len() == held.among && name_of(group, held.from) == held.name;
        if !is_there || !self.ordered(&held.column).is_some_and(same) {
            self.drag = None;
        }
    }

    /// The part around a column that scrolls, while such a column is in hand.
    pub fn scroll_of_order(&self, held: &Held) -> Option<ScrollHandle> {
        self.mods.columns.there.borrow().get(&held.column)?.scroll.clone()
    }

    /// Between which of them it would be put. `None` where letting go changes nothing.
    fn gap_of(&self, held: &Held, window: &Window) -> Option<usize> {
        let there = self.mods.columns.there.borrow();
        let drawn = there.get(&held.column).filter(|drawn| held.going && drawn.now.get())?;
        let (rows, beside) = (drawn.rows.borrow(), px(BESIDE * Self::scale(window)));
        let first = rows.first()?;
        if held.at.x < first.left() - beside || held.at.x > first.right() + beside {
            return None;
        }
        // Beyond the end of the panel lie some that nobody sees.
        let sight = drawn.scroll.as_ref().map(ScrollHandle::bounds);
        let y = sight.map_or(held.at.y, |sight| held.at.y.clamp(sight.top(), sight.bottom().max(sight.top())));
        let middles: Vec<_> = rows.iter().map(|row| f32::from(row.center().y)).collect();
        let gap = gap(&middles, f32::from(y));
        (gap != held.from && gap != held.from + 1).then_some(gap)
    }

    /// It was let go there.
    pub fn put_in_order(&mut self, held: &Held, window: &mut Window, cx: &mut Context<Self>) {
        match self.gap_of(held, window) {
            Some(gap) => self.order(&held.column, held.from, landing(held.from, gap), cx),
            None if held.going => self.leave_order(held, cx),
            None => {}
        }
    }

    pub fn leave_order(&mut self, held: &Held, cx: &gpui::App) {
        self.put_back = tf(cx, "told.put_back", &[("name", &held.name)]);
    }

    fn order(&mut self, column: &Column, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(group) = self.ordered(column) else { return };
        let Some(order) = group.order.filter(|_| to < group.of.len()) else { return };
        let (name, n, all) = (name_of(group, from), (to + 1).to_string(), group.of.len().to_string());
        self.put_back = tf(cx, "order.moved", &[("name", &name), ("n", &n), ("all", &all)]);
        self.press_mod(&column.0, order, json!([from, to]), cx);
    }

    /// With Alt and an arrow. The keyboard goes along at once, so that the next key moves the same one.
    fn order_by_key(&mut self, column: &Column, from: usize, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let to = if down { Some(from + 1) } else { from.checked_sub(1) };
        let last = self.ordered(column).map_or(0, |group| group.of.len());
        let Some(to) = to.filter(|to| *to < last && self.drag.is_none()) else { return };
        self.order(column, from, to, cx);
        go_to(handle_id(column, to).into(), window, cx);
    }

    /// `drawn` with a handle before each one, and the line where the one in hand would land.
    pub fn draw_ordered(
        &self,
        column: Column,
        group: &Group,
        drawn: Vec<AnyElement>,
        scroll: Option<ScrollHandle>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let all = drawn.len();
        let rows = {
            let mut there = self.mods.columns.there.borrow_mut();
            let known = there.entry(column.clone()).or_default();
            (known.scroll, known.now) = (scroll.clone(), Cell::new(true));
            known.rows.borrow_mut().resize(all, Bounds::default());
            known.rows.clone()
        };
        let held = match &self.drag {
            Some(Grip::Order(held)) if held.going && held.column == column => Some(held),
            _ => None,
        };
        let to = held.and_then(|held| self.gap_of(held, window));
        let is_held = held.is_some();
        let line = |cx: &App| drop_mark(cx).left_0().right_0().h(u(LINE));
        let one = |(i, part): (usize, AnyElement)| {
            let rows = rows.clone();
            let note = move |bounds, window: &mut Window, cx: &mut App| {
                let before = rows.borrow_mut().get_mut(i).map(|row| std::mem::replace(row, bounds));
                if is_held && before != Some(bounds) {
                    draw_again(window, cx);
                }
            };
            // In the middle between two of them; at both ends inside, where nothing cuts it.
            let before = (to == Some(i)).then(|| line(cx).top(u(if i == 0 { 0. } else { -(group.gap + LINE) / 2. })));
            let after = (i + 1 == all && to == Some(all)).then(|| line(cx).bottom_0());
            let faded = held.is_some_and(|held| held.from == i);
            let row = div().debug_selector(|| format!("ordered {i}")).relative().flex_none().min_w_0().flex().items_start();
            row.gap(u(GAP))
                .child(canvas(note, |_, _, _, _| {}).absolute().inset_0())
                .child(self.draw_handle(&column, group, i, scroll.clone(), cx))
                .child(div().flex_auto().min_w_0().flex().flex_col().when(faded, |d| d.opacity(0.4)).child(part))
                .children(before)
                .children(after)
                .into_any_element()
        };
        drawn.into_iter().enumerate().map(one).collect()
    }

    fn draw_handle(
        &self,
        column: &Column,
        group: &Group,
        at: usize,
        scroll: Option<ScrollHandle>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let (id, name, among) = (handle_id(column, at), name_of(group, at), group.of.len());
        let label = tf(cx, "order.move", &[("name", &name), ("n", &(at + 1).to_string()), ("all", &among.to_string())]);
        let handle = div().id(id.clone()).debug_selector(|| format!("handle {at}")).role(Role::Button).aria_label(label);
        let handle = handle.aria_description(t(cx, "order.how")).aria_keyshortcuts("Alt+ArrowUp Alt+ArrowDown");
        let handle = handle.flex_none().w(u(18.)).h(u(26.)).flex().items_center().justify_center().rounded(u(4.)).border_1();
        let handle = handle.border_color(gpui::transparent_black()).focus_visible(|d| d.border_color(c(t_.text)));
        let handle = handle.cursor_grab().hover(|d| d.bg(c(t_.select))).tooltip(tip(t(cx, "order.how")));
        let (of, by_key) = (column.clone(), column.clone());
        let handle = handle
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    // The part around it may be one that can be pressed, and whoever types goes on.
                    cx.stop_propagation();
                    window.prevent_default();
                    this.put_back = SharedString::default();
                    let (column, name, at_) = (of.clone(), name.clone(), ev.position);
                    this.drag = Some(Grip::Order(Held { column, from: at, among, name, start: at_, at: at_, going: false }));
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                let down = match ev.keystroke.key.as_str() {
                    "up" => false,
                    "down" => true,
                    _ => return,
                };
                if m.alt && !m.control && !m.shift && !m.platform {
                    cx.stop_propagation();
                    this.order_by_key(&by_key, at, down, window, cx);
                }
            }));
        stop_in(handle.child(icon("grip", 14., c(t_.muted))), id.into(), scroll, cx)
    }

    /// Its name, beside the pointer.
    pub fn draw_order_in_hand(&self, held: &Held, window: &Window, cx: &App) -> Option<Div> {
        self.mods.columns.there.borrow().get(&held.column).filter(|drawn| drawn.now.get())?;
        let beside = window.viewport_size().width - held.at.x;
        let name = held_name(cx).debug_selector(|| "carried name".into()).absolute().top(held.at.y + px(14.)).max_w(u(240.));
        // On the side of the pointer that has more room.
        let name = if beside < held.at.x { name.right(beside + px(12.)) } else { name.left(held.at.x + px(12.)) };
        held.going.then(|| name.child(cut(held.name.clone())))
    }
}
