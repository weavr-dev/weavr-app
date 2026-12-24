//! Offers the Weavr skill for an agent that runs here and does not have it, or has the one of
//! another version (`adapter-12`): a line over the terminals that nobody has to answer. A copy
//! that a person changed is left alone, and is no reason to ask.
use std::sync::Arc;

use gpui::{Context, FontWeight, Stateful, Window, div, prelude::*};
use weavr_types::Provider;

use super::parts::{Kind, button, cut, icon};
use super::shell::Shell;
use super::style::{c, t, tf, theme};
use crate::skill::{self, Ask, Place, State};

#[derive(Default)]
pub struct Teaching {
    /// The `weavr` program beside this one; without it nothing is offered.
    pub weavr: Option<Arc<dyn Ask>>,
    /// Somebody looked, once in the life of this window.
    asked: bool,
    places: Vec<Place>,
}

impl Shell {
    fn running_tools(&self) -> Vec<Provider> {
        let runs = |tool: &Provider| self.terminals.iter().any(|x| x.agent.as_deref() == Some(tool.name()));
        Provider::ALL.into_iter().filter(runs).collect()
    }

    /// When the first agent runs, looks whether it has the skill.
    pub fn look_for_skill(&mut self, cx: &mut Context<Self>) {
        if self.teaching.asked || !self.settings.offer_skill || self.running_tools().is_empty() {
            return;
        }
        let Some(weavr) = self.teaching.weavr.clone() else { return };
        self.teaching.asked = true;
        let found = cx.background_executor().spawn(async move { skill::look(&*weavr) });
        cx.spawn(async move |this, cx| {
            let found = found.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.teaching.places = found;
                cx.notify();
            });
        })
        .detach();
    }

    /// The first agent that runs and would learn something from this version's skill.
    pub fn untaught(&self) -> Option<(Provider, State)> {
        if !self.settings.offer_skill {
            return None;
        }
        self.running_tools().into_iter().find_map(|tool| {
            let place = self.teaching.places.iter().find(|place| place.is_for(tool))?;
            matches!(place.state, State::Missing | State::Outdated).then_some((tool, place.state))
        })
    }

    fn teach(&mut self, tool: Provider, cx: &mut Context<Self>) {
        let Some(weavr) = self.teaching.weavr.clone() else { return };
        // The line goes at once; it comes back only if another tool still lacks it.
        self.teaching.places.clear();
        let done = cx.background_executor().spawn(async move { skill::install(&*weavr) });
        cx.spawn(async move |this, cx| {
            let found = done.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                let there = found.iter().any(|place| place.is_for(tool) && place.state == State::Current);
                let words = if there { "teach.done" } else { "teach.failed" };
                this.say(t(cx, words), None, !there, cx);
                this.teaching.places = if there { found } else { Vec::new() };
            });
        })
        .detach();
        cx.notify();
    }

    pub fn draw_teaching(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let (tool, state) = self.untaught()?;
        let t_ = theme(cx);
        let (words, does) = match state {
            State::Outdated => ("teach.outdated", "teach.update"),
            _ => ("teach.missing", "teach.install"),
        };
        let title = tf(cx, words, &[("tool", tool.name())]);
        let said = div()
            .child(cut(title.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(cut(t(cx, "teach.what")).text_color(c(t_.muted)));
        let later = button("teach-later", t(cx, "offer.not_now"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.teaching.places.clear();
            cx.notify();
        }));
        // The line comes by itself, over what somebody was about to click.
        let never = button("teach-never", t(cx, "teach.never"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
            if this.steady("band") {
                this.set(window, cx, |s| s.offer_skill = false);
            }
        }));
        let teach = button("teach", t(cx, does), Kind::Main, cx).on_click(cx.listener(move |this, _, _, cx| {
            if this.steady("band") {
                this.teach(tool, cx);
            }
        }));
        let buttons = [later, never, teach].map(IntoElement::into_any_element).into();
        Some(self.band(t_.accent, icon("question", 18., c(t_.accent)), title, said, buttons, window, cx))
    }
}
