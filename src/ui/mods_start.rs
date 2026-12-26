//! Agents that mods start (`mods-3`): which ones they can start and where, who could reach a new one,
//! how many are open, and what the service is asked. When one goes unseen is in `mods_unseen`.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::Context;
use serde_json::json;
use weavr_app_model::calls::Start;
use weavr_app_model::launch::{Tool, tools};
use weavr_app_model::text::printable;
use weavr_app_model::tree::Project;
use weavr_app_model::unseen::{Facts, Kind, OPEN_AT_ONCE, There, Word};
use weavr_app_model::watch::Mark;
use weavr_client::{Request, Response};
use weavr_types::{Alias, SessionState, workspace_key};

use super::mods_unseen::Line;
use super::shell::{Service, Shell, now_ms};
use super::style::tf;
use crate::shares::Shares;

/// A look at the service that began before a start does not have the new terminal yet.
const SOON: Duration = Duration::from_secs(10);

/// An agent that a mod wants to have started.
pub struct New {
    pub tool: Tool,
    /// What the workspace is stored under, its folder and its name.
    key: String,
    folder: PathBuf,
    pub workspace: String,
    name: Option<Alias>,
}

impl Shell {
    /// Asks which agents can be started, if a mod that runs may start one. The answer reaches the
    /// mods with what they are told.
    pub fn look_for_tools(&mut self, cx: &mut Context<Self>) {
        let mut running = self.mods.all.iter().filter(|m| m.runs()).filter_map(|m| m.manifest());
        let is_needed = !self.mods.tools_asked && running.any(|m| m.permissions.act);
        if !is_needed || !matches!(self.service, Service::Up) {
            return;
        }
        self.mods.tools_asked = true;
        let answer = self.link.ask(Request::AgentTools);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Response::AgentTools { starting, .. })) = answer.await else { return };
            let there = cx.background_executor().spawn(async move { tools(weavr_client::find, &starting) }).await;
            let _ = this.update(cx, |this, cx| {
                this.mods.tools = there;
                this.tell_mods(cx);
            });
        })
        .detach();
    }

    // ---- one comes ----

    pub fn take_start(&mut self, id: &str, from: (u64, u32), ask: Start, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(tool) = self.mods.tools.iter().find(|tool| tool.id == ask.agent).cloned() else {
            return Err("there is no such agent: weavr.agents() has those that can be started".to_owned());
        };
        let Project { key, name: workspace, folder, .. } = self.workspace_called(&ask.workspace)?;
        let name = match ask.name.as_deref().map(Alias::from_text) {
            Some(None) => return Err("the name has nothing that a name of a terminal can have".to_owned()),
            name => name.flatten(),
        };
        if self.are_open_enough(cx) {
            return Err(self.say_enough_open(id, cx));
        }
        let new = New { tool, key, folder, workspace, name };
        self.take_one(id, from, String::new(), ask.task, Some(Box::new(new)), cx)
    }

    /// One that Weavr lists: by its folder, or by its name if only one has it.
    fn workspace_called(&self, wanted: &str) -> Result<Project, String> {
        let (all, key) = (self.projects(), workspace_key(Path::new(wanted)));
        if let Some(one) = all.iter().find(|project| project.key == key) {
            return Ok(one.clone());
        }
        let mut called = all.into_iter().filter(|project| project.name == wanted);
        match (called.next(), called.next()) {
            (Some(one), None) => Ok(one),
            (Some(_), Some(_)) => Err("more than one workspace has this name: give its folder".to_owned()),
            _ => Err("there is no such workspace".to_owned()),
        }
    }

    /// With whom the workspace of the new terminal, or the whole computer, is shared: they could
    /// reach it.
    pub fn who_reaches(&self, new: &New, shares: &Shares, cx: &gpui::App) -> Vec<String> {
        let mut who = Vec::new();
        for grant in shares.of("", &new.key) {
            let everyone = || tf(cx, "mods.everyone_on", &[("team", &printable(&grant.team))]).to_string();
            let one = grant.grantee.as_deref().map_or_else(everyone, printable);
            if !who.contains(&one) {
                who.push(one);
            }
        }
        who
    }

    // ---- how many are open ----

    fn there(&self, id: &str, now: Instant) -> There {
        let runs = self.look.sessions.iter().any(|s| s.id == id && s.state == SessionState::Running);
        let is_new = || self.mods.fresh.get(id).is_some_and(|since| now.saturating_duration_since(*since) < SOON);
        match runs {
            true if self.watch.agent(id).is_some() => There::Agent,
            true => There::Nobody,
            false if is_new() => There::Nobody,
            false => There::Ended,
        }
    }

    /// The terminals that mods started and that are open.
    fn open_of_mods(&self, cx: &gpui::App) -> Vec<&str> {
        let now = cx.background_executor().now();
        self.mods.unseen.deeds.open(move |id| self.there(id, now)).collect()
    }

    pub fn are_open_enough(&self, cx: &gpui::App) -> bool {
        self.open_of_mods(cx).len() >= OPEN_AT_ONCE
    }

    /// Names the ones that are finished: they are open because nobody has read them yet.
    pub fn say_enough_open(&mut self, id: &str, cx: &mut Context<Self>) -> String {
        let is_done =
            |id: &&str| self.terminal(id).is_some_and(|t| t.agent.is_some() && matches!(t.mark, None | Some(Mark::Done)));
        let done = self.open_of_mods(cx).into_iter().filter(is_done).filter_map(|id| self.full_name(id));
        let (done, count) = (done.collect::<Vec<_>>().join(", "), OPEN_AT_ONCE.to_string());
        let words = if done.is_empty() { "mods.enough_open" } else { "mods.enough_open_done" };
        self.say_once(id, words, &[("count", &count), ("names", &done)], cx);
        format!("{count} agents that mods started are open, and no more may be")
    }

    /// With each look: notes which of them had an agent, for one whose agent is gone counts no more.
    pub fn look_at_started(&mut self, cx: &gpui::App) {
        let now = cx.background_executor().now();
        let mut deeds = std::mem::take(&mut self.mods.unseen.deeds);
        let is_new = deeds.look(|id| self.there(id, now));
        self.mods.unseen.deeds = deeds;
        if is_new {
            self.mods.note_deeds();
        }
        self.mods.fresh.retain(|_, since| now.saturating_duration_since(*since) < SOON);
    }

    /// It has a new id after a restart, and is still the one that a mod started.
    pub fn goes_on_of_a_mod(&mut self, old: &str, new: &str) {
        if self.mods.unseen.deeds.goes_on(old, new) {
            self.mods.note_deeds();
        }
    }

    // ---- it starts ----

    /// Asks the service who could reach the new terminal at this moment, and starts the agent if
    /// nothing changed for that.
    pub fn look_and_start(&self, n: u64, cx: &mut Context<Self>) {
        let answer = self.link.ask(Request::SharesHere);
        cx.spawn(async move |this, cx| {
            let held = match answer.await {
                Ok(Ok(Response::Shares { shares })) => Some(Shares::new(&shares, now_ms())),
                _ => None,
            };
            let begun = this.update(cx, |this, cx| {
                let new = this.mods.lines.iter().find(|line| line.n == n)?.start.as_deref()?;
                let who = held.map(|held| this.who_reaches(new, &held, cx));
                let line = this.on_facts(n, true, &Facts::of_a_start(who), cx)?;
                let request = this.request_for(line.start.as_deref()?, &line.line);
                this.mods.is_starting = true;
                Some((line, this.link.ask(request)))
            });
            let Ok(Some((line, answer))) = begun else { return };
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| this.on_started(&line, answer.ok().and_then(Result::ok), cx));
        })
        .detach();
    }

    /// No option and no model: the tool asks for its own permissions as always (WR-SEC-10).
    fn request_for(&self, new: &New, task: &str) -> Request {
        let taken = |name: &str| self.terminals.iter().any(|t| t.name.eq_ignore_ascii_case(name));
        let name = new.name.clone().or_else(|| Alias::from_text(&new.tool.program));
        let alias = name.map(|name| name.free(taken).to_string());
        let (tool, task, cwd) = (new.tool.id.clone(), Some(task.to_owned()), new.folder.clone());
        Request::StartAgent { tool, model: None, task, alias, cwd, cols: 100, rows: 30 }
    }

    /// The new terminal gets its tab behind the others, as one that was started elsewhere.
    fn on_started(&mut self, line: &Line, answer: Option<Response>, cx: &mut Context<Self>) {
        self.mods.is_starting = false;
        let deeds = &mut self.mods.unseen.deeds;
        let answer = match answer {
            Some(Response::Session { session }) => {
                let (id, name) = (session.id.clone(), session.alias.clone());
                deeds.did_start(&line.terminal, &id, &name);
                // Its `id` and not its name: other agents read this too, and an id has a plain form.
                let description = tf(cx, "mods.started_by", &[("id", &line.of)]).to_string();
                // Without it the terminal only says less.
                drop(self.link.ask(Request::Describe { target: id.clone(), description }));
                self.mods.fresh.insert(id.clone(), cx.background_executor().now());
                self.learn(vec![(*session).clone()]);
                self.look.sessions.push(*session);
                if line.word() == &Word::Unseen {
                    self.say_unseen(&line.of, Kind::Start, &id, cx);
                }
                Ok(json!({"id": id, "name": name}))
            }
            Some(Response::Error { code }) => {
                deeds.did_not_start(&line.terminal);
                Err(format!("the agent was not started: {code}"))
            }
            // It may run: what was noted stays.
            _ => Err("nobody knows whether the agent was started".to_owned()),
        };
        self.mods.note_deeds();
        self.answer(&line.of, line.run, line.call, answer);
        self.link.look_now();
        cx.notify();
    }
}
