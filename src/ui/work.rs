//! What an agent runs in the background: one row for each piece, below the agent.
use gpui::{Context, Div, ElementId, SharedString, Stateful, div, prelude::*};
use weavr_app_model::tree::Background;
use weavr_types::Kind;

use super::agents::badge;
use super::column::{below, tree_row};
use super::parts::{cut, icon, small};
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};

/// What kind of work it is, where that is known.
pub fn kind_words(work: &Background, cx: &gpui::App) -> Option<SharedString> {
    match work.child.kind {
        Kind::Shell => Some(t(cx, "work.command")),
        Kind::Monitor => Some(t(cx, "work.monitor")),
        Kind::Subagent => Some(tf(cx, "work.subagent", &[("tool", work.agent.as_deref()?)])),
        Kind::Task => None,
    }
}

/// The picture for that: a sub-agent has the one of the tool that runs it.
pub fn draw_kind(work: &Background, cx: &gpui::App) -> Stateful<Div> {
    let (name, picture) = match (work.child.kind, &work.agent) {
        (Kind::Subagent, Some(agent)) => return badge(&work.terminal, Some(agent), cx),
        (Kind::Shell, _) => ("command", "terminal"),
        _ => ("other work", "sign-background"),
    };
    let place = div().id("kind").debug_selector(|| format!("icon of {name}")).size(u(18.)).flex_none();
    place.flex().items_center().justify_center().child(icon(picture, 14., c(theme(cx).muted)))
}

impl Shell {
    pub fn draw_work_row(
        &self,
        id: impl Into<ElementId>,
        work: Background,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let runs = t(cx, "tree.child");
        let name = work.child.name.clone().map(SharedString::from);
        let said = [name.clone(), kind_words(&work, cx), Some(runs.clone())];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let name = name.unwrap_or(runs);
        tree_row(id, false, chosen, cx)
            .debug_selector(|| format!("work {name}"))
            .aria_label(said)
            .h(u(22.))
            // Its icon and its words stand where those of a helper with a terminal do.
            .pl(below(work.depth + 1) + u(22.))
            .child(draw_kind(&work, cx))
            .child(small(cx).flex_1().min_w_0().child(cut(name)))
            .on_click(cx.listener(move |this, _, window, cx| this.look_into(work.clone(), window, cx)))
    }
}
