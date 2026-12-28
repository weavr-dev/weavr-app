//! The marks beside a terminal and the ways by keyboard and menu to the same places: the last
//! prompts to the agent in it, the lines that somebody pinned, and those that text was copied from
//! (`marks-1`). They lie over the bar at the right. Without a history there is no bar, and nothing
//! to go back to for prompts; the other two have their marks even then.
use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, MouseButton, MouseDownEvent, Pixels, Point, Role, SharedString, Window,
    deferred, div, point, prelude::*, px, size,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::marks::{Kind, MOST, stand};
use weavr_app_model::rail::Rail;
use weavr_app_model::text::printable;

use super::overlay::{MenuItem, Overlay};
use super::parts::small;
use super::shell::{Shell, notify_if_seen};
use super::style::{c, t, tf, theme, u};
use super::terminal::{PADDING, TerminalEvent, TerminalView};
use crate::earlier::{Earlier, LENGTH, Prompt, words};
use crate::links::Cell;
use crate::marked::{Marked, has_words};

/// The outermost pixels beside a terminal belong to the border between two panes.
const WIDTH: Pixels = px(7.);
/// How far above and below its middle a mark can be pressed, where no other one is near.
const REACH: f32 = 6.;
/// So high the thumb is hidden behind a mark.
const EDGE: Pixels = px(8.);
/// Farther than this the mouse pulled the thumb that lies there, too.
const PULLED: Pixels = px(2.);
const CARD_WIDTH: f32 = 300.;
/// Lines of a prompt that its card shows.
const LINES: usize = 5;

/// A mark: what it is of, and the row of its place.
type Of = (Kind, usize);

/// The places in one terminal that have marks. They are only here, and go with it.
#[derive(Default)]
pub struct Marks {
    earlier: Earlier,
    marked: Marked,
    /// Copied text leaves no mark.
    no_copies: bool,
    /// A look at new output is under way.
    awaited: bool,
    /// The mark under the pointer.
    over: Option<Of>,
    /// The row somebody went to last, and the first one in sight then.
    went: Option<(usize, usize)>,
}

impl Marks {
    /// Another width or height: its rows may be others now.
    pub fn laid_out_anew(&mut self) {
        self.earlier.again();
        self.marked.again();
    }
}

/// Where a mark can be pressed, and how far below the upper end of that its middle is.
struct Mark {
    of: Of,
    place: Bounds<Pixels>,
    middle: Pixels,
}

/// What a mark is of, in the catalog.
pub fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Prompt => "pane.kind_prompt",
        Kind::Pin => "pane.kind_pin",
        Kind::Copy => "pane.kind_copy",
    }
}

fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Prompt => "prompt",
        Kind::Pin => "pin",
        Kind::Copy => "copy",
    }
}

impl TerminalView {
    /// Pins and copied places are not the agent's: they stay when it comes or goes.
    pub fn set_agent(&mut self, agent: Option<&str>) {
        if self.agent.as_deref() != agent {
            self.agent = agent.map(|agent| agent.to_owned().into());
            self.marks.earlier = Earlier::default();
        }
    }

    pub fn mark_copies(&mut self, on: bool) {
        self.marks.no_copies = !on;
        if !on {
            self.marks.marked.forget_copies();
        }
    }

    /// Text was copied, between these cells in sight.
    pub fn note_copied(&mut self, from: Cell, to: Cell) {
        if !self.marks.no_copies {
            let (screen, first) = (self.screen.clone(), self.first_in_sight());
            let at = |(row, col): Cell| (first + usize::from(row), col);
            self.marks.marked.copied(&screen, at(from), at(to));
        }
    }

    /// The last prompts to the agent, the oldest first; none where the terminal cannot go back.
    pub fn prompts(&self) -> &[Prompt] {
        let all = self.marks.earlier.prompts();
        let gone = self.screen.gone();
        let there = if self.rail().is_some() { all.partition_point(|prompt| prompt.row < gone) } else { all.len() };
        &all[there..]
    }

    /// Reads the prompts, and looks for the other places, when something came since the last time.
    /// It is asked only while the terminal is drawn, so nothing is read of one that nobody sees.
    pub fn look_for_marks(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (now, version, screen) = (cx.background_executor().now(), self.version(), self.screen.clone());
        let agent = self.agent.clone().filter(|_| self.rail().is_some());
        let mut next = self.marks.marked.due(version, now);
        if next.is_some_and(|due| due <= now) {
            self.marks.marked.look(&screen, now);
            next = None;
        }
        if let Some((agent, due)) = agent.and_then(|agent| Some((agent, self.marks.earlier.due(version, now)?))) {
            if due <= now {
                self.marks.earlier.read(&screen, &agent, MOST, now);
            } else {
                next = next.into_iter().chain([due]).min();
            }
        }
        if let Some(next) = next
            && !std::mem::replace(&mut self.marks.awaited, true)
        {
            let wait = next.saturating_duration_since(now);
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.marks.awaited = false;
                    notify_if_seen(window, cx);
                });
            })
            .detach();
        }
    }

    /// The room beside the terminal is known only once it was drawn: the marks are put into it
    /// the next time.
    pub fn place_marks_again(&self, cx: &mut Context<Self>) {
        if self.agent.is_some() || self.has_places() {
            let view = cx.entity();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
    }

    /// The rail that the marks stand on, and its oldest row. Without a history nobody can go along
    /// it, but each row in sight has its height.
    fn rail_of_marks(&self) -> Option<(Rail, usize)> {
        self.drawn_rail().or_else(|| {
            let there = self.grid.1 > 0 && !self.screen().screen().alternate_screen();
            there.then(|| (Rail { high: self.bounds.size.height.into(), page: self.grid.1.into(), above: 0 }, self.screen.gone()))
        })
    }

    fn all_marks(&self) -> Vec<Mark> {
        let Some((rail, oldest)) = self.rail_of_marks() else { return Vec::new() };
        let places =
            [Kind::Pin, Kind::Copy].into_iter().flat_map(|kind| self.marks.marked.rows(kind).map(move |row| (kind, row)));
        let prompts = self.prompts().iter().rev().map(|prompt| (Kind::Prompt, prompt.row));
        // Of a rail that somebody holds, the rows that came since lie beyond its end.
        let on_it = places.chain(prompts).filter(|(_, row)| (oldest..oldest + rail.above + rail.page).contains(row));
        let all = stand(&rail, on_it.map(|(kind, row)| (kind, row - oldest)).collect());
        let mark = |(i, (kind, row, at)): (usize, &(Kind, usize, f32))| {
            let to = |next: Option<&(Kind, usize, f32)>| next.map_or(REACH, |next| REACH.min((next.2 - at).abs() / 2.));
            let (above, below) = (to(i.checked_sub(1).and_then(|i| all.get(i))), to(all.get(i + 1)));
            let from = point(self.bounds.right(), self.bounds.top() + px(at - above));
            Mark { of: (*kind, oldest + row), place: Bounds::new(from, size(WIDTH, px(above + below))), middle: px(above) }
        };
        all.iter().enumerate().map(mark).collect()
    }

    /// Where each mark can be pressed, with its kind and the row of its place. The oldest first.
    pub fn marks(&self) -> Vec<(Kind, usize, Bounds<Pixels>)> {
        self.all_marks().into_iter().map(|Mark { of: (kind, row), place, .. }| (kind, row, place)).collect()
    }

    /// Whether a mark can be pressed here.
    pub fn is_mark(&self, at: Point<Pixels>) -> bool {
        self.all_marks().iter().any(|mark| mark.place.contains(&at))
    }

    /// The beginning of what stands at a place.
    fn text_of(&self, (kind, row): Of) -> Option<String> {
        let prompt = || self.prompts().iter().find(|prompt| prompt.row == row).map(|prompt| prompt.text.clone());
        let text = if kind == Kind::Prompt { prompt() } else { self.marks.marked.text(&self.screen, kind, row) };
        text.map(|text| printable(&text))
    }

    /// Whether lines are pinned here or text was copied, and somebody can go there now.
    pub fn has_places(&self) -> bool {
        let marked = &self.marks.marked;
        (marked.rows(Kind::Pin).chain(marked.rows(Kind::Copy)).next().is_some()) && !self.screen().screen().alternate_screen()
    }

    /// The pins from top to bottom, then the copied places, the newest first, with what stands there.
    fn places(&self) -> Vec<(Kind, usize, String)> {
        let mut pins: Vec<usize> = self.marks.marked.rows(Kind::Pin).collect();
        pins.sort_unstable();
        let pins = pins.into_iter().map(|row| (Kind::Pin, row));
        let all = pins.chain(self.marks.marked.rows(Kind::Copy).map(|row| (Kind::Copy, row)));
        all.filter_map(|of| Some((of.0, of.1, self.text_of(of)?))).collect()
    }

    pub fn is_pinned(&self, row: usize) -> bool {
        self.marks.marked.rows(Kind::Pin).any(|pin| pin == row)
    }

    pub fn turn_line_pin(&mut self, row: usize, cx: &mut Context<Self>) {
        self.marks.marked.turn_pin(&self.screen, row);
        cx.notify();
    }

    /// The row that a pin is for: the first selected one, the one at `at`, the one somebody just went
    /// to, or the first in sight. One without words gives the next that has some.
    pub fn line_to_pin(&self, at: Option<Point<Pixels>>) -> Option<usize> {
        let first = self.first_in_sight();
        // A menu that is opened by key stands at the first cell and means none.
        let at = at.filter(|at| *at != self.bounds.origin && self.bounds.contains(at)).map(|at| self.cell_at(at).0);
        let went = self.marks.went.filter(|(_, then)| *then == first).map(|(row, _)| row - first);
        let row = self.selected().map(|(from, _)| from.0).or(at).map(usize::from).or(went).unwrap_or(0);
        let parser = self.screen();
        let screen = parser.screen();
        let mut rows = (row..self.grid.1.into()).chain((0..row).rev()).filter_map(|row| u16::try_from(row).ok());
        let found = rows.find(|row| has_words(&words(screen, *row, 0))).filter(|_| !screen.alternate_screen());
        found.map(|row| first + usize::from(row))
    }

    /// Scrolls to a place. If something else stands there meanwhile, the view stays where it is.
    pub fn go_to_mark(&mut self, kind: Kind, row: usize, cx: &mut Context<Self>) {
        if kind == Kind::Prompt {
            return self.go_to_prompt(row, cx);
        }
        let screen = self.screen.clone();
        if let Some(row) = self.marks.marked.show(&screen, kind, row) {
            self.went_to(row, cx);
        }
        cx.notify();
    }

    fn went_to(&mut self, row: usize, cx: &mut Context<Self>) {
        self.scrolled_away(cx);
        self.marks.went = Some((row, self.first_in_sight()));
    }

    /// Scrolls to the prompt in this row. If the agent has drawn something else there meanwhile,
    /// the view stays where it is.
    pub fn go_to_prompt(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompts().iter().find(|prompt| prompt.row == row).cloned() else { return };
        let screen = self.screen.clone();
        if self.marks.earlier.show(&screen, &prompt) {
            self.went_to(row, cx);
        }
        cx.notify();
    }

    /// The row of the first line in sight.
    fn first_in_sight(&self) -> usize {
        let parser = self.screen();
        let screen = parser.screen();
        self.screen.gone() + screen.scrollback_len() - screen.scrollback()
    }

    /// Whether there is a prompt above the text in sight, or a way back down from it.
    pub fn has_prompt(&self, earlier: bool) -> bool {
        let first = self.first_in_sight();
        self.prompts().first().is_some_and(|oldest| if earlier { oldest.row < first } else { self.scrolled() > 0 })
    }

    /// To the next prompt above the first line in sight or below it, and after the last one to the
    /// end.
    pub fn step_prompt(&mut self, earlier: bool, cx: &mut Context<Self>) {
        let first = self.first_in_sight();
        let mut rows = self.prompts().iter().map(|prompt| prompt.row);
        let next = if earlier { rows.rfind(|row| *row < first) } else { rows.find(|row| *row > first) };
        match next {
            Some(row) => self.go_to_prompt(row, cx),
            None if !earlier && self.has_prompt(false) => {
                self.screen().screen_mut().set_scrollback(0);
                self.scrolled_away(cx);
            }
            None => {}
        }
    }

    /// The marks, and the beginning of what stands at the one under the pointer.
    pub fn draw_marks(&self, window: &Window, cx: &mut Context<Self>) -> (Vec<AnyElement>, Option<AnyElement>) {
        let from = self.bounds.origin - point(PADDING, PADDING);
        // A terminal that was away meanwhile is not told that the pointer left.
        let over = self.marks.over.filter(|_| self.place_of_bar().contains(&window.mouse_position()));
        let newest = self.marks.marked.rows(Kind::Copy).next();
        let has_bar = self.rail().is_some();
        let (mut edges, mut marks, mut card) = (Vec::new(), Vec::new(), None);
        for Mark { of, place, middle } in self.all_marks() {
            let (kind, row) = of;
            let pointed = over == Some(of);
            // It is read from the terminal, so only where somebody gets it.
            let heard = pointed || kind == Kind::Prompt || window.is_a11y_active();
            let text = heard.then(|| self.text_of(of)).flatten().unwrap_or_default();
            let called = if kind == Kind::Prompt { text.clone() } else { row.to_string() };
            let kind_name = t(cx, kind_key(kind));
            let sign =
                div().absolute().left_0().right_0().top(middle - WIDTH / 2.).h(WIDTH).flex().items_center().justify_center();
            // The thumb may lie behind it, and has the colour of neither. The marks of prompts are
            // too many for that: they would hide it.
            if kind != Kind::Prompt {
                let edge = div().absolute().left(place.left() - from.x).top(place.top() + middle - from.y - EDGE / 2.);
                let edge = edge.debug_selector(|| format!("edge {} {row}", name_of(kind)));
                edges.push(edge.w(place.size.width).h(EDGE).bg(c(theme(cx).screen)).into_any_element());
            }
            let mark = div()
                .id((name_of(kind), row))
                .debug_selector(|| format!("{} {called}", name_of(kind)))
                .role(Role::Button)
                .aria_label(tf(cx, "pane.mark", &[("kind", &kind_name), ("text", &text)]))
                .absolute()
                .left(place.left() - from.x)
                .top(place.top() - from.y)
                .w(place.size.width)
                .h(place.size.height)
                .cursor_pointer()
                // Without the bar the terminal would get the press.
                .when(!has_bar, |d| d.block_mouse_except_scroll())
                .child(sign.child(shape(kind, pointed, newest == Some(row), cx)))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.marks.over = Some(of);
                    } else if this.marks.over == Some(of) {
                        this.marks.over = None;
                    }
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.marks.over = None;
                        cx.emit(TerminalEvent::MarkMenu(row, ev.position));
                    }),
                )
                // The bar below it gets the press as well: the thumb can be taken from here.
                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                    let pulled = matches!(ev, ClickEvent::Mouse(ev) if (ev.up.position.y - ev.down.position.y).abs() > PULLED);
                    if !pulled {
                        // Its card would lie over what was asked for.
                        this.marks.over = None;
                        this.go_to_mark(kind, row, cx);
                    }
                }));
            marks.push(mark.into_any_element());
            if pointed && !text.is_empty() {
                let goes_on = text.chars().count() >= LENGTH;
                let text = if goes_on { format!("{}…", text.trim_end()) } else { text };
                card = Some(self.draw_card(kind, text.into(), place.top() + middle - from.y, cx));
            }
        }
        // All of them below every mark: those of its neighbours cut off nothing of one.
        edges.append(&mut marks);
        (edges, card)
    }

    /// Beside its mark and inside the pane. The mouse goes through it.
    fn draw_card(&self, kind: Kind, text: SharedString, middle: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let high = self.bounds.size.height + 2. * PADDING;
        let (beside, edge) = (px(20.), px(4.));
        let place = div().absolute().left(PADDING).right(PADDING + px(8.)).flex().justify_end();
        let place = if middle < high / 2. {
            place.top((middle - beside).max(edge)).bottom(edge).items_start()
        } else {
            place.top(edge).bottom((high - middle - beside).max(edge)).items_end()
        };
        let card = div()
            .debug_selector(|| format!("{} card", name_of(kind)))
            .w(u(CARD_WIDTH))
            .max_w_full()
            .max_h_full()
            .overflow_hidden()
            .px(u(12.))
            .py(u(9.))
            .bg(c(t_.raised))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(6.))
            .shadow_md()
            .text_size(u(13.))
            .line_height(u(18.))
            .text_color(c(t_.text))
            .child(small(cx).child(t(cx, kind_key(kind))))
            .child(div().min_w_0().line_clamp(LINES).child(text));
        deferred(place.child(card)).into_any_element()
    }
}

/// What a mark looks like: each kind has a shape of its own besides its colour.
fn shape(kind: Kind, pointed: bool, newest: bool, cx: &gpui::App) -> Div {
    let colour = c(theme(cx).mark(kind));
    let (wide, high) = match kind {
        Kind::Prompt => (WIDTH, px(if pointed { 4. } else { 2. })),
        Kind::Pin if !pointed => (px(6.), px(6.)),
        Kind::Copy if !pointed && !newest => (px(5.), px(5.)),
        _ => (WIDTH, WIDTH),
    };
    let sign = div().w(wide).h(high);
    match kind {
        Kind::Prompt => sign.rounded(px(1.)).bg(colour),
        Kind::Pin => sign.rounded_full().bg(colour),
        Kind::Copy => sign.border_1().border_color(colour),
    }
}

impl Shell {
    /// Whether a command about places in the terminal in front would find one; every other command
    /// may be done.
    pub fn leads_somewhere(&self, command: Command, cx: &gpui::App) -> bool {
        let there: fn(&TerminalView) -> bool = match command {
            Command::EarlierPrompt => |view| view.has_prompt(true),
            Command::LaterPrompt => |view| view.has_prompt(false),
            Command::PinLine => |view| view.line_to_pin(None).is_some(),
            Command::Places => TerminalView::has_places,
            _ => return true,
        };
        let view = self.current().and_then(|id| self.views.get(&id));
        view.is_some_and(|(view, _)| there(view.read(cx)))
    }

    pub fn go_to_mark(&mut self, id: &str, kind: Kind, row: usize, cx: &mut Context<Self>) {
        if let Some((view, _)) = self.views.get(id) {
            view.update(cx, |view, cx| view.go_to_mark(kind, row, cx));
        }
    }

    /// The list of the pinned lines in a terminal and of those that text was copied from.
    pub fn open_places(&mut self, id: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = self.views.get(id) else { return };
        let item = |(kind, row, text): (Kind, usize, String)| MenuItem::Place(id.to_owned(), kind, row, text.into());
        let items: Vec<_> = view.read(cx).places().into_iter().map(item).collect();
        if !items.is_empty() {
            self.open_overlay(Overlay::Menu { title: t(cx, "pane.places"), items, at, chosen: 0 }, window, cx);
        }
    }

    /// The list of the last prompts to the agent in a terminal, the newest first.
    pub fn open_prompts(&mut self, id: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = self.views.get(id) else { return };
        let item = |prompt: &Prompt| MenuItem::Prompt(id.to_owned(), prompt.row, printable(&prompt.text).into());
        let items: Vec<_> = view.read(cx).prompts().iter().rev().map(item).collect();
        if !items.is_empty() {
            self.open_overlay(Overlay::Menu { title: t(cx, "pane.prompts"), items, at, chosen: 0 }, window, cx);
        }
    }
}
