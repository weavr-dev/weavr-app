//! Helpers that finished leave the list by themselves, each with its tab; `weavr-types` says which
//! and when, for every surface alike. The service still has their last screens, so "Undo closing"
//! brings them back.
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{Context, Task, Window};
use weavr_app_model::panes;
use weavr_app_model::tree::Ended;
use weavr_types::{Finished, Leaving, SessionId};

use super::shell::{Service, Shell, now_ms};

/// So many can come back: the service keeps no more last screens.
const REMEMBERED: usize = 32;
/// Where they could not leave, because the tabs were just being stored for example.
const ONCE_MORE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Helpers {
    leaving: Leaving,
    /// A person typed in these or started them.
    by_hand: HashSet<String>,
    /// When the first of them leaves, and what waits for that.
    next: Option<(Instant, Task<()>)>,
    /// Those that left, the last one at the end, each with its project.
    gone: Vec<(String, SessionId)>,
    /// Those of them whose tabs are still there: their projects are not open. To store the tabs of
    /// one counts as using it, and `weavr` opens the one that was used last.
    unlisted: HashSet<String>,
    /// What ran at the last look, and when this window saw the end of those that ran before.
    running: HashSet<String>,
    ends: HashMap<String, Instant>,
    /// The pointer is on the row of this one, which ended.
    pub pointed: Option<String>,
}

impl Helpers {
    /// It is the person's own from now on and leaves only by their hand.
    pub fn by_hand(&mut self, id: &str) {
        self.by_hand.insert(id.to_owned());
    }

    pub fn only(&mut self, is_there: impl Fn(&str) -> bool) {
        self.by_hand.retain(|id| is_there(id));
        self.unlisted.retain(|id| is_there(id));
        self.ends.retain(|id, _| is_there(id));
        self.pointed.take_if(|id| !is_there(id));
    }

    fn see_ends(&mut self, now: Instant, running: HashSet<String>) {
        self.ends.extend(self.running.difference(&running).map(|id| (id.clone(), now)));
        self.ends.retain(|id, _| !running.contains(id));
        self.running = running;
    }

    fn may_come_back(&mut self, project: &str, id: SessionId) {
        self.gone.retain(|(_, before)| *before != id);
        self.gone.push((project.to_owned(), id));
        let older = self.gone.len().saturating_sub(REMEMBERED);
        self.gone.drain(..older);
    }

    /// It left a project that is not open.
    pub fn has_left(&self, id: &str) -> bool {
        self.unlisted.contains(id)
    }
}

impl Shell {
    /// With every look and every frame, so that it is known since when nobody looks at one.
    pub fn watch_finished(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let running = self.terminals.iter().map(|t| t.id.clone()).collect();
        self.helpers.see_ends(cx.background_executor().now(), running);
        let first = self.may_leave(window, cx).into_iter().map(|(at, _)| at).min();
        if first != self.helpers.next.as_ref().map(|(at, _)| *at) {
            self.helpers.next = None;
            if let Some(at) = first {
                let wait = at.saturating_duration_since(cx.background_executor().now());
                self.leave_at(at, wait, window, cx);
            }
        }
    }

    /// When a program ended, on the clock of `now_ms`. An older service does not say it: then when
    /// this window saw it, and of one that had ended before nothing is known.
    pub fn ended_at(&self, ended: &Ended, cx: &gpui::App) -> Option<i64> {
        if ended.ended_ms.is_some() {
            return ended.ended_ms;
        }
        let ago = cx.background_executor().now().saturating_duration_since(*self.helpers.ends.get(&ended.id)?);
        Some(now_ms() - i64::try_from(ago.as_millis()).unwrap_or_default())
    }

    /// Those that leave, and when. None without the service, for a request would start it again,
    /// and none from under a menu or whatever else is open, or while the mouse holds something.
    fn may_leave(&mut self, window: &Window, cx: &Context<Self>) -> Vec<(Instant, Ended)> {
        let ended = self.ended();
        let one = |t: &Ended| Finished {
            id: t.id.clone(),
            starter: t.starter.clone(),
            code: t.code,
            left: t.left,
            ended_ms: t.ended_ms,
            kept: self.is_pinned(&t.id) || self.is_all_of_a_pinned_tab(&t.project, &t.id) || self.looks_at(&t.id, window),
        };
        let all: Vec<_> = ended.iter().map(one).collect();
        self.helpers.leaving.see(cx.background_executor().now(), now_ms(), &all);
        if !matches!(self.service, Service::Up) || self.overlay.is_some() || self.drag.is_some() {
            return Vec::new();
        }
        let starters = || {
            let running = self.terminals.iter().map(|t| &t.starter);
            running.chain(ended.iter().map(|t| &t.starter)).filter_map(Option::as_deref)
        };
        let leaves = |one: &Finished| !self.helpers.by_hand.contains(&one.id) && one.may_leave(starters());
        let leaving = ended.iter().zip(&all).filter(|(_, one)| leaves(one));
        leaving.filter_map(|(t, one)| Some((self.helpers.leaving.at(&one.id)?, t.clone()))).collect()
    }

    /// It is in the open tab, or the keys of the list are on its row.
    fn looks_at(&self, id: &str, window: &Window) -> bool {
        let tab = self.open.as_ref().and_then(|open| open.layout.active());
        let chosen = self.tree_focus.is_focused(window) && self.tree_on.as_deref() == Some(id);
        chosen || tab.is_some_and(|tab| panes::terminals_in(tab).iter().any(|one| one == id))
    }

    fn leave_at(&mut self, at: Instant, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.leave_at(at, ONCE_MORE, window, cx);
                // The terminal interface changes the same tabs, and this must not undo that.
                this.look_at_layout_and(window, cx, Self::finished_leave);
            });
        });
        self.helpers.next = Some((at, task));
    }

    fn finished_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let due = self.may_leave(window, cx).into_iter().filter(|(at, _)| *at <= now);
        for one in due.map(|(_, ended)| ended).collect::<Vec<_>>() {
            self.remember_closed(&one.project, &one.id);
            self.helpers.unlisted.insert(one.id);
        }
        self.leave_open_project(window, cx);
        self.watch_finished(window, cx);
    }

    /// Those that left, also while another project was open, lose their tabs. The one that is in
    /// front stays: the person sees it. So does one alone in a pinned tab.
    pub fn leave_open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let mut ids: Vec<String> = open.layout.tabs.iter().flat_map(panes::terminals_in).collect();
        let key = open.key.clone();
        ids.retain(|id| self.helpers.unlisted.remove(id) && !self.looks_at(id, window) && !self.is_all_of_a_pinned_tab(&key, id));
        self.take_from_here(&ids, window, cx);
    }

    /// The tab in front and the keyboard stay.
    fn take_from_here(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let held = self.held(window, cx);
        let Some(open) = &mut self.open else { return };
        let panes: Vec<_> = ids.iter().filter_map(|id| Some(panes::tab_of(&open.layout, id)?.1)).collect();
        if panes.is_empty() {
            return;
        }
        panes.into_iter().for_each(|pane| open.layout.close(pane));
        let there = self.keep_pane(&held);
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.keep_keyboard(&held, there, window, cx);
    }

    /// "Undo closing" brings it back in its project, as far as the service still has it.
    pub fn remember_closed(&mut self, project: &str, id: &str) {
        if let Ok(id) = SessionId::parse(id) {
            self.helpers.may_come_back(project, id);
        }
    }

    /// The last one that left the open project and that the service still has.
    fn last_gone(&self) -> Option<usize> {
        let open = self.open.as_ref()?;
        let listed = |id: &str| self.look.sessions.iter().any(|s| s.id == id);
        let away = |id: &str| listed(id) && panes::tab_of(&open.layout, id).is_none();
        self.helpers.gone.iter().rposition(|(project, id)| *project == open.key && away(id.as_str()))
    }

    pub fn can_bring_back(&self) -> bool {
        self.last_gone().is_some()
    }

    /// In a tab of its own, in front.
    pub fn bring_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.last_gone() else { return };
        let (_, id) = self.helpers.gone.remove(at);
        self.learn(self.look.sessions.clone());
        self.show_here(id.as_str());
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
    }
}
