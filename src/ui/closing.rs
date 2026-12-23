//! Closing tabs and panes. What runs goes on; of an agent that ended and could go on with its
//! conversation, the service forgets how, so that is asked first.
use gpui::{Context, Window};
use weavr_app_model::keymap::Command;
use weavr_app_model::panes;
use weavr_client::SessionView;
use weavr_types::PaneId;

use super::going_on::STARTS_AGAIN;
use super::keyboard::Held;
use super::overlay::Overlay;
use super::shell::Shell;
use super::style::tf;

/// A tab or a pane that is still the same one when the tabs have changed meanwhile, here or in the
/// terminal interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    project: String,
    panes: Vec<PaneId>,
}

impl Spot {
    pub fn pane(&self) -> Option<PaneId> {
        self.panes.first().copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Tab,
    Pane,
}

impl Shell {
    pub fn spot_of_tab(&self, index: usize) -> Option<Spot> {
        let open = self.open.as_ref()?;
        let panes = panes::panes(open.layout.tabs.get(index)?).into_iter().map(|(pane, _)| pane).collect();
        Some(Spot { project: open.key.clone(), panes })
    }

    /// The tab that has the first of its panes that is still there.
    pub fn tab_at(&self, spot: &Spot) -> Option<usize> {
        let open = self.open.as_ref().filter(|open| open.key == spot.project)?;
        let has = |pane: &PaneId| open.layout.tabs.iter().position(|tab| panes::panes(tab).iter().any(|(p, _)| p == pane));
        spot.panes.iter().find_map(has)
    }

    pub fn spot_of_focus(&self) -> Option<Spot> {
        let open = self.open.as_ref()?;
        Some(Spot { project: open.key.clone(), panes: vec![open.layout.active()?.focus] })
    }

    /// Where a terminal is in the open project.
    pub fn spot_of(&self, id: &str) -> Option<Spot> {
        let open = self.open.as_ref()?;
        Some(Spot { project: open.key.clone(), panes: vec![panes::tab_of(&open.layout, id)?.1] })
    }

    /// Gives the focus to a pane, wherever its tab is now; `false` if it is gone.
    pub fn to_front(&mut self, spot: &Spot) -> bool {
        let (Some(index), Some(pane)) = (self.tab_at(spot), spot.panes.first().copied()) else { return false };
        if self.alone.is_some_and(|alone| alone != pane) {
            self.alone = None;
        }
        if let Some(open) = &mut self.open {
            open.layout.active_tab = index;
            open.layout.tabs[index].focus = pane;
        }
        true
    }

    /// The pane with the focus.
    pub fn close_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of_focus() {
            self.close(spot, Part::Pane, None, window, cx);
        }
    }

    pub fn close_pane_of(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of(id) {
            self.close(spot, Part::Pane, None, window, cx);
        }
    }

    pub fn close_pane_at(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.close(spot, Part::Pane, None, window, cx);
    }

    pub fn close_tab_of(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.close(spot, Part::Tab, None, window, cx);
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of_tab(index) {
            self.close(spot, Part::Tab, None, window, cx);
        }
    }

    /// The terminals that would go.
    fn inside(&self, spot: &Spot, part: Part) -> Vec<String> {
        let tab = self.tab_at(spot).and_then(|index| self.open.as_ref()?.layout.tabs.get(index));
        let all = tab.into_iter().flat_map(panes::panes);
        all.filter(|(pane, _)| part == Part::Tab || spot.panes.contains(pane))
            .filter_map(|(_, id)| Some(id?.to_owned()))
            .collect()
    }

    /// `asked`: the service was asked what is known of those that ended, when so much was typed.
    fn close(&mut self, spot: Spot, part: Part, asked: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let ended: Vec<String> = self.inside(&spot, part).into_iter().filter(|id| self.has_ended(id)).collect();
        let unknown = |id: &String| self.known.get(id).is_some_and(|s: &SessionView| s.continues.is_none());
        if asked.is_none() && self.look.contract >= STARTS_AGAIN && ended.iter().any(unknown) {
            let typed = Some(self.typed());
            return self.learn_ended(window, cx, move |this, window, cx| this.close(spot, part, typed, window, cx));
        }
        // The person is in the middle of a line: nothing opens over it and nothing goes from under it.
        if asked.is_some_and(|typed| typed != self.typed()) {
            let names: Vec<String> = ended.iter().filter_map(|id| self.terminal_name(id)).collect();
            return self.offer_to_close(spot, part, &names.join(", "), cx);
        }
        let agents: Vec<String> =
            ended.iter().filter(|id| self.goes_on(id).is_some()).filter_map(|id| self.terminal_name(id)).collect();
        if agents.is_empty() {
            return self.close_now(&spot, part, window, cx);
        }
        self.open_overlay(Overlay::Close { spot, part, names: agents.join(", ") }, window, cx);
    }

    pub fn close_now(&mut self, spot: &Spot, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        // Closed by the click before this one, or elsewhere.
        let Some(index) = self.tab_at(spot) else { return };
        let inside = self.inside(spot, part);
        let running = inside.iter().find_map(|id| self.terminal(id)).map(|t| t.full_name());
        let Some(open) = &mut self.open else { return };
        match (part, spot.panes.first()) {
            (Part::Pane, Some(pane)) => open.layout.close(*pane),
            _ => open.layout.close_tab(index),
        };
        let view = inside.into_iter().next().filter(|_| part == Part::Pane);
        self.after_closing(running, view, None, window, cx);
    }

    /// `held`: what had the keyboard, if the person may have typed since.
    pub fn after_closing(
        &mut self,
        running: Option<String>,
        view: Option<String>,
        held: Option<Held>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.alone = None;
        if let Some(id) = view {
            self.views.remove(&id);
        }
        if let Some(name) = running {
            let keys = Command::ToggleColumn.shortcut();
            let seen = self.settings.column && !Self::narrow(window);
            let key = if seen || keys.is_empty() { "told.keeps_running" } else { "told.keeps_running_hidden" };
            self.say(tf(cx, key, &[("name", &name), ("keys", &keys)]), None, false, cx);
        }
        let there = held.as_ref().is_none_or(|held| self.keep_pane(held));
        self.save_layout(window, cx);
        self.arrange(window, cx);
        match held {
            Some(held) => self.keep_keyboard(&held, there, window, cx),
            None => self.focus_terminal(window, cx),
        }
    }
}
