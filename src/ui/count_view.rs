//! How the question about the daily count looks (`count-1` 3.1), and its part of the page about
//! updates (4).
use gpui::{Context, Div, Font, FontWeight, SharedString, Stateful, TextRun, Toggled, Window, div, prelude::*, px, svg};
use weavr_app_model::text::Lang;
use weavr_client::CountView;

use super::count::{day_words, state_of};
use super::parts::{Kind, button, icon, read, small, telling_with, wrap};
use super::settings_view::{setting_said, switch};
use super::shell::{Shell, TITLE_HEIGHT};
use super::stops::{Stops, to_its_top};
use super::style::{Style, c, mono_font, t, tf, theme, u, ui_font};

/// The parts of the band, in the lengths of `u`: beside and above its content, the sign and what is
/// after it, a line of text, between the text and the buttons, the buttons.
const SIDE: f32 = 16.;
const EDGE: f32 = 12.;
const SIGN: f32 = 18.;
const GAP: f32 = 12.;
const LINE: f32 = 18.;
const APART: f32 = 10.;
const BUTTONS: f32 = 30.;
const BORDER: f32 = 2.;
/// Yes and No are as wide as each other in every language.
const ANSWER: f32 = 88.;

/// All of what a yes is about (Q-7).
fn question(cx: &gpui::App) -> SharedString {
    format!("{} {}", t(cx, "count.question"), t(cx, "count.change")).into()
}

impl Shell {
    /// What the whole question needs here: it is never cut.
    pub fn measure_count(&mut self, window: &Window, cx: &gpui::App) {
        let room = self.main_width(window) - 2. * SIDE - SIGN - GAP;
        let title = lines(&t(cx, "count.title"), ui_font(FontWeight::SEMIBOLD), room, window);
        let text = lines(&question(cx), ui_font(FontWeight::NORMAL), room, window);
        self.count.needs = 2. * EDGE + (title + text) as f32 * LINE + APART + BUTTONS + BORDER;
    }

    /// Never more than half of the window below its title. If the window became smaller since the
    /// question came, its text is scrolled.
    pub fn count_height(&self, window: &Window) -> f32 {
        self.count.needs.min((Self::height(window) - TITLE_HEIGHT) / 2.)
    }

    /// Beside the work, which goes on: it takes no keyboard.
    pub fn draw_count_band(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let (title, text) = (t(cx, "count.title"), question(cx));
        let words = div()
            .id("count-words")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(wrap(title.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(wrap(text.clone()));
        // First, so that the first stop of the keyboard is neither yes nor no.
        let what = button("count-sent", t(cx, "count.what"), Kind::Plain, cx)
            .border_color(gpui::transparent_black())
            .text_color(c(t_.muted))
            // Its words begin where those of the question do.
            .px_0()
            .ml(u(SIGN + GAP - 1.))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.steady("band") {
                    this.show_what_is_sent(window, cx);
                }
            }));
        let answer = |id: &'static str, label: &str, yes: bool, cx: &mut Context<Self>| {
            let same = button(id, t(cx, label), Kind::Plain, cx).w(u(ANSWER)).justify_center();
            // The line comes by itself, over what somebody was about to click.
            same.on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("band") {
                    this.answer_count(yes, window, cx);
                }
            }))
        };
        let answers = [("count-yes", "count.answer_yes", true), ("count-no", "count.answer_no", false)];
        let answers = answers.map(|(id, label, yes)| answer(id, label, yes, cx));
        let above = div().flex_1().min_h_0().flex().gap(u(GAP)).child(icon("question", SIGN, c(t_.muted))).child(words);
        let row = div().flex_none().h(u(BUTTONS)).flex().items_center().gap(u(GAP));
        telling_with(div().id("band"), title, text)
            .h(u(self.band_height(window)))
            .flex_none()
            .px(u(SIDE))
            .py(u(EDGE))
            .flex()
            .flex_col()
            .gap(u(APART))
            .bg(c(t_.raised))
            .border_b_2()
            .border_color(c(t_.border))
            .child(above)
            .child(row.child(what).child(div().flex_1()).children(answers))
    }

    /// Its part of the page about updates; nothing with a service that takes no answer.
    pub fn draw_count(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.knows_the_count() {
            return None;
        }
        let view = self.count.view.as_ref();
        let lead = to_its_top(self.count.leads.clone(), cx.global::<Stops>().scroll.clone());
        let part = div().relative().child(lead).border_b_1().border_color(c(theme(cx).line)).pb(u(10.));
        let name = t(cx, "count.switch");
        let flip = view.map(|view| match (view.on, self.count.may_change()) {
            (on, true) => switch("count", on, name.clone(), cx)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.steady("step") {
                        this.answer_count(!on, window, cx);
                    }
                }))
                .into_any_element(),
            (_, false) => fixed("count-fixed", name.clone(), cx).into_any_element(),
        });
        let row = setting_said(name.clone(), question(cx), div().flex_none().children(flip), cx).border_b_0().pb(u(6.));
        let part = part.child(row);
        Some(match view {
            Some(view) => part.child(self.draw_count_state(view, cx)),
            None => part,
        })
    }

    /// How it is, when something went last, and on demand exactly what goes.
    fn draw_count_state(&self, view: &CountView, cx: &mut Context<Self>) -> Div {
        let said = |text: SharedString| read(wrap(text.clone()), text);
        let last = match &view.last_day {
            Some(day) => tf(cx, "count.last", &[("day", &day_words(day, cx.global::<Style>().texts.lang == Lang::Tr))]),
            None => t(cx, "count.never"),
        };
        let what = button("count-what", t(cx, "count.what"), Kind::Plain, cx).aria_expanded(self.count.opened).on_click(
            cx.listener(|this, _, _, cx| {
                this.count.opened = !this.count.opened;
                cx.notify();
            }),
        );
        let state = div().line_height(u(LINE)).child(said(t(cx, state_of(view))));
        let state = state.child(small(cx).mt(u(2.)).child(said(last))).child(div().mt(u(8.)).flex().child(what));
        if !self.count.opened {
            return state;
        }
        let lines = view.messages.iter().map(|line| {
            let line = SharedString::from(line.clone());
            div().py(u(3.)).font(mono_font(false, false, cx)).text_size(u(12.)).child(said(line))
        });
        let lines: Vec<_> = lines.collect();
        let copy = self.copy_button("count-copy", "talk.copy", view.messages.join("\n"), cx);
        let shown = div().mt(u(6.)).px(u(10.)).py(u(6.)).rounded(u(5.)).bg(c(theme(cx).base)).children(lines);
        state
            .child(div().mt(u(10.)).child(said(t(cx, if view.on { "count.today" } else { "count.would" }))))
            .child(shown)
            .child(div().mt(u(8.)).flex().child(copy))
            .child(small(cx).mt(u(8.)).child(said(t(cx, "count.sent"))))
    }
}

/// A switch where it cannot be moved from here. It is off then.
pub fn fixed(id: &'static str, name: SharedString, cx: &gpui::App) -> Stateful<Div> {
    let picture = svg().path("switch-off").w(u(34.)).h(u(18.)).text_color(c(theme(cx).border));
    div()
        .id(id)
        .debug_selector(|| format!("fixed {name}"))
        .role(gpui::Role::Switch)
        .aria_label(name)
        .aria_toggled(Toggled::False)
        .p(u(3.))
        .flex()
        .items_center()
        .gap(u(8.))
        .opacity(0.5)
        .child(small(cx).child(wrap(t(cx, "switch.off"))))
        .child(picture)
}

/// How many lines a text of the usual size is broken into.
fn lines(text: &SharedString, font: Font, room: f32, window: &Window) -> usize {
    let scale = Shell::scale(window);
    let run = TextRun { len: text.len(), font, ..Default::default() };
    let shaped = window.text_system().shape_text(text.clone(), px(13. * scale), &[run], Some(px(room * scale)), None);
    shaped.map_or(1, |all| all.iter().map(|line| line.wrap_boundaries().len() + 1).sum())
}
