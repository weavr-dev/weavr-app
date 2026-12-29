//! The eye of what is shared: whether a teammate's question is being answered there now, or
//! waits for this person, and whether a teammate is there. The same in the list and in the head of the
//! pane.
use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{Animation, AnimationExt, ClickEvent, Context, Div, Role, SharedString, Stateful, Svg, Window, div, prelude::*};
use weavr_app_model::panes;
use weavr_app_model::questions::State;
use weavr_types::Tab;

use super::parts::{cut, icon, small, tip};
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};

/// From one side to the other and back.
const LOOKS: Duration = Duration::from_millis(2400);
/// How far, of its width.
const FAR: f32 = 0.16;
/// So much of a question is said with it.
const SAID: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eye {
    /// Shared, and nobody is there.
    Open,
    /// An agent reads there for a teammate's question.
    Reads { from: String, question: String },
    /// A teammate has the terminal itself before them (`remote-2`).
    Watched { who: String, types: bool },
    /// A question waits for this person.
    Asks { from: String, question: String, text: String },
}

impl Eye {
    fn question(&self) -> Option<&String> {
        match self {
            Eye::Open | Eye::Watched { .. } => None,
            Eye::Reads { question, .. } | Eye::Asks { question, .. } => Some(question),
        }
    }
}

impl Shell {
    /// `None`: nobody else reaches this terminal.
    pub fn eye_of(&self, id: &str) -> Option<Eye> {
        let here = || self.questions.iter().filter(|q| q.terminal_id == id);
        if let Some(q) = here().find(|q| q.needs_owner()) {
            return Some(Eye::Asks { from: q.from.clone(), question: q.id.clone(), text: q.text.clone() });
        }
        if let Some(there) = self.watched_by(id) {
            return Some(there);
        }
        // One that waits for its turn is not being read yet.
        if let Some(q) = here().find(|q| matches!(q.state, State::Answering(_)) && !q.queued) {
            return Some(Eye::Reads { from: q.from.clone(), question: q.id.clone() });
        }
        self.terminal(id).is_some_and(|terminal| terminal.shared).then_some(Eye::Open)
    }

    /// Who is there now, those who may type first: "@deniz", or "@deniz +1".
    fn watched_by(&self, id: &str) -> Option<Eye> {
        let mut here: Vec<_> = self.guests().into_iter().filter(|g| g.session == id && g.since.is_some()).collect();
        here.sort_by_key(|guest| !guest.types);
        let first = here.first()?;
        let who = if here.len() > 1 { format!("{} +{}", first.login, here.len() - 1) } else { first.login.clone() };
        Some(Eye::Watched { who, types: first.types })
    }

    /// Of a tab: that of the pane which needs its owner most.
    pub fn eye_of_tab(&self, tab: &Tab) -> Option<Eye> {
        let needs = |eye: &Eye| match eye {
            Eye::Open => 0,
            Eye::Reads { .. } => 1,
            Eye::Watched { .. } => 2,
            Eye::Asks { .. } => 3,
        };
        panes::terminals_in(tab).iter().filter_map(|id| self.eye_of(id)).max_by_key(needs)
    }

    pub fn eye_words(&self, eye: &Eye, cx: &gpui::App) -> SharedString {
        match eye {
            Eye::Open => t(cx, "share.mark"),
            Eye::Reads { from, .. } => tf(cx, "eye.reads", &[("who", from)]),
            Eye::Watched { who, types } => tf(cx, if *types { "eye.types" } else { "eye.watches" }, &[("who", who)]),
            Eye::Asks { from, text, .. } => {
                let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let mut short: String = line.chars().take(SAID).collect();
                if short.len() < line.len() {
                    short.push('…');
                }
                tf(cx, "eye.asks", &[("who", from), ("question", &short)])
            }
        }
    }

    /// Beside the eye, where its question has no room.
    fn eye_word(&self, eye: &Eye, cx: &gpui::App) -> SharedString {
        match eye {
            Eye::Asks { from, .. } => tf(cx, "eye.asks_short", &[("who", from)]),
            _ => self.eye_words(eye, cx),
        }
    }

    /// The same with words, for the head of a pane. Where they have no room the eye is still whole.
    pub fn draw_eye_with_words(&self, id: &str, eye: &Eye, cx: &mut Context<Self>) -> Stateful<Div> {
        let (colour, word) = (c(theme(cx).text), cut(self.eye_word(eye, cx)));
        let button = small(cx).flex().items_center().gap(u(5.)).px(u(6.)).text_color(colour);
        let button = self.eye_button(button.id("shared"), "head eye", id, eye, cx).child(drawn(eye, 14., cx)).child(word);
        button.flex_shrink(1.).min_w(u(26.))
    }

    /// The eye of a terminal as a button; a click leads to the question, or to the share.
    pub fn draw_eye(&self, id: &str, eye: &Eye, cx: &mut Context<Self>) -> Stateful<Div> {
        self.eye_button(div().id("eye"), "eye", id, eye, cx).child(drawn(eye, 13., cx))
    }

    fn eye_button(&self, part: Stateful<Div>, place: &str, id: &str, eye: &Eye, cx: &mut Context<Self>) -> Stateful<Div> {
        let words = self.eye_words(eye, cx);
        let (terminal, question) = (id.to_owned(), eye.question().cloned());
        part.debug_selector(|| format!("{place} {id} {}", state_of(eye)))
            .role(Role::Button)
            .aria_label(words.clone())
            .tooltip(tip(words))
            .flex_none()
            .cursor_pointer()
            // The row below it is not meant.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, window: &mut Window, cx| {
                cx.stop_propagation();
                match &question {
                    Some(question) => this.open_questions(Some(question.clone()), window, cx),
                    None => this.open_share(&terminal, window, cx),
                }
            }))
    }
}

pub fn state_of(eye: &Eye) -> &'static str {
    match eye {
        Eye::Open => "open",
        Eye::Reads { .. } => "reads",
        Eye::Watched { .. } => "watched",
        Eye::Asks { .. } => "asks",
    }
}

/// Told apart without colour too: it moves or has a line below it, it stands in a filled field, or it
/// has a mark.
fn drawn(eye: &Eye, size: f32, cx: &gpui::App) -> Div {
    if matches!(eye, Eye::Reads { .. }) {
        if cx.reduce_motion() {
            return still(eye, size, cx).debug_selector(|| "still eye".into());
        }
        let looks = Animation::new(LOOKS).repeat();
        let (whole, lid, pupil) = parts(size, cx);
        let moved = pupil.with_animation("looks", looks, move |pupil, at| pupil.left(u(size * FAR * (at * TAU).sin())));
        return whole.child(lid).child(moved);
    }
    still(eye, size, cx)
}

fn parts(size: f32, cx: &gpui::App) -> (Div, Svg, Svg) {
    let part = |name| icon(name, size, c(theme(cx).danger));
    (div().relative().flex_none().size(u(size)), part("eye"), part("pupil").absolute().top_0().left_0())
}

/// The same without a movement, which would draw all of the window again and again.
pub fn still(eye: &Eye, size: f32, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let (whole, lid, pupil) = parts(size, cx);
    match eye {
        Eye::Reads { .. } => whole.child(icon("eye-reads", size, c(t_.danger))),
        Eye::Watched { .. } => {
            let part = |name| icon(name, size, c(t_.on_fill)).absolute().top_0().left_0();
            let field = div().absolute().top(u(-1.)).left(u(-2.)).w(u(size + 4.)).h(u(size + 2.)).rounded(u(3.));
            whole.child(field.bg(c(t_.danger))).child(part("eye")).child(part("pupil"))
        }
        Eye::Asks { .. } => {
            let mark = div().absolute().top(u(-size * 0.1)).right(u(-size * 0.1)).size(u(size * 0.5)).rounded_full();
            whole.child(lid).child(pupil).child(mark.bg(c(t_.warning)).border_1().border_color(c(t_.raised)))
        }
        Eye::Open => whole.child(lid).child(pupil),
    }
}
