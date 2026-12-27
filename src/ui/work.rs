//! What an agent runs in the background: one row for each piece, below the agent.
use gpui::{Context, Div, ElementId, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::settings::Strip;
use weavr_app_model::text::printable;
use weavr_app_model::tree::{Background, Group};
use weavr_app_model::watch::Mark;
use weavr_types::{Child, Kind};

use super::agents::badge;
use super::column::{below, tree_row};
use super::parts::{cut, icon, sign, small, tip};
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

/// "2 shells · 5 sub-agents working".
fn all_words(kinds: &[(Kind, usize)], cx: &gpui::App) -> SharedString {
    let one = |(kind, n): &(Kind, usize)| {
        let (one, several) = match kind {
            Kind::Shell => ("work.shell", "work.shells"),
            Kind::Monitor => ("work.one_monitor", "work.monitors"),
            Kind::Subagent => ("work.one_subagent", "work.subagents"),
            Kind::Task => ("work.other", "work.others"),
        };
        if *n == 1 { t(cx, one) } else { tf(cx, several, &[("n", &n.to_string())]) }
    };
    let all: Vec<_> = kinds.iter().map(one).collect();
    tf(cx, "work.all", &[("what", &all.join(" · "))])
}

impl Shell {
    /// Opens or closes the row that stands for all that this agent runs.
    pub fn turn_work(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Those that are gone do not come back.
        let mut open = self.settings.open_work.clone();
        open.retain(|one| one != terminal && self.terminal(one).is_some());
        if !self.settings.open_work.iter().any(|one| one == terminal) {
            open.push(terminal.to_owned());
        }
        self.set(window, cx, |s| s.open_work = open);
    }

    pub fn draw_all_work(
        &self,
        id: impl Into<ElementId>,
        group: Group,
        chosen: bool,
        strip: Option<Strip>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Group { terminal, depth, kinds, open } = group;
        let words = all_words(&kinds, cx);
        let row = tree_row(id, false, chosen, cx)
            .debug_selector(|| format!("work of {terminal}"))
            .aria_label(words.clone())
            .aria_expanded(open);
        if let Some(strip) = strip {
            // A press on it opens the list.
            let count = kinds.iter().map(|(_, n)| n).sum::<usize>().to_string();
            let picture = sign(Some(Mark::Background), CORNER, cx).into_any_element();
            if strip == Strip::Names {
                let (name, said, depth, back) = (count.into(), words.into(), depth + 1, c(theme(cx).base));
                return little_row(
                    row,
                    strip,
                    Little { picture, state: None, other: None, name, said, depth, waits: false, low: false, back },
                    cx,
                );
            }
            let row = row
                .tooltip(tip(words))
                .pl(u(0.))
                .pr(u(0.))
                .gap(u(3.))
                .justify_center()
                .text_size(u(11.))
                .font_weight(FontWeight::SEMIBOLD);
            return row.child(picture).child(cut(count));
        }
        let arrow = icon(if open { "down" } else { "right" }, 12., c(theme(cx).muted));
        let arrow = div().size(u(18.)).flex_none().flex().items_center().justify_center().child(arrow);
        // Where the pictures and the words of the pieces stand.
        row.pl(below(depth + 1) + u(22.))
            .child(arrow)
            .child(small(cx).flex_1().min_w_0().child(cut(words.clone())))
            .tooltip(tip(words))
            .on_click(cx.listener(move |this, _, window, cx| this.turn_work(&terminal, window, cx)))
    }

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
            .on_click(cx.listener(move |this, _, window, cx| this.look_into(work.clone(), window, cx)));
        if let Some(strip) = strip {
            // It is there only while it goes on.
            let state = || sign(Some(Mark::Background), CORNER, cx).into_any_element();
            let (picture, state) = (state(), (strip == Strip::Names).then(state));
            let (depth, back) = (depth + 1, c(theme(cx).base));
            return little_row(
                row,
                strip,
                Little { picture, state, other: None, name, said, depth, waits: false, low: false, back },
                cx,
            );
        }
        // Its icon and its words stand where those of a helper with a terminal do.
        row.pl(below(depth + 1) + u(22.)).child(picture).child(words)
    }
}
