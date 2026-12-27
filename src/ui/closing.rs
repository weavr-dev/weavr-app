//! Closing tabs and panes (`session-10`, 2.2). What nobody misses ends with them, after some
//! seconds in which it can be taken back. Where something goes on a question comes first, and
//! for an agent that ended and could go on with its conversation: the service forgets how.
use std::collections::HashSet;
use std::time::Duration;

use gpui::{Context, SharedString, Window};
use weavr_app_model::keymap::Command;
use weavr_app_model::moved::Moved;
use weavr_app_model::panes;
use weavr_app_model::pinned;
use weavr_client::{GoingOnView, Request, Response, SessionView};
use weavr_types::{Layout, PaneId, Panes, Stage, Tab};

use super::going_on::{GOES_ON, STARTS_AGAIN};
use super::keyboard::{Held, Offer};
use super::overlay::Overlay;
use super::shell::{MESSAGE_SHOWN, Shell};
use super::style::{t, tf};

/// How long it can be taken back; the programs run on until then.
pub const TAKE_BACK: Duration = Duration::from_secs(8);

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

    /// What it means in this layout, by the first of its panes that is still there.
    fn what(&self, layout: &Layout, part: Part) -> Option<Panes> {
        let there = |pane: &PaneId| layout.tabs.iter().any(|tab| tab.root.leaf(*pane).is_some());
        let pane = self.panes.iter().copied().find(there)?;
        Some(if part == Part::Tab { Panes::Tab(pane) } else { Panes::One(pane) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Tab,
    Pane,
}

/// What the question before closing is about.
pub struct Leaving {
    pub spot: Spot,
    pub part: Part,
    pub names: String,
    pub lines: Vec<SharedString>,
    /// What would end; none when nothing runs in it.
    pub running: Vec<String>,
}

/// Closed a moment ago; its programs still run.
struct Closed {
    number: u64,
    project: String,
    sessions: Vec<String>,
    /// Where it was, unless the tabs came from somewhere else since.
    place: Option<(usize, Tab)>,
}

/// The last move, numbered like what was closed: whichever came last is taken back first.
struct LastMove {
    number: u64,
    project: String,
    moved: Moved,
}

#[derive(Default)]
pub struct Closings {
    last: u64,
    closed: Vec<Closed>,
    moved: Option<LastMove>,
    /// These end as soon as the tabs of their project are stored without them.
    to_end: Vec<(String, Vec<String>)>,
    /// Asked to end. The service may still list them for a moment.
    ended: HashSet<String>,
}

impl Closings {
    /// Whether a terminal is gone for the person already.
    pub fn has(&self, id: &str) -> bool {
        self.ended.contains(id) || self.closed.iter().any(|closed| closed.sessions.iter().any(|one| one == id))
    }

    /// What can be taken back is numbered in the order in which it was done.
    pub fn number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// The tabs are not the ones it was closed in.
    pub fn forget_places(&mut self) {
        self.closed.iter_mut().for_each(|closed| closed.place = None);
    }
}

impl Shell {
    pub fn spot_of_tab(&self, index: usize) -> Option<Spot> {
        let open = self.open.as_ref()?;
        let panes = panes::panes(open.layout.tabs.get(index)?).into_iter().map(|(pane, _)| pane).collect();
        Some(Spot { project: open.key.clone(), panes })
    }

    /// The tab that has the first of its panes that is still there.
    pub fn tab_at(&self, spot: &Spot) -> Option<usize> {
        self.pane_at(spot).map(|(tab, _)| tab)
    }

    /// The first of its panes that is still there, and the tab that has it.
    pub fn pane_at(&self, spot: &Spot) -> Option<(usize, PaneId)> {
        let open = self.open.as_ref().filter(|open| open.key == spot.project)?;
        spot.panes.iter().find_map(|pane| {
            let tab = open.layout.tabs.iter().position(|tab| panes::panes(tab).iter().any(|(p, _)| p == pane))?;
            Some((tab, *pane))
        })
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
            self.close(spot, Part::Pane, window, cx);
        }
    }

    pub fn close_pane_of(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of(id) {
            self.close(spot, Part::Pane, window, cx);
        }
    }

    pub fn close_pane_at(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.close(spot, Part::Pane, window, cx);
    }

    /// The button in the row of one that ended. Its pane goes, and with it a tab that has no other;
    /// also in a workspace that is not open.
    pub fn close_ended(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder_of_ended(id).filter(|_| self.spot_of(id).is_none()) else {
            return self.close_pane_of(id, window, cx);
        };
        // Whether its conversation can go on is known only from the list of its workspace.
        let known = self.known.get(id).is_some_and(|s| s.continues.is_some());
        if known || self.look.contract < STARTS_AGAIN {
            return self.close_ended_elsewhere(id, window, cx);
        }
        let (id, before) = (id.to_owned(), (self.typed(), self.opened));
        self.learn_ended_in(folder, window, cx, move |this, window, cx| {
            // The person went there, or types or is at something else: no question opens over that.
            let asks = this.goes_on(&id).is_some();
            if this.spot_of(&id).is_none() && (!asks || before == (this.typed(), this.opened)) {
                this.close_ended_elsewhere(&id, window, cx);
            }
        });
    }

    fn close_ended_elsewhere(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let place = |(project, layout): (&String, &Layout)| Some((project.clone(), panes::tab_of(layout, id)?.1));
        let Some((project, pane)) = self.other_layouts().find_map(place) else { return };
        let spot = Spot { project, panes: vec![pane] };
        if self.stays(&spot, Part::Pane, cx) {
            return;
        }
        if self.goes_on(id).is_none() {
            return self.close_elsewhere(&spot, window, cx);
        }
        let (names, lines) = (self.names_of(&[id.to_owned()]), vec![t(cx, "close.what")]);
        let leaving = Leaving { spot, part: Part::Pane, names, lines, running: Vec::new() };
        self.open_overlay(Overlay::Close(Box::new(leaving)), window, cx);
    }

    /// One that ended, in a workspace that is not open.
    fn close_elsewhere(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        if self.stays(spot, Part::Pane, cx) {
            return;
        }
        let at = |pane| panes::terminal_at(self.layout_of(&spot.project)?, pane);
        let Some(id) = spot.pane().and_then(at).filter(|id| self.has_ended(id)) else { return };
        self.remember_closed(&spot.project, &id);
        self.take_from_others(&id, window, cx);
    }

    pub fn close_tab_of(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.close(spot, Part::Tab, window, cx);
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spot) = self.spot_of_tab(index) {
            self.close(spot, Part::Tab, window, cx);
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

    /// The person closes it. The service says first what it knows of those that ended, and in
    /// which of the others something goes on.
    fn close(&mut self, spot: Spot, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        if self.stays(&spot, part, cx) {
            return;
        }
        let unknown = |id: &String| self.known.get(id).is_some_and(|s: &SessionView| s.continues.is_none());
        let ended = self.inside(&spot, part).into_iter().filter(|id| self.has_ended(id));
        if self.look.contract >= STARTS_AGAIN && ended.into_iter().any(|id| unknown(&id)) {
            let asked = Some((self.typed(), self.opened));
            return self.learn_ended(window, cx, move |this, window, cx| this.ask_what_goes_on(spot, part, asked, window, cx));
        }
        self.ask_what_goes_on(spot, part, None, window, cx);
    }

    /// `asked`: how much was typed and how many windows were opened when the service was asked.
    fn ask_what_goes_on(
        &mut self,
        spot: Spot,
        part: Part,
        asked: Option<(u64, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let running = self.running_in(&spot, part);
        if running.is_empty() || self.look.contract < GOES_ON {
            return self.close_or_ask(spot, part, asked, running, Some(Vec::new()), window, cx);
        }
        let asked = asked.or(Some((self.typed(), self.opened)));
        self.try_ask(Request::GoingOn { sessions: running.clone() }, window, cx, move |this, reply, window, cx| {
            let going = if let Ok(Response::GoingOn { sessions }) = reply { Some(sessions) } else { None };
            this.close_or_ask(spot, part, asked, running, going, window, cx);
        });
    }

    /// `going`: in which of `running` something goes on; `None` when that cannot be told.
    #[allow(clippy::too_many_arguments)]
    fn close_or_ask(
        &mut self,
        spot: Spot,
        part: Part,
        asked: Option<(u64, u64)>,
        running: Vec<String>,
        going: Option<Vec<GoingOnView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.stays(&spot, part, cx) {
            return;
        }
        let inside = self.inside(&spot, part);
        let names = self.names_of(&inside);
        // The person is in the middle of a line: nothing opens over it and nothing goes from under it.
        if asked.is_some_and(|(typed, _)| typed != self.typed()) {
            return self.offer_to_close(spot, part, &names, cx);
        }
        // Closed by the click before this one, or changed elsewhere, or the person is at something else.
        if self.running_in(&spot, part) != running || asked.is_some_and(|(_, opened)| opened != self.opened) {
            return;
        }
        let forgets: Vec<String> = inside.iter().filter(|id| self.has_ended(id) && self.goes_on(id).is_some()).cloned().collect();
        let asks = !running.is_empty() && self.settings.ask_before_closing;
        if forgets.is_empty() && !asks && going.as_ref().is_some_and(Vec::is_empty) {
            // An older service cannot tell what goes on: with it closing ends nothing.
            if running.is_empty() || self.look.contract < GOES_ON {
                return self.close_now(&spot, part, window, cx);
            }
            return self.close_for_now(&spot, part, running, names, window, cx);
        }
        // An older service leaves running what runs.
        let running = if self.look.contract < GOES_ON { Vec::new() } else { running };
        let names = if running.is_empty() { self.names_of(&forgets) } else { names };
        let mut lines: Vec<SharedString> = match &going {
            _ if running.is_empty() => Vec::new(),
            None => vec![t(cx, "close.unknown")],
            Some(going) if going.is_empty() => vec![t(cx, "close.ask")],
            Some(going) => going.iter().map(|one| self.going_line(one, cx)).collect(),
        };
        if !forgets.is_empty() {
            lines.push(t(cx, "close.what"));
        }
        self.open_overlay(Overlay::Close(Box::new(Leaving { spot, part, names, lines, running })), window, cx);
    }

    /// Such as `api: Claude Code is working.`
    pub fn going_line(&self, one: &GoingOnView, cx: &gpui::App) -> SharedString {
        let key = match (&one.stage, one.what.is_empty()) {
            (_, true) => "going.unknown",
            (Some(Stage::Waiting), _) => "going.waits",
            (Some(Stage::Idle), _) => "going.background",
            _ if one.agent => "going.works",
            _ => "going.runs",
        };
        let name = self.full_name(&one.session_id).unwrap_or_else(|| one.alias.clone());
        tf(cx, key, &[("name", &name), ("what", &one.what)])
    }

    fn running_in(&self, spot: &Spot, part: Part) -> Vec<String> {
        self.inside(spot, part).into_iter().filter(|id| self.terminal(id).is_some()).collect()
    }

    fn names_of(&self, ids: &[String]) -> String {
        ids.iter().filter_map(|id| self.full_name(id)).collect::<Vec<_>>().join(", ")
    }

    /// Takes the tab or the pane away; the programs in it run on.
    fn take_away(&mut self, spot: &Spot, part: Part) {
        let index = self.tab_at(spot);
        if let (Some(index), Some(open)) = (index, &mut self.open) {
            match (part, spot.panes.first()) {
                (Part::Pane, Some(pane)) => open.layout.close(*pane),
                _ => open.layout.close_tab(index),
            };
        }
    }

    /// Closes it and ends nothing.
    pub fn close_now(&mut self, spot: &Spot, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        // Closed by the click before this one, or elsewhere.
        if self.tab_at(spot).is_none() || self.stays(spot, part, cx) {
            return;
        }
        let inside = self.inside(spot, part);
        for id in inside.iter().filter(|id| self.has_ended(id)).cloned().collect::<Vec<_>>() {
            self.remember_closed(&spot.project, &id);
        }
        let running = Some(self.names_of(&self.running_in(spot, part))).filter(|names| !names.is_empty());
        self.take_away(spot, part);
        let view = inside.into_iter().next().filter(|_| part == Part::Pane);
        self.after_closing(running, view, None, window, cx);
    }

    /// Ends all of it after the question; only what that was about.
    pub fn end_and_close(&mut self, leaving: &Leaving, window: &mut Window, cx: &mut Context<Self>) {
        let Leaving { spot, part, running, .. } = leaving;
        if running.is_empty() && self.open.as_ref().is_none_or(|open| open.key != spot.project) {
            return self.close_elsewhere(spot, window, cx);
        }
        if self.running_in(spot, *part) != *running {
            return self.close(spot.clone(), *part, window, cx);
        }
        if self.stays(spot, *part, cx) {
            return;
        }
        self.will_end(&spot.project, running.clone(), window);
        self.close_now(spot, *part, window, cx);
    }

    /// Ends the program in a terminal, for good: its pane goes with it, wherever that is.
    pub fn end_program(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        // Whoever is in another terminal stays there.
        let held = (self.current().as_ref() != Some(&id)).then(|| self.held(window, cx));
        self.terminate(id.clone(), window, cx);
        if self.open.as_ref().is_some_and(|open| self.is_all_of_a_pinned_tab(&open.key, &id)) {
            // Its tab stays and shows that.
            return self.arrange(window, cx);
        }
        if let Some(spot) = self.spot_of(&id) {
            self.take_away(&spot, Part::Pane);
            self.after_closing(None, Some(id), held, window, cx);
        } else {
            self.take_from_others(&id, window, cx);
        }
    }

    /// From now on no list has it, unless the service refuses to end it.
    fn terminate(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.closings.ended.insert(id.clone());
        self.refresh(window);
        self.try_ask(Request::Terminate { target: id.clone() }, window, cx, move |this, reply, window, cx| {
            // It had ended by itself a moment before.
            let Some(code) = reply.err().filter(|code| code != "not_found") else { return };
            this.closings.ended.remove(&id);
            this.refresh(window);
            this.say_refusal(&code, cx);
        });
    }

    // ---- pinned tabs ----

    /// Whether it is all of a pinned tab, which is not closed (`arrange-3`, 3.3); then the person is
    /// told. To be asked before anything ends, also after a question: it may be pinned since.
    fn stays(&mut self, spot: &Spot, part: Part, cx: &mut Context<Self>) -> bool {
        let Some(layout) = self.layout_of(&spot.project) else { return false };
        let Some(what) = spot.what(layout, part).filter(|what| layout.keeps(*what)) else { return false };
        let (Panes::One(pane) | Panes::Tab(pane)) = what;
        let text = tf(cx, "told.stays_pinned", &[("name", &self.name_of_tab(layout, pane))]);
        let tab = Spot { project: spot.project.clone(), panes: vec![pane] };
        self.say_and_offer(text, Offer::Unpin(tab), MESSAGE_SHOWN, cx);
        true
    }

    fn name_of_tab(&self, layout: &Layout, pane: PaneId) -> String {
        let tab = layout.tabs.iter().find(|tab| tab.root.leaf(pane).is_some());
        tab.map(|tab| panes::shown_name(tab, |id| self.shown_name(id))).unwrap_or_default()
    }

    pub fn is_all_of_a_pinned_tab(&self, project: &str, id: &str) -> bool {
        let keeps = |layout: &Layout| Some(layout.keeps(Panes::One(panes::tab_of(layout, id)?.1)));
        self.layout_of(project).and_then(keeps).unwrap_or(false)
    }

    fn is_in_a_pinned_tab(&self, project: &str, id: &str) -> bool {
        let pinned = |layout: &Layout| Some(layout.tabs.get(panes::tab_of(layout, id)?.0)?.pinned);
        self.layout_of(project).and_then(pinned).unwrap_or(false)
    }

    /// What the command about the pin does here: pins it, or takes the pin away.
    pub fn turns_pin(&self, what: Panes) -> Option<bool> {
        pinned::turns(&self.open.as_ref()?.layout, what, self.look.contract)
    }

    pub fn turn_tab_pin(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pin) = self.pane_at(spot).and_then(|(_, pane)| self.turns_pin(Panes::Tab(pane))) {
            self.pin_tab(spot, pin, window, cx);
        }
    }

    /// It is said, and can be taken back like a move.
    pub fn pin_tab(&mut self, spot: &Spot, pin: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.layout_of(&spot.project) else { return };
        let Some(pane) = spot.panes.iter().copied().find(|pane| before.tabs.iter().any(|tab| tab.root.leaf(*pane).is_some()))
        else {
            return;
        };
        let (before, mut after) = (before.clone(), before.clone());
        if !after.pin_tab(pane, pin) {
            return;
        }
        let name = self.name_of_tab(&after, pane);
        let text = tf(cx, if pin { "told.pinned" } else { "told.unpinned" }, &[("name", &name)]);
        let Some(open) = self.open.as_mut().filter(|open| open.key == spot.project) else {
            self.store_other(&spot.project, after, window, cx);
            return self.say(text, None, false, cx);
        };
        open.layout = after.clone();
        self.tab_in_sight.set(None);
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.remember_move(Moved::new(Panes::Tab(pane), before, after), text, cx);
    }

    /// Other tabs came from the service. What stands in a pinned one there does not end after all.
    pub fn spare_the_pinned(&mut self) {
        let mut closed = std::mem::take(&mut self.closings.closed);
        for Closed { project, sessions, .. } in &mut closed {
            sessions.retain(|id| !self.is_in_a_pinned_tab(project, id));
        }
        let (still, not): (Vec<_>, Vec<_>) = closed.into_iter().partition(|closed| !closed.sessions.is_empty());
        self.closings.closed = still;
        for closed in not {
            self.forget_offer(&Offer::TakeBack(closed.number));
        }
    }

    // ---- ending, once the tabs are stored ----

    /// No list has them from now on. They end only when the tabs without them are stored: another
    /// window may have pinned theirs, and this one learns it with the answer.
    fn will_end(&mut self, project: &str, sessions: Vec<String>, window: &Window) {
        self.closings.ended.extend(sessions.iter().cloned());
        self.closings.to_end.push((project.to_owned(), sessions));
        self.refresh(window);
    }

    fn take_to_end(&mut self, project: &str) -> Vec<String> {
        let all = std::mem::take(&mut self.closings.to_end);
        let (these, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|(of, _)| of == project);
        self.closings.to_end = others;
        these.into_iter().flat_map(|(_, sessions)| sessions).collect()
    }

    /// The tabs of this project are the ones the service has.
    pub fn end_what_waits(&mut self, project: &str, window: &mut Window, cx: &mut Context<Self>) {
        for id in self.take_to_end(project) {
            if self.is_in_a_pinned_tab(project, &id) {
                self.closings.ended.remove(&id);
                self.refresh(window);
            } else {
                self.terminate(id, window, cx);
            }
        }
    }

    /// Its tabs could not be stored: nothing that was closed in them ends.
    pub fn end_nothing(&mut self, project: &str, window: &Window) {
        for id in self.take_to_end(project) {
            self.closings.ended.remove(&id);
        }
        let closed = std::mem::take(&mut self.closings.closed);
        let (these, others): (Vec<_>, Vec<_>) = closed.into_iter().partition(|closed| closed.project == project);
        self.closings.closed = others;
        for closed in these {
            self.forget_offer(&Offer::TakeBack(closed.number));
        }
        self.refresh(window);
    }

    // ---- taking it back ----

    /// Closes what is idle. It ends only after a time in which it can be taken back.
    fn close_for_now(
        &mut self,
        spot: &Spot,
        part: Part,
        running: Vec<String>,
        names: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tab_at(spot) else { return };
        let Some(tab) = self.open.as_ref().and_then(|open| open.layout.tabs.get(index)).cloned() else { return };
        self.closings.last += 1;
        let number = self.closings.last;
        let (project, sessions) = (spot.project.clone(), running.clone());
        self.closings.closed.push(Closed { number, project, sessions, place: Some((index, tab)) });
        self.take_away(spot, part);
        let view = running.into_iter().next().filter(|_| part == Part::Pane);
        self.after_closing(None, view, None, window, cx);
        self.say_and_offer(tf(cx, "told.closed", &[("name", &names)]), Offer::TakeBack(number), TAKE_BACK, cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(TAKE_BACK).await;
            let _ = this.update_in(cx, |this, window, cx| this.closed_for_good(number, window, cx));
        })
        .detach();
    }

    /// Those in which something began in the last moment go on; the others end.
    fn closed_for_good(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.closings.closed.iter().position(|closed| closed.number == number) else { return };
        let Closed { project, sessions, .. } = self.closings.closed.remove(at);
        self.forget_offer(&Offer::TakeBack(number));
        self.closings.ended.extend(sessions.iter().cloned());
        self.try_ask(Request::GoingOn { sessions: sessions.clone() }, window, cx, move |this, reply, window, cx| {
            let going = if let Ok(Response::GoingOn { sessions }) = reply { Some(sessions) } else { None };
            let idle = |id: &String| going.as_ref().is_some_and(|going| going.iter().all(|one| one.session_id != *id));
            let (over, on): (Vec<_>, Vec<_>) = sessions.into_iter().partition(idle);
            this.will_end(&project, over, window);
            if !this.is_storing(&project) {
                this.end_what_waits(&project, window, cx);
            }
            for id in on {
                this.closings.ended.remove(&id);
                this.refresh(window);
                if let Some(name) = this.terminal(&id).map(|terminal| terminal.full_name()) {
                    this.say(tf(cx, "told.began", &[("name", &name)]), Some(id), false, cx);
                }
            }
        });
    }

    /// Another workspace comes: nothing of this one can be taken back any more.
    pub fn end_what_was_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<u64> = self.closings.closed.iter().map(|closed| closed.number).collect();
        for number in all {
            self.closed_for_good(number, window, cx);
        }
    }

    /// Something was moved: it can be put back until the panes change again.
    pub fn remember_move(&mut self, moved: Moved, text: SharedString, cx: &mut Context<Self>) {
        let Some(project) = self.open.as_ref().map(|open| open.key.clone()) else { return };
        let number = self.closings.number();
        self.closings.moved = Some(LastMove { number, project, moved });
        self.say_and_offer(text, Offer::TakeBack(number), TAKE_BACK, cx);
    }

    /// The last move, if everything stands as it left it.
    fn last_move(&self) -> Option<&LastMove> {
        let stands =
            |last: &&LastMove| self.open.as_ref().is_some_and(|open| open.key == last.project && last.moved.stands(&open.layout));
        self.closings.moved.as_ref().filter(stands)
    }

    /// After every change of the tabs: a move is over once a pane was opened, closed or moved
    /// since, also when that is taken back.
    pub fn mind_move(&mut self) {
        if self.last_move().is_none()
            && let Some(last) = self.closings.moved.take()
        {
            self.forget_offer(&Offer::TakeBack(last.number));
        }
    }

    pub fn can_take_back(&self) -> bool {
        !self.closings.closed.is_empty() || self.last_move().is_some() || self.last_placement().is_some() || self.can_bring_back()
    }

    /// Takes back this one, or whichever was closed or moved last, or else brings back the helper
    /// that left last.
    pub fn take_back(&mut self, number: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let placed = self.last_placement().map(|last| last.number);
        let newest = self.closings.closed.last().map(|closed| closed.number).max(self.last_move().map(|last| last.number));
        if placed.is_some() && number.map_or(placed > newest, |number| placed == Some(number)) {
            return self.undo_placement(window, cx);
        }
        // Closing ends a move: one that is still there came after everything that was closed.
        if self.last_move().is_some_and(|last| number.is_none_or(|number| number == last.number)) {
            return self.undo_move(window, cx);
        }
        let closed = &mut self.closings.closed;
        let at = match number {
            Some(number) => closed.iter().position(|closed| closed.number == number),
            None => closed.len().checked_sub(1),
        };
        let Some(closed) = at.map(|at| closed.remove(at)) else {
            if number.is_none() {
                self.bring_back(window, cx);
            }
            return;
        };
        self.forget_offer(&Offer::TakeBack(closed.number));
        let Some(open) = &mut self.open else { return };
        match closed.place {
            Some((index, tab)) => open.layout.put_back(index, tab),
            // The tabs from elsewhere may still show some of them: no terminal gets a second pane.
            None => {
                let shown = |id: &String| panes::tab_of(&open.layout, id).is_some();
                let (there, missing): (Vec<_>, Vec<_>) = closed.sessions.into_iter().partition(shown);
                let back = if missing.is_empty() { there.into_iter().take(1).collect() } else { missing };
                for id in back {
                    self.show_here(&id);
                }
            }
        }
        self.alone = None;
        self.learn(self.look.sessions.clone());
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
    }

    /// The last move, taken back.
    fn undo_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(last), Some(open)) = (self.closings.moved.take(), &mut self.open) else { return };
        open.layout = last.moved.taken_back(&open.layout);
        self.forget_offer(&Offer::TakeBack(last.number));
        self.alone = None;
        self.tab_in_sight.set(None);
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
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
            let seen = self.list_is_seen(window);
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
