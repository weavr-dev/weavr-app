//! The marks beside a terminal, one for each of the last prompts to the agent in it, and the ways
//! by keyboard and menu to the same places. They lie over the bar at the right; without a history
//! there is no bar, and none of this is offered.
use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Pixels, Point, Role, SharedString, Window, deferred, div, point, prelude::*, px,
    size,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::marks::{MOST, places};
use weavr_app_model::text::printable;

use super::overlay::{MenuItem, Overlay};
use super::shell::{Shell, notify_if_seen};
use super::style::{c, t, tf, theme, u};
use super::terminal::{PADDING, TerminalView};
use crate::earlier::{Earlier, LENGTH, Prompt};

/// The outermost pixels beside a terminal belong to the border between two panes.
const WIDTH: Pixels = px(7.);
/// How far above and below its middle a mark can be pressed, where no other one is near.
const REACH: f32 = 6.;
/// Farther than this the mouse pulled the thumb that lies there, too.
const PULLED: Pixels = px(2.);
const CARD_WIDTH: f32 = 300.;
/// Lines of a prompt that its card shows.
const LINES: usize = 5;

/// The last prompts of one terminal. They are only here, and go with it.
#[derive(Default)]
pub struct Marks {
    earlier: Earlier,
    /// A look at new output is under way.
    awaited: bool,
    /// The prompt whose mark is under the pointer, by its row.
    over: Option<usize>,
}

impl Marks {
    /// Another width or height: its rows may be others now.
    pub fn laid_out_anew(&mut self) {
        self.earlier.again();
    }
}

/// Where a mark can be pressed, and how far below the upper end of that its middle is.
struct Mark {
    prompt: Prompt,
    place: Bounds<Pixels>,
    middle: Pixels,
}

impl TerminalView {
    pub fn set_agent(&mut self, agent: Option<&str>) {
        if self.agent.as_deref() != agent {
            self.agent = agent.map(|agent| agent.to_owned().into());
            self.marks = Marks { awaited: self.marks.awaited, ..Marks::default() };
        }
    }

    /// The last prompts to the agent, the oldest first; none where the terminal cannot go back.
    pub fn prompts(&self) -> &[Prompt] {
        let all = self.marks.earlier.prompts();
        let gone = self.screen.gone();
        let there = if self.rail().is_some() { all.partition_point(|prompt| prompt.row < gone) } else { all.len() };
        &all[there..]
    }

    /// Reads the prompts when something came since the last time. It is asked only while the
    /// terminal is drawn, so nothing is read of one that nobody sees.
    pub fn look_for_prompts(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agent.clone().filter(|_| self.rail().is_some()) else { return };
        let now = cx.background_executor().now();
        let Some(due) = self.marks.earlier.due(self.version(), now) else { return };
        let wait = due.saturating_duration_since(now);
        if wait.is_zero() {
            let screen = self.screen.clone();
            self.marks.earlier.read(&screen, &agent, MOST, now);
        } else if !std::mem::replace(&mut self.marks.awaited, true) {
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
        if self.agent.is_some() {
            let view = cx.entity();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
    }

    fn all_marks(&self) -> Vec<Mark> {
        let Some((rail, oldest)) = self.drawn_rail() else { return Vec::new() };
        // Of a rail that somebody holds, the rows that came since lie beyond its end.
        let on_it = |prompt: &&Prompt| (oldest..oldest + rail.above + rail.page).contains(&prompt.row);
        let prompts: Vec<&Prompt> = self.prompts().iter().filter(on_it).collect();
        let rows: Vec<usize> = prompts.iter().map(|prompt| prompt.row - oldest).collect();
        let at = places(&rail, &rows);
        let mark = |(i, prompt): (usize, &&Prompt)| {
            let to = |next: Option<&f32>| next.map_or(REACH, |next| REACH.min((next - at[i]).abs() / 2.));
            let (above, below) = (to(i.checked_sub(1).and_then(|i| at.get(i))), to(at.get(i + 1)));
            let from = point(self.bounds.right(), self.bounds.top() + px(at[i] - above));
            Mark { prompt: (*prompt).clone(), place: Bounds::new(from, size(WIDTH, px(above + below))), middle: px(above) }
        };
        prompts[prompts.len() - at.len()..].iter().enumerate().map(mark).collect()
    }

    /// Where each mark can be pressed, and the row of its prompt. The oldest first.
    pub fn marks(&self) -> Vec<(usize, Bounds<Pixels>)> {
        self.all_marks().into_iter().map(|mark| (mark.prompt.row, mark.place)).collect()
    }

    /// The row of the prompt whose mark is here.
    pub fn mark_at(&self, at: Point<Pixels>) -> Option<usize> {
        self.marks().into_iter().find(|(_, place)| place.contains(&at)).map(|(row, _)| row)
    }

    /// Scrolls to the prompt in this row. If the agent has drawn something else there meanwhile,
    /// the view stays where it is.
    pub fn go_to_prompt(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompts().iter().find(|prompt| prompt.row == row).cloned() else { return };
        let screen = self.screen.clone();
        if self.marks.earlier.show(&screen, &prompt) {
            self.scrolled_away(cx);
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

    /// The marks, and the beginning of the prompt under the pointer.
    pub fn draw_marks(&self, window: &Window, cx: &mut Context<Self>) -> (Vec<AnyElement>, Option<AnyElement>) {
        let from = self.bounds.origin - point(PADDING, PADDING);
        // A terminal that was away meanwhile is not told that the pointer left.
        let over = self.marks.over.filter(|_| self.place_of_bar().contains(&window.mouse_position()));
        let colour = c(theme(cx).accent);
        let (mut marks, mut card) = (Vec::new(), None);
        for Mark { prompt, place, middle } in self.all_marks() {
            let (row, text) = (prompt.row, printable(&prompt.text));
            let pointed = over == Some(row);
            let high = px(if pointed { 4. } else { 2. });
            let mark = div()
                .id(("prompt", row))
                .debug_selector(|| format!("prompt {text}"))
                .role(Role::Button)
                .aria_label(tf(cx, "pane.prompt", &[("text", &text)]))
                .absolute()
                .left(place.left() - from.x)
                .top(place.top() - from.y)
                .w(place.size.width)
                .h(place.size.height)
                .cursor_pointer()
                .child(div().absolute().left_0().right_0().top(middle - high / 2.).h(high).rounded(px(1.)).bg(colour))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.marks.over = Some(row);
                    } else if this.marks.over == Some(row) {
                        this.marks.over = None;
                    }
                    cx.notify();
                }))
                // The bar below it gets the press as well: the thumb can be taken from here.
                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                    let pulled = matches!(ev, ClickEvent::Mouse(ev) if (ev.up.position.y - ev.down.position.y).abs() > PULLED);
                    if !pulled {
                        // Its card would lie over what was asked for.
                        this.marks.over = None;
                        this.go_to_prompt(row, cx);
                    }
                }));
            marks.push(mark.into_any_element());
            if pointed {
                let goes_on = text.chars().count() >= LENGTH;
                let text = if goes_on { format!("{}…", text.trim_end()) } else { text };
                card = Some(self.draw_card(text.into(), place.top() + middle - from.y, cx));
            }
        }
        (marks, card)
    }

    /// Beside its mark and inside the pane. The mouse goes through it.
    fn draw_card(&self, text: SharedString, middle: Pixels, cx: &mut Context<Self>) -> AnyElement {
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
            .debug_selector(|| "prompt card".into())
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
            .child(div().min_w_0().line_clamp(LINES).child(text));
        deferred(place.child(card)).into_any_element()
    }
}

impl Shell {
    /// Whether a command that goes to a prompt would find one; every other command may be done.
    pub fn leads_to_a_prompt(&self, command: Command, cx: &gpui::App) -> bool {
        let earlier = match command {
            Command::EarlierPrompt => true,
            Command::LaterPrompt => false,
            _ => return true,
        };
        let view = self.current().and_then(|id| self.views.get(&id));
        view.is_some_and(|(view, _)| view.read(cx).has_prompt(earlier))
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
