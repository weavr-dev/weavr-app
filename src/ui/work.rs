//! What an agent runs in the background: one row for each piece, below the agent.
use gpui::{Context, Div, ElementId, SharedString, Stateful, div, prelude::*};
use weavr_app_model::settings::Strip;
use weavr_app_model::text::printable;
use weavr_app_model::tree::Background;
use weavr_app_model::watch::Mark;
use weavr_types::{Child, Kind};

use super::agents::badge;
use super::column::{below, tree_row};
use super::parts::{cut, icon, sign, small};
use super::shell::Shell;
use super::strip::{CORNER, Little, little_row};
use super::style::{c, t, tf, theme, u};

/// Where the title leaves less than this, a row does not say what its sub-agent does: a few letters
/// of that tell nothing.
const LEAST: f32 = 40.;

/// What a sub-agent does now (`adapter-11` in the core, K-7). A program wrote it.
pub fn doing(child: &Child) -> Option<SharedString> {
    let words = printable(child.doing.as_deref()?).split_whitespace().collect::<Vec<_>>().join(" ");
    (!words.is_empty()).then(|| words.into())
}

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
        strip: Option<Strip>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = work.child.name.clone().map(SharedString::from);
        let said = [name.clone(), kind_words(&work, cx), Some(t(cx, "tree.child"))];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        // As its window calls it.
        let name = name.unwrap_or_else(|| t(cx, "work.title"));
        let doing = doing(&work.child);
        // On one line, of which the title takes what it needs. What has too little room left goes
        // below it, where nobody sees it.
        let words = small(cx).flex_1().min_w_0().h(u(16.)).flex().flex_wrap().gap_x(u(6.)).overflow_hidden();
        let words = words.child(cut(name.clone()).max_w_full().text_color(c(theme(cx).text)));
        let words = words.children(doing.clone().map(|doing| cut(doing).flex_1().flex_basis(u(LEAST))));
        let (depth, picture) = (work.depth, draw_kind(&work, cx));
        let row = tree_row(id, false, chosen, cx)
            .debug_selector(|| format!("work {name}"))
            .aria_label(said.clone())
            // It changes every few seconds. As its description it does not have the row said again.
            .when_some(doing, |d, doing| d.aria_description(doing))
            .h(u(22.))
            .on_click(cx.listener(move |this, _, window, cx| this.look_into(work.clone(), window, cx)));
        if let Some(strip) = strip {
            // It is there only while it goes on.
            let state = || sign(Some(Mark::Background), CORNER, cx).into_any_element();
            let (picture, state) = (state(), (strip == Strip::Names).then(state));
            let (depth, back) = (depth + 1, c(theme(cx).base));
            return little_row(row, strip, Little { picture, state, other: None, name, said, depth, waits: false, back }, cx);
        }
        // Its icon and its words stand where those of a helper with a terminal do.
        row.pl(below(depth + 1) + u(22.)).child(picture).child(words)
    }
}
