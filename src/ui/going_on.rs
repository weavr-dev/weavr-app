//! Programs that ended. What stopped with the service goes on by itself (`adapter-13`), here in
//! the workspace that is opened; the rest is started again by the person, with the conversation an
//! agent had or without it, one by one or several at once, or its tab is put away.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{ClickEvent, Context, Div, FontWeight, Stateful, Window, prelude::*};
use weavr_app_model::panes;
use weavr_app_model::tree::Ended;
use weavr_client::{Request, SessionView, WentOn};
use weavr_types::{Continues, PaneId, SessionId, SessionState, tool_in, workspace_key};

use super::keyboard::Offer;
use super::overlay::MenuItem;
use super::parts::{Kind, button, cut, icon};
use super::shell::{FAILURE_SHOWN, Place, Service, Shell, folder_name, refusal};
use super::style::{c, t, tf, theme};
use crate::link::End;

/// So many that were put away are remembered; older ones are long gone.
const REMEMBERED: usize = 64;
/// Several at once are worth a line; a single one has its button in its pane.
const SEVERAL: usize = 2;
/// So many that could not go on have no message each: there is only room for a few.
const SEVERAL_FAILED: usize = 3;
/// From this contract on the service starts again itself, and says which conversations go on.
pub const STARTS_AGAIN: u32 = 4;
/// From this one on it says what a terminal was started with.
const TELLS_PROGRAM: u32 = 3;
/// From this one on what stopped with it can go on by itself, and it says in which terminals
/// something goes on.
pub const GOES_ON: u32 = 8;

/// For whoever started a terminal elsewhere to give it a place of its own.
const TIME_FOR_ITS_PLACE: Duration = Duration::from_secs(1);

/// Its folder, where another workspace lists it.
pub fn runs_in(session: &SessionView) -> Option<PathBuf> {
    session.home.as_ref().map(|_| session.workspace.clone())
}

impl Shell {
    /// Whether it is known what to start again in a pane whose program has ended.
    pub fn can_start_again(&self, id: &str) -> bool {
        self.known.contains_key(id) && self.look.contract >= TELLS_PROGRAM
    }

    /// Whether the agent that ended here can take up its conversation.
    pub fn goes_on(&self, id: &str) -> Option<Continues> {
        let known = self.known.get(id).filter(|_| self.look.contract >= STARTS_AGAIN)?;
        known.continues.filter(|how| *how != Continues::No)
    }

    /// What the buttons in an ended pane offer: the words, and whether it is with the conversation.
    pub fn ways_on(&self, id: &str) -> Vec<(&'static str, bool)> {
        if !self.has_ended(id) || !self.can_start_again(id) {
            return Vec::new();
        }
        let words = |how| if how == Continues::Choose { "pane.continue_choose" } else { "pane.continue" };
        let with = self.goes_on(id).map(|how| (words(how), true));
        with.into_iter().chain([("pane.start_again", false)]).collect()
    }

    /// Enter in a pane whose program has ended: its first button. When only the view was cut
    /// off, the program may still run: then it is looked at again.
    pub fn start_again(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(End::Exited(_)) = self.views.get(id).and_then(|(view, _)| view.read(cx).end()) {
            return self.start_over(id, self.goes_on(id).is_some(), true, window, cx);
        }
        self.views.remove(id);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
    }

    /// Starts what ended in a pane once more, in that pane; it comes to the `front` if the person
    /// asked for this one.
    pub fn start_over(&mut self, id: &str, going_on: bool, front: bool, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.open.as_ref().and_then(|o| panes::tab_of(&o.layout, id)).map(|(_, pane)| pane);
        let (Some(pane), Some(ended)) = (pane, self.known.get(id).filter(|_| self.can_start_again(id)).cloned()) else { return };
        let (cols, rows) = (100, 30);
        let request = if self.look.contract >= STARTS_AGAIN {
            Request::StartAgain { session: ended.id, going_on, cols, rows }
        } else {
            let SessionView { alias, program, args, .. } = ended;
            let Some(cwd) = self.open.as_ref().map(|o| o.path.clone()) else { return };
            Request::StartSession { alias: Some(alias), program, args, cwd, cols, rows }
        };
        self.start_with(request, Place::Pane(pane), front, window, cx);
    }

    /// Nothing runs in this terminal any more.
    pub fn has_ended(&self, id: &str) -> bool {
        self.terminal(id).is_none() && self.known.get(id).is_some_and(|s| s.state != SessionState::Running)
    }

    /// Terminals that ended and still have a tab in the open project.
    pub fn ended_here(&self) -> Vec<Ended> {
        let Some(open) = &self.open else { return Vec::new() };
        let tabs = open.layout.tabs.iter().enumerate();
        let all = tabs.flat_map(|(tab, inside)| panes::terminals_in(inside).into_iter().map(move |id| (tab, id)));
        let over = all.filter(|(_, id)| self.has_ended(id)).filter_map(|(tab, id)| {
            let name = self.shown_name(&id)?;
            Some(Ended { name, tab: Some(tab), ..self.ended_in(&open.key, tab, &id)? })
        });
        over.collect()
    }

    /// One that ended, as the list shows it: its tab is at this `place` in that project.
    pub fn ended_in(&self, project: &str, place: usize, id: &str) -> Option<Ended> {
        let known = self.known.get(id)?;
        // Of one that ended before this window was there, what it was started with says it.
        let started = || tool_in(known.program.as_deref(), &known.args).map(|(tool, _)| tool.name().to_owned());
        Some(Ended {
            id: id.to_owned(),
            name: known.alias.clone(),
            project: project.to_owned(),
            runs_in: runs_in(known),
            starter: self.starter_of(known),
            depth: 0,
            tab: None,
            place: Some(place),
            started_ms: known.started_at_ms,
            ended_ms: known.ended_at_ms,
            left: known.left,
            code: known.exit_code,
            pinned_from: None,
            agent: self.last_agents.get(id).cloned().or_else(started),
            stays: known.continues.is_some(),
        })
    }

    /// The terminal that started it, as what that is by now. Of one that ended before, the service
    /// says it only when it is asked for the tabs again.
    pub fn starter_of(&self, session: &SessionView) -> Option<String> {
        session.started_by.as_deref().map(|starter| self.now(starter).to_owned())
    }

    /// The terminal that goes on for this one, or this one.
    pub fn now<'a>(&'a self, id: &'a str) -> &'a str {
        let mut now = id;
        // Each has gone on once at most.
        for _ in 0..self.again.len() {
            now = self.again.get(now).map_or(now, SessionId::as_str);
        }
        now
    }

    // ---- by itself ----

    /// The terminals that stay as they are while the others go on by themselves; `None`: all do.
    pub fn those_not_to_go_on(&self) -> Option<Vec<String>> {
        let by_itself = self.settings.goes_on && self.look.contract >= GOES_ON;
        by_itself.then(|| self.settings.not_continued.clone())
    }

    /// Whatever knew the old terminals knows the new ones from now on.
    pub fn take_over(&mut self, went_on: &[WentOn], cx: &mut Context<Self>) {
        for one in went_on {
            if let Some(new) = one.new.as_ref().and_then(|new| SessionId::parse(new).ok()) {
                self.pin_instead(&one.old, new.as_str(), cx);
                self.goes_on_of_a_mod(&one.old, new.as_str());
                self.again.insert(one.old.clone(), new);
            }
        }
    }

    /// Says once how many went on in all these workspaces, and which ones could not.
    pub fn say_went_on(&mut self, all: &[(PathBuf, WentOn)], cx: &mut Context<Self>) {
        let (on, not): (Vec<_>, Vec<_>) = all.iter().partition(|(_, one)| one.new.is_some());
        let places = on.iter().map(|(path, _)| workspace_key(path)).collect::<HashSet<_>>().len();
        let (n, places) = (on.len().to_string(), (places > 1).then(|| places.to_string()));
        match (&on[..], places) {
            ([], _) => {}
            ([(path, one)], _) => {
                let name = self.named_in(path, &one.alias);
                self.say(tf(cx, "went_on.one", &[("name", &name)]), one.new.clone(), false, cx);
            }
            (_, Some(places)) => self.say(tf(cx, "went_on.places", &[("n", &n), ("places", &places)]), None, false, cx),
            ([(path, _), ..], None) => {
                let words = match self.name_of_other(path) {
                    Some(project) => tf(cx, "went_on.more_in", &[("n", &n), ("project", &project)]),
                    None => tf(cx, "went_on.more", &[("n", &n)]),
                };
                self.say(words, None, false, cx);
            }
        }
        let why = |(path, one): &&(PathBuf, WentOn)| {
            let why = refusal(one.refused.as_deref().unwrap_or_default(), cx);
            tf(cx, "went_on.not", &[("name", &self.named_in(path, &one.alias)), ("why", &why)])
        };
        let lines: Vec<_> = not.iter().map(why).collect();
        if not.len() < SEVERAL_FAILED {
            for ((_, one), line) in not.iter().zip(lines) {
                self.say(line, Some(one.old.clone()), true, cx);
            }
        } else {
            let words = tf(cx, "went_on.not_more", &[("n", &not.len().to_string())]);
            self.say_and_offer(words.clone(), Offer::Read(words, lines), FAILURE_SHOWN, cx);
        }
    }

    /// A terminal's name, with that of its workspace where that is not the open one.
    fn named_in(&self, path: &Path, name: &str) -> String {
        self.name_of_other(path).map_or(name.to_owned(), |project| format!("{name} · {project}"))
    }

    fn name_of_other(&self, path: &Path) -> Option<String> {
        let key = workspace_key(path);
        if self.open.as_ref().is_some_and(|open| open.key == key) {
            return None;
        }
        let listed = self.projects().into_iter().find(|project| project.key == key);
        Some(listed.map_or_else(|| folder_name(path), |project| project.name))
    }

    // ---- several at once ----

    /// Agents that ended with the service and can go on, tab by tab.
    pub fn left_here(&self) -> Vec<String> {
        let Some(open) = self.open.as_ref().filter(|_| matches!(self.service, Service::Up)) else { return Vec::new() };
        let left = |id: &String| {
            let away = self.settings.not_continued.contains(id);
            !away && self.has_ended(id) && self.goes_on(id).is_some() && self.known.get(id).is_some_and(|s| s.left)
        };
        open.layout.tabs.iter().flat_map(panes::terminals_in).filter(left).collect()
    }

    pub fn some_left(&self) -> bool {
        !self.left_here().is_empty()
    }

    /// Once a project is open with everything in it.
    pub fn offer_to_go_on(&mut self) {
        // Where Weavr does it by itself the rest has its buttons, each in its pane.
        self.offering = self.those_not_to_go_on().is_none() && self.left_here().len() >= SEVERAL;
    }

    /// Whether the line that offers it is shown.
    pub fn offers(&self) -> bool {
        self.offering && self.some_left()
    }

    pub fn continue_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in self.left_here() {
            self.start_over(&id, true, false, window, cx);
        }
        self.offering = false;
    }

    /// Puts the line away for good; the buttons in the panes stay.
    fn none_goes_on(&mut self, cx: &mut Context<Self>) {
        let mut all = self.left_here();
        all.append(&mut self.settings.not_continued);
        all.truncate(REMEMBERED);
        self.settings.not_continued = all;
        self.offering = false;
        self.save_settings(cx);
        cx.notify();
    }

    /// The terminal and the tool in it.
    pub fn agent_name(&self, id: &str) -> String {
        let name = self.terminal_name(id).unwrap_or_default();
        let tool = self.known.get(id).and_then(|s| tool_in(s.program.as_deref(), &s.args));
        tool.map_or(name.clone(), |(tool, _)| format!("{name} · {}", tool.name()))
    }

    pub fn draw_offer(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let count = self.left_here().len();
        let (words, all) = match count {
            1 => (t(cx, "offer.one"), "pane.continue"),
            n => (tf(cx, "offer.several", &[("n", &n.to_string())]), "offer.all"),
        };
        let said = words.clone();
        let words = cut(words).font_weight(FontWeight::SEMIBOLD);
        let away = button("offer-away", t(cx, "offer.not_now"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, _, cx| this.none_goes_on(cx)));
        let choose = (count > 1).then(|| {
            button("offer-choose", t(cx, "offer.choose"), Kind::Plain, cx).on_click(cx.listener(
                |this, ev: &ClickEvent, window, cx| {
                    let items = this.left_here().into_iter().map(MenuItem::Continue).collect();
                    this.open_menu(items, ev.position(), window, cx);
                },
            ))
        });
        let all = button("offer-all", t(cx, all), Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
            // The line comes by itself, over what somebody was about to click.
            if this.steady("band") {
                this.continue_all(window, cx);
            }
        }));
        let buttons = [Some(away), choose, Some(all)].into_iter().flatten().map(IntoElement::into_any_element).collect();
        self.band(t_.accent, icon("terminal", 18., c(t_.accent)), said, words, buttons, window, cx)
    }

    // ---- tabs in which nothing runs ----

    /// Also empty ones; not those with a conversation that can go on, and none that is pinned.
    pub fn ended_tabs(&self) -> Vec<usize> {
        let Some(open) = self.open.as_ref().filter(|_| matches!(self.service, Service::Up)) else { return Vec::new() };
        let over = |id: &String| self.has_ended(id) && self.goes_on(id).is_none();
        let tabs = open.layout.tabs.iter().enumerate();
        tabs.filter(|(_, tab)| !tab.pinned && panes::terminals_in(tab).iter().all(over)).map(|(index, _)| index).collect()
    }

    /// No question first, as when one is closed: nothing that runs is ended. The service is asked
    /// first whether a conversation goes on in one that nobody has looked at since it ended.
    pub fn close_ended_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.open.as_ref().map(|open| open.key.clone()) else { return };
        let typed = self.typed();
        self.learn_ended(window, cx, move |this, window, cx| {
            if this.open.as_ref().is_none_or(|open| open.key != key) {
                return;
            }
            let held = (this.typed() != typed).then(|| this.held(window, cx));
            let ended = this.ended_tabs();
            if let Some(open) = &mut this.open {
                for index in ended.into_iter().rev() {
                    open.layout.close_tab(index);
                }
            }
            this.after_closing(None, None, held, window, cx);
        });
    }

    // ---- ended before any window was open ----

    /// Gives each a tab with its last lines, behind the others. Once: the layout still knows a
    /// terminal whose tab was closed.
    pub fn place_unseen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        if !self.stored.contains_key(&open.key) {
            return;
        }
        let mut placed = false;
        for session in self.look.sessions.iter().filter(|s| s.unplaced) {
            let Ok(id) = SessionId::parse(&session.id) else { continue };
            let here = weavr_types::workspace_key(session.listed_in()) == open.key && !open.layout.has(&id);
            if !here {
                continue;
            }
            let (front, name) = (open.layout.active_tab, (open.layout.tabs.len() + 1).to_string());
            let pane: PaneId = open.layout.new_tab(&name);
            open.layout.assign(pane, id);
            open.layout.active_tab = front;
            placed = true;
        }
        if placed {
            self.save_layout(window, cx);
        }
    }
    // ---- started elsewhere ----

    /// Terminals of the open project that run and are in no tab. Those whose tab was closed so
    /// that they go on in the background are known to the layout.
    fn without_a_tab(&self) -> Vec<SessionView> {
        let Some(open) = self.open.as_ref().filter(|open| self.stored.contains_key(&open.key)) else { return Vec::new() };
        let known = |s: &SessionView| SessionId::parse(&s.id).is_ok_and(|id| open.layout.has(&id));
        let running = self.look.sessions.iter().filter(|s| s.state == SessionState::Running && !self.closings.has(&s.id));
        running.filter(|s| weavr_types::workspace_key(s.listed_in()) == open.key && !known(s)).cloned().collect()
    }

    /// The service was asked for a new terminal and has not answered. A look can show it before that,
    /// and nobody knows yet whose it is.
    fn waits_for_a_start(&self) -> bool {
        self.asked_to_start > 0 || self.mods.is_starting
    }

    /// Whoever started one may have a place for it, as the terminal interface does for a split:
    /// it gets the time for that, and then the layout is looked at again.
    pub fn place_started_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.placing.is_some() || self.without_a_tab().is_empty() {
            return;
        }
        self.placing = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(TIME_FOR_ITS_PLACE).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.placing = None;
                if this.waits_for_a_start() {
                    return this.place_started_soon(window, cx);
                }
                this.look_at_layout_and(window, cx, |this, window, cx| {
                    let new = this.place_started(window, cx);
                    this.say_started(&new, cx);
                });
            });
        }));
    }

    /// Gives each a tab behind the others: the keyboard stays where it is.
    pub fn place_started(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<SessionView> {
        let new = self.without_a_tab();
        if new.is_empty() || self.waits_for_a_start() {
            return Vec::new();
        }
        let held = self.held(window, cx);
        let Some(open) = &mut self.open else { return Vec::new() };
        let front = open.layout.active_tab;
        for id in new.iter().filter_map(|s| SessionId::parse(&s.id).ok()) {
            let name = (open.layout.tabs.len() + 1).to_string();
            let pane = open.layout.new_tab(&name);
            open.layout.assign(pane, id);
        }
        open.layout.active_tab = front;
        let there = self.keep_pane(&held);
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.keep_keyboard(&held, there, window, cx);
        new
    }

    /// Not of the helpers of an agent: those come and go.
    fn say_started(&mut self, new: &[SessionView], cx: &mut Context<Self>) {
        let of_an_agent = |s: &&SessionView| s.started_by.as_ref().is_some_and(|by| self.watch.agent(by).is_some());
        // That of a mod has a notice of its own.
        let of_a_mod = |s: &&SessionView| self.mods.unseen.deeds.has_started(&s.id);
        let new: Vec<_> = new.iter().filter(|s| !of_an_agent(s) && !of_a_mod(s)).collect();
        match new[..] {
            [] => {}
            [one] => self.say(tf(cx, "told.runs", &[("name", &one.alias)]), Some(one.id.clone()), false, cx),
            _ => self.say(tf(cx, "told.started_more", &[("n", &new.len().to_string())]), None, false, cx),
        }
    }
}
