//! One question of this person to a teammate's agent, in the panel of questions.
use gpui::{ClipboardItem, Context, Div, FontWeight, SharedString, div, prelude::*};
use weavr_app_model::asked::{Asked, By, State};
use weavr_client::Request;

use super::parts::{Kind, button, small, telling, wrap};
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};

impl Shell {
    /// The question and how it stands, for a screen reader.
    fn asked_said(&self, a: &Asked, cx: &gpui::App) -> String {
        let terminal = self.name_of_asked(a);
        let who = [("who", a.owner.as_str()), ("terminal", terminal.as_str())];
        let answer = match &a.state {
            State::Answered { text, .. } => format!("{} {text}", t(cx, "asked.answer")),
            _ => state(a, false, cx).into(),
        };
        format!("{} {} {answer}", tf(cx, "asked.you_asked", &who), a.text)
    }

    pub fn draw_asked(&self, a: &Asked, cx: &mut Context<Self>) -> Div {
        let terminal = self.name_of_asked(a);
        let who = [("who", a.owner.as_str()), ("terminal", terminal.as_str())];
        let muted = c(theme(cx).muted);
        let how = self.asked_said(a, cx);
        let mut content = telling(div().id("asked"), how)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(wrap(tf(cx, "asked.you_asked", &who))))
            .child(self.draw_text(a.text.clone().into(), cx));
        // Closing changes nothing, so the keyboard starts there.
        let close = button("later", t(cx, "button.close"), Kind::Plain, cx).track_focus(&self.panel).on_click(cx.listener(
            move |this, _, window, cx| {
                // It opens by itself after Enter: a second Enter was not meant for this button.
                if this.steady("questions") {
                    this.close_overlay(window, cx);
                }
            },
        ));
        let mut buttons = div().mt(u(14.)).flex().flex_wrap().gap(u(8.)).child(close).child(div().flex_1());
        let below: SharedString = match &a.state {
            State::OnItsWay => tf(cx, "asked.on_its_way", &who),
            State::Arrived => tf(cx, "asked.arrived", &who),
            State::WaitsForOwner => tf(cx, "asked.waits_for_owner", &who),
            State::Ended(how) => tf(cx, how, &who),
            State::Answered { text, by } => {
                content = content
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, "asked.answer"))))
                    .child(self.draw_text(text.clone().into(), cx));
                let text = text.clone();
                buttons = buttons.child(button("copy-answer", t(cx, "asked.copy"), Kind::Plain, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        this.say(t(cx, "team.copied"), None, false, cx);
                    },
                )));
                match by {
                    By::Agent => t(cx, "asked.from_agent"),
                    By::Apart => t(cx, "asked.from_apart"),
                    By::Owner => tf(cx, "asked.from_owner", &who),
                }
            }
        };
        if a.waits() {
            let request_id = a.id.clone();
            buttons = buttons.child(button("take-back", t(cx, "asked.take_back"), Kind::Plain, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    if this.steady("questions") {
                        this.ask(Request::CancelRequest { request_id: request_id.clone() }, window, cx, |_, _, _, _| {});
                    }
                },
            )));
        }
        content = content.child(wrap(below).line_height(u(18.)).text_color(muted));
        div().flex_1().min_h_0().flex().flex_col().child(content).child(buttons)
    }
}

/// A few words for the list, `new` until it is read.
pub fn state(a: &Asked, new: bool, cx: &gpui::App) -> SharedString {
    t(
        cx,
        match a.state {
            State::OnItsWay => "asked.short_on_its_way",
            State::Arrived => "asked.short_arrived",
            State::WaitsForOwner => "asked.short_waits_for_owner",
            State::Answered { .. } if new => "asked.short_new",
            State::Answered { .. } => "asked.short_answered",
            State::Ended("asked.declined") => "asked.short_declined",
            State::Ended("asked.cancelled") => "asked.short_cancelled",
            State::Ended(_) => "asked.short_no_answer",
        },
    )
}

/// Over a part of the list, when both parts are there.
pub fn part(key: &str, cx: &gpui::App) -> Div {
    small(cx).px(u(12.)).pt(u(8.)).pb(u(3.)).child(wrap(t(cx, key)))
}
