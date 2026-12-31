//! Lines that mods give to agents, and agents that they start (`mods-3`): when one is shown to its
//! owner first, when it waits, when it goes, and the list of what was done. The start itself is in
//! `mods_start`.
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{ClickEvent, Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*};
use tokio::sync::mpsc::unbounded_channel;
use weavr_app_model::mods::as_words;
use weavr_app_model::unseen::{Deed, Deeds, Facts, Kind as What, Next, Word, next};
use weavr_app_model::watch::Mark;

use super::dialogs::buttons;
use super::mods::Mods;
use super::mods_start::New;
use super::parts::{Kind, button, read, said, small, wrap};
use super::settings_view::switch;
use super::shell::{Shell, now_ms};
use super::stops::stop;
use super::style::{c, mono_font, t, tf, theme, u};
use super::talk_view::day_words;
use crate::clock::{local, time_of_day};
use crate::link::{Attachment, Send};
use crate::mods::facts;

/// So long a line waits, for the agent or for its owner.
const WAITS: Duration = Duration::from_secs(600);
/// Nobody typed in the terminal for so long: a line does not get between their words.
const UNTOUCHED: Duration = Duration::from_secs(20);
/// A view of its own needs so long to be there.
const TO_ATTACH: Duration = Duration::from_millis(500);
/// After a line the service needs a moment to see that the agent works.
const BETWEEN_LINES: Duration = Duration::from_secs(5);
/// How often what waits is looked at while nothing else happens.
const LOOK: Duration = Duration::from_secs(1);
/// What goes unseen within this time is told in one notice.
const ONE_NOTICE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
/// Lines of one mod that wait at the same time.
const AT_ONCE: usize = 8;
/// So much of the list is there at first.
const AT_FIRST: usize = 10;

/// A line that a mod wants to give to an agent.
pub struct Line {
    pub n: u64,
    pub of: String,
    pub run: u64,
    pub call: u32,
    pub terminal: String,
    pub line: String,
    /// It is the task of an agent that is to be started, and `terminal` is empty.
    pub start: Option<Box<New>>,
    since: Instant,
    word: Word,
    /// Who else sees the terminal live, as its owner is told when they are asked.
    live: Option<Vec<String>>,
    /// It is on its way: a view is attached, and the service is asked for the last time.
    looking: bool,
    /// It is the message of a teammate that the person gave to an agent, and of no mod.
    pub message: Option<String>,
}

/// What is known about lines, beside the lines themselves.
#[derive(Default)]
pub struct Unseen {
    pub deeds: Deeds,
    /// How many lines there were.
    lines: u64,
    follows: bool,
    /// When a line went into a terminal last.
    went: HashMap<String, Instant>,
    /// The notice of each mod: since when it is there, how many lines or starts it tells of, its
    /// number.
    told: HashMap<(String, What), (Instant, usize, u64)>,
    /// The card on which its owner turned the switch on, as it stood then. Any other card is not that
    /// one: the switch is off there.
    lets: Option<String>,
    /// When it was said that a mod wanted more than one of the limits lets go.
    enough: HashMap<(String, &'static str), Instant>,
}

/// What the card about a line says of going without being asked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lets {
    /// Its owner can let it from here.
    Offered,
    /// The switch over all mods is off, and that of this mod would do nothing.
    AllAsk,
    /// Nothing: the card comes in any case, or this mod is let already.
    No,
}

impl Line {
    pub fn word(&self) -> &Word {
        &self.word
    }

    pub fn what(&self) -> What {
        if self.start.is_some() { What::Start } else { What::Line }
    }
}

impl Mods {
    fn put(&mut self, line: Line) {
        self.unseen.lines += 1;
        self.lines.push(Line { n: self.unseen.lines, ..line });
    }

    /// For tests: how many lines there were, whatever became of them.
    pub fn lines_so_far(&self) -> u64 {
        self.unseen.lines
    }

    /// Whether this mod may do that without its owner seeing it first.
    pub fn may_unseen(&self, id: &str, what: What) -> bool {
        let kept = self.kept(id);
        let is_let = if what == What::Start { kept.starts_unasked } else { kept.unasked };
        is_let && !self.decided.always_ask
    }

    /// Whether this line goes without its owner seeing it first. That is for the run that gave it: once
    /// it is gone, its owner is asked.
    fn goes_unseen(&self, line: &Line) -> bool {
        let may = self.may_run(&line.of, line.run);
        let is_its = if line.what() == What::Start { may.act } else { may.send };
        is_its && self.may_unseen(&line.of, line.what())
    }

    /// Writes down what was done.
    pub fn note_deeds(&self) -> bool {
        self.store.as_ref().is_none_or(|store| store.note(&self.unseen.deeds).is_ok())
    }

    /// Takes the list of what a mod did away.
    pub fn forget_deeds(&mut self, id: &str) {
        self.unseen.deeds.clear(id);
        self.note_deeds();
    }
}

fn line(of: &str, terminal: &str, line: String, word: Word, since: Instant) -> Line {
    let (of, terminal, start) = (of.to_owned(), terminal.to_owned(), None);
    Line { n: 0, of, run: 0, call: 0, terminal, line, start, since, word, live: None, looking: false, message: None }
}

fn all_ask_words(cx: &gpui::App) -> SharedString {
    tf(cx, "mods.lets_all_ask", &[("switch", &t(cx, "mods.unseen_all"))])
}

/// Types the line and Enter. Every line for an agent goes through here.
async fn write(line: String, way: &Attachment, timer: &gpui::BackgroundExecutor) {
    let Attachment { screen, send, .. } = way;
    let line = as_words(&line);
    let bracketed = screen.parser().screen().bracketed_paste();
    let text = if bracketed { format!("\x1b[200~{line}\x1b[201~") } else { line };
    let _ = send.send(Send::Input(text.into_bytes()));
    // An agent takes an Enter that comes with the text for a part of it.
    timer.timer(Duration::from_millis(200)).await;
    let _ = send.send(Send::Input(b"\r".to_vec()));
}

impl Shell {
    // ---- a line comes ----

    pub fn take_line(
        &mut self,
        id: &str,
        from: (u64, u32),
        terminal: String,
        text: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match self.terminal(&terminal) {
            None => return Err("there is no such terminal".to_owned()),
            Some(t) if t.agent.is_none() => return Err("there is no agent in this terminal".to_owned()),
            _ => {}
        }
        self.take_one(id, from, terminal, text, None, cx)
    }

    /// Takes a line, or the task for a new agent.
    pub fn take_one(
        &mut self,
        id: &str,
        (run, call): (u64, u32),
        terminal: String,
        text: String,
        start: Option<Box<New>>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.mods.lines.iter().filter(|line| line.of == id).count() >= AT_ONCE {
            return Err("too many lines and starts wait already".to_owned());
        }
        let line = line(id, &terminal, text, Word::Shown, cx.background_executor().now());
        let mut line = Line { run, call, start, ..line };
        if self.mods.goes_unseen(&line) {
            line.word = Word::Unseen;
            let is_free = self.facts_known(&line, cx).live.is_some_and(|live| live.is_empty());
            if is_free && self.mods.unseen.deeds.are_enough(line.what(), now_ms()) {
                self.mods.unseen.lines += 1;
                return Err(self.say_enough(id, line.what(), cx));
            }
        }
        self.mods.put(line);
        self.type_lines(cx);
        Ok(())
    }

    /// A teammate's message on its way to an agent: its owner pressed.
    pub fn put_message(&mut self, message: &str, terminal: &str, text: String, cx: &mut Context<Self>) {
        let since = cx.background_executor().now();
        let message = Some(message.to_owned());
        self.mods.put(Line { message, ..line("", terminal, text, Word::Yes(None), since) });
    }

    /// The same without a press: its command runs by itself (`conversation-8`).
    pub fn put_message_alone(&mut self, message: &str, terminal: &str, text: String, cx: &mut Context<Self>) {
        let since = cx.background_executor().now();
        let message = Some(message.to_owned());
        self.mods.put(Line { message, ..line("", terminal, text, Word::Unseen, since) });
        self.type_lines(cx);
    }

    /// A line that waits for its owner's word, as if the mod had asked: for the test of the windows.
    pub fn ask_for_a_test(&mut self, id: &str, terminal: &str, text: &str, cx: &mut Context<Self>) {
        let since = cx.background_executor().now();
        self.mods.put(line(id, terminal, text.to_owned(), Word::Shown, since));
        self.type_lines(cx);
    }

    // ---- its owner is asked ----

    /// The line the person is asked about.
    pub fn asked_line(&self) -> Option<&Line> {
        let is_there = |line: &&Line| line.start.is_some() || self.terminal(&line.terminal).is_some();
        self.mods.lines.iter().filter(is_there).find(|line| line.word == Word::Shown)
    }

    /// What the card about it has to be read for, and who sees the terminal.
    pub fn is_asked_about(&self) -> Option<String> {
        self.asked_line().map(|line| format!("{} {} {:?}", line.n, line.line, line.live))
    }

    fn lets(&self, line: &Line) -> Lets {
        let kept = self.mods.kept(&line.of);
        let is_let = if line.what() == What::Start { kept.starts_unasked } else { kept.unasked };
        // Weavr shows it in any case where somebody else would see it, or nobody knows.
        if line.message.is_some() || !line.live.as_ref().is_some_and(Vec::is_empty) {
            Lets::No
        } else if self.mods.decided.always_ask {
            Lets::AllAsk
        } else if is_let {
            Lets::No
        } else {
            Lets::Offered
        }
    }

    /// Whether its owner turned the switch on that very card on.
    pub fn is_letting(&self) -> bool {
        let on = self.mods.unseen.lets.is_some() && self.mods.unseen.lets == self.is_asked_about();
        on && self.asked_line().is_some_and(|line| self.lets(line) == Lets::Offered)
    }

    /// Turns that switch. It changes nothing before its owner says yes to the line.
    fn turn_letting(&mut self, cx: &mut Context<Self>) {
        self.mods.unseen.lets = if self.is_letting() { None } else { self.is_asked_about() };
        cx.notify();
    }

    /// The answer of the person to that one.
    fn answer_line(&mut self, yes: bool, cx: &mut Context<Self>) {
        let lets = yes && self.is_letting();
        self.mods.unseen.lets = None;
        let Some(n) = self.asked_line().map(|line| line.n) else { return };
        let Some(at) = self.mods.lines.iter().position(|line| line.n == n) else { return };
        if yes {
            let line = &mut self.mods.lines[at];
            (line.word, line.since) = (Word::Yes(line.live.clone()), cx.background_executor().now());
            let (of, what) = (line.of.clone(), line.what());
            if lets {
                // As in the settings of the mod, each of the two by itself.
                self.change_kept(&of, cx, |kept| match what {
                    What::Line => kept.unasked = true,
                    What::Start => kept.starts_unasked = true,
                });
            }
            self.type_lines(cx);
        } else {
            let line = self.mods.lines.remove(at);
            self.tell_of_line(&line, Err("the person said no"), cx);
        }
        cx.notify();
    }

    // ---- it goes ----

    fn is_free(&self, terminal: &str, cx: &gpui::App) -> bool {
        let rests = |mark| matches!(mark, None | Some(Mark::Done | Mark::Background));
        self.terminal(terminal).is_some_and(|t| t.agent.is_some() && rests(t.mark))
            && !self.views.get(terminal).is_some_and(|(view, _)| view.read(cx).typed_within(UNTOUCHED, cx))
    }

    /// What is to become of a line, as far as the facts go. A teammate's message that was given by the
    /// owner's own hand waits only for the agent.
    fn next_of(&self, line: &Line, facts: &Facts, cx: &gpui::App) -> Next {
        match &line.message {
            Some(_) if line.word != Word::Unseen => Next::Go,
            Some(message) => next(&line.word, self.goes_alone(message, &line.terminal, &line.line, cx), facts),
            None => next(&line.word, self.mods.goes_unseen(line), facts),
        }
    }

    /// As the last look had it.
    fn facts_known(&self, line: &Line, cx: &gpui::App) -> Facts {
        match &line.start {
            Some(new) => Facts::of_a_start(Some(self.who_reaches(new, &self.shares, cx))),
            None => facts::known(&self.look, &line.terminal),
        }
    }

    /// Whoever gave the line learns what became of it.
    fn tell_of_line(&mut self, line: &Line, went: Result<(), &str>, cx: &mut Context<Self>) {
        match &line.message {
            Some(message) => self.on_given(message, &line.terminal, went.is_ok(), cx),
            None => self.answer(&line.of, line.run, line.call, went.map(|()| true.into()).map_err(str::to_owned)),
        }
    }

    /// Looks at every line that waits: which goes now, which is shown first, and which waited too
    /// long.
    pub fn type_lines(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.mods.unseen.went.retain(|_, at| now.saturating_duration_since(*at) < BETWEEN_LINES);
        let mut busy: HashSet<String> = self.mods.unseen.went.keys().cloned().collect();
        busy.extend(self.mods.lines.iter().filter(|line| line.looking).map(|line| line.terminal.clone()));
        // A start has no terminal yet, so all of them stand under the same empty name.
        busy.extend(self.mods.is_starting.then(String::new));
        for mut line in std::mem::take(&mut self.mods.lines) {
            let terminal = self.terminal(&line.terminal);
            let over = match terminal {
                None if line.start.is_none() => Some("the terminal is gone"),
                _ if now.saturating_duration_since(line.since) > WAITS => Some("the agent was not free in time"),
                _ => None,
            };
            if let Some(why) = over {
                self.tell_of_line(&line, Err(why), cx);
                continue;
            }
            let facts = self.facts_known(&line, cx);
            match self.next_of(&line, &facts, cx) {
                // Its card stands there again.
                Next::Show if line.message.is_some() => {
                    cx.notify();
                    continue;
                }
                Next::Show => (line.word, line.live) = (Word::Shown, facts.live),
                // One at a time: the agent works after the first. So do starts, which are counted.
                Next::Go if !busy.contains(&line.terminal) && (line.start.is_some() || self.is_free(&line.terminal, cx)) => {
                    busy.insert(line.terminal.clone());
                    line.looking = true;
                    if line.start.is_some() {
                        self.look_and_start(line.n, cx);
                    } else {
                        self.look_and_type(&line, cx);
                    }
                }
                _ => {}
            }
            self.mods.lines.push(line);
        }
        // The card changed below the switch: also if it becomes what it was, nobody turned it on there.
        if !self.is_letting() {
            self.mods.unseen.lets = None;
        }
        self.follow_lines(cx);
    }

    /// Time alone can let a line go or end it, and a quiet service wakes nobody.
    fn follow_lines(&mut self, cx: &mut Context<Self>) {
        if self.mods.lines.is_empty() || std::mem::replace(&mut self.mods.unseen.follows, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let waits = this.update(cx, |this, cx| {
                    this.type_lines(cx);
                    this.mods.unseen.follows = !this.mods.lines.is_empty();
                    this.mods.unseen.follows
                });
                if !waits.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Asks the service how things are at this moment, and types the line if they still are as
    /// they have to be: into the terminal as it is shown, or through a view of its own.
    fn look_and_type(&self, line: &Line, cx: &mut Context<Self>) {
        let (n, terminal, is_given) = (line.n, line.terminal.clone(), line.message.is_some() && line.word != Word::Unseen);
        let shown = self.views.get(&terminal).and_then(|(view, _)| view.read(cx).line());
        let is_shown = shown.is_some();
        let mut way = match shown {
            Some((screen, send)) => Attachment { screen, send, dirty: unbounded_channel().1 },
            None => self.link.attach(&terminal),
        };
        if !is_shown {
            // A view is attached once it told a size, and what it sends before that is lost. This
            // size leaves the terminal the one it has.
            let _ = way.send.send(Send::Resize(0, 0));
        }
        let (link, contract) = (self.link.clone(), self.look.contract);
        cx.spawn(async move |this, cx| {
            let timer = cx.background_executor().clone();
            if !is_shown {
                timer.timer(TO_ATTACH).await;
            }
            let mut is_there = is_shown || way.dirty.try_recv().is_ok();
            let facts = if is_there && !is_given { facts::ask(&link, contract, &terminal).await } else { Facts::default() };
            // A view that could not be attached gives the same sign, but it has ended.
            is_there &= way.screen.end().is_none();
            if let Ok(Some(line)) = this.update(cx, |this, cx| this.on_facts(n, is_there, &facts, cx)) {
                write(line.line, &way, &timer).await;
                // A view of its own goes away with this.
                timer.timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
    }

    /// The line if it goes now, or the agent if it starts. It is noted before that.
    pub fn on_facts(&mut self, n: u64, is_there: bool, facts: &Facts, cx: &mut Context<Self>) -> Option<Line> {
        let at = self.mods.lines.iter().position(|line| line.n == n)?;
        self.mods.lines[at].looking = false;
        // It is tried again with the next look.
        if !is_there {
            return None;
        }
        let (of, terminal) = (self.mods.lines[at].of.clone(), self.mods.lines[at].terminal.clone());
        let what = self.mods.lines[at].what();
        let is_message = self.mods.lines[at].message.is_some();
        let show = |this: &mut Shell, cx: &mut Context<Self>| {
            if is_message {
                this.mods.lines.remove(at);
                cx.notify();
                return None;
            }
            let line = &mut this.mods.lines[at];
            (line.word, line.live) = (Word::Shown, facts.live.clone());
            // What the window shows is behind.
            this.link.look_now();
            cx.notify();
            None
        };
        match self.next_of(&self.mods.lines[at], facts, cx) {
            Next::Show => return show(self, cx),
            Next::Wait => return None,
            Next::Go if what == What::Line && !self.is_free(&terminal, cx) => return None,
            Next::Go => {}
        }
        if let Some(message) = self.mods.lines[at].message.clone() {
            let alone = self.mods.lines[at].word == Word::Unseen;
            if alone && !self.note_alone(&message, &terminal, cx) {
                return show(self, cx);
            }
            let line = self.mods.lines.remove(at);
            self.mods.unseen.went.insert(terminal, cx.background_executor().now());
            self.tell_of_line(&line, Ok(()), cx);
            return Some(line);
        }
        let (at_ms, seen) = (now_ms(), self.mods.lines[at].word != Word::Unseen);
        let too_many = if what == What::Start && self.are_open_enough(cx) {
            Some(self.say_enough_open(&of, cx))
        } else if !seen && self.mods.unseen.deeds.are_enough(what, at_ms) {
            Some(self.say_enough(&of, what, cx))
        } else {
            None
        };
        if let Some(why) = too_many {
            let line = self.mods.lines.remove(at);
            self.tell_of_line(&line, Err(&why), cx);
            return None;
        }
        let (name, terminal) = match &self.mods.lines[at].start {
            // There is no terminal yet.
            Some(new) => (new.workspace.clone(), format!("new {at_ms} {n}")),
            None => (self.full_name(&terminal).unwrap_or_default(), terminal),
        };
        let text = self.mods.lines[at].line.clone();
        let before = self.mods.unseen.deeds.clone();
        self.mods.unseen.deeds.note(Deed { of: of.clone(), kind: what, at_ms, terminal: terminal.clone(), name, text, seen });
        // Nothing goes unseen that its owner could not read about afterwards.
        if !self.mods.note_deeds() && !seen {
            self.mods.unseen.deeds = before;
            return show(self, cx);
        }
        let mut line = self.mods.lines.remove(at);
        if what == What::Start {
            // Whoever starts it tells of it when the terminal is there.
            line.terminal = terminal;
        } else {
            self.mods.unseen.went.insert(terminal.clone(), cx.background_executor().now());
            self.tell_of_line(&line, Ok(()), cx);
            if !seen {
                self.say_unseen(&of, What::Line, &terminal, cx);
            }
        }
        Some(line)
    }

    // ---- what its owner hears and reads ----

    /// Who did what where, never the text (WR-UI-09). Several within a minute are one notice.
    pub fn say_unseen(&mut self, id: &str, what: What, terminal: &str, cx: &mut Context<Self>) {
        let (now, of) = (cx.background_executor().now(), (id.to_owned(), what));
        let told = self.mods.unseen.told.get(&of).filter(|told| now.saturating_duration_since(told.0) < ONE_NOTICE).copied();
        let (since, many) = told.map_or((now, 1), |(since, many, notice)| {
            self.dismiss(notice, cx);
            (since, many + 1)
        });
        let about = [
            ("name", self.name_of_mod(id, cx)),
            ("terminal", self.full_name(terminal).unwrap_or_default()),
            ("count", many.to_string()),
        ];
        let about: Vec<(&str, &str)> = about.iter().map(|(key, value)| (*key, value.as_str())).collect();
        let words = match (what, many) {
            (What::Line, 1) => "mods.wrote",
            (What::Line, _) => "mods.wrote_more",
            (What::Start, 1) => "mods.began",
            (What::Start, _) => "mods.began_more",
        };
        let words = tf(cx, words, &about);
        let notice = self.say_noted(words, terminal.to_owned(), cx);
        self.mods.unseen.told.insert(of, (since, many, notice));
    }

    /// Says that this mod wants more than may go, and why in words for its author.
    fn say_enough(&mut self, id: &str, what: What, cx: &mut Context<Self>) -> String {
        let count = what.an_hour().to_string();
        let (words, why) = match what {
            What::Line => ("mods.enough", "lines an hour go"),
            What::Start => ("mods.enough_starts", "agents an hour are started"),
        };
        self.say_once(id, words, &[("count", &count)], cx);
        format!("no more than {count} {why} without being seen first")
    }

    /// Whether this was not said about it in the last hour. It counts as said then.
    pub fn is_new_in_hour(&mut self, id: &str, words: &'static str, cx: &gpui::App) -> bool {
        let (now, of) = (cx.background_executor().now(), (id.to_owned(), words));
        let told = self.mods.unseen.enough.get(&of);
        let is_new = told.is_none_or(|at| now.saturating_duration_since(*at) >= HOUR);
        if is_new {
            self.mods.unseen.enough.insert(of, now);
        }
        is_new
    }

    /// One of the limits, once an hour for each mod.
    pub fn say_once(&mut self, id: &str, words: &'static str, more: &[(&str, &str)], cx: &mut Context<Self>) {
        if self.is_new_in_hour(id, words, cx) {
            let name = self.name_of_mod(id, cx);
            let about: Vec<(&str, &str)> = std::iter::once(("name", name.as_str())).chain(more.iter().copied()).collect();
            self.say(tf(cx, words, &about), None, false, cx);
        }
    }

    /// Who else sees the terminal of the line that is asked about, or could reach that of the agent,
    /// if somebody does or nobody can tell.
    fn seen_by(&self, line: &Line, cx: &gpui::App) -> Option<SharedString> {
        let (names, untold) = match line.what() {
            What::Line => ("mods.line_live", "mods.line_untold"),
            What::Start => ("mods.start_reached", "mods.start_untold"),
        };
        match line.live.as_deref() {
            Some([]) => None,
            Some(logins) => Some(tf(cx, names, &[("names", &logins.join(", "))])),
            None => Some(t(cx, untold)),
        }
    }

    /// The whole question for a screen reader.
    pub fn words_of_line(&self, cx: &gpui::App) -> Option<String> {
        let line = self.asked_line()?;
        let plan = line.start.as_ref().map(|new| tf(cx, "mods.start_what", &[("agent", &new.tool.name)]));
        let all_ask = (self.lets(line) == Lets::AllAsk).then(|| all_ask_words(cx));
        let words = [Some(line.line.clone().into()), self.seen_by(line, cx), plan, all_ask];
        Some(words.into_iter().flatten().collect::<Vec<_>>().join(" "))
    }

    /// The line a mod wants to give to an agent, over the terminals, until the person decides.
    pub fn draw_line_card(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let asked = self.asked_line()?;
        let name = self.name_of_mod(&asked.of, cx);
        let (title, what, yes_) = match &asked.start {
            Some(new) => {
                let about = [("name", name.as_str()), ("agent", &new.tool.name), ("workspace", &new.workspace)];
                (tf(cx, "mods.start_title", &about), tf(cx, "mods.start_what", &about), t(cx, "mods.start_yes"))
            }
            None => {
                let terminal = self.full_name(&asked.terminal).unwrap_or_default();
                let title = tf(cx, "mods.line_title", &[("name", &name), ("terminal", &terminal)]);
                (title, t(cx, "mods.line_what"), t(cx, "mods.line_yes"))
            }
        };
        let lets = self.draw_lets(asked, &name, cx);
        let answer = |yes: bool| {
            cx.listener(move |this: &mut Shell, _: &ClickEvent, _, cx| {
                if this.steady("line") {
                    this.answer_line(yes, cx);
                }
            })
        };
        let (no, yes) = (answer(false), answer(true));
        let no = button("line no", t(cx, "mods.line_no"), Kind::Plain, cx).on_click(no);
        let yes = button("line yes", yes_, Kind::Main, cx).on_click(yes);
        let line = div().mt(u(8.)).p(u(10.)).rounded(u(5.)).bg(c(t_.screen)).font(mono_font(false, false, cx));
        let seen_by = self.seen_by(asked, cx).map(|words| {
            small(cx).mt(u(6.)).text_color(c(t_.warning)).debug_selector(|| "line seen by".into()).child(wrap(words))
        });
        Some(
            div()
                .id("line card")
                .w(u(440.))
                .max_w_full()
                .p(u(14.))
                .child(wrap(title).font_weight(FontWeight::SEMIBOLD))
                .child(line.child(wrap(asked.line.clone())))
                .children(seen_by)
                .child(small(cx).mt(u(6.)).child(wrap(what)))
                .children(lets)
                .child(buttons().child(no).child(yes)),
        )
    }

    /// The switch with which its owner lets this mod from here, or why there is none. The words are
    /// Weavr's; of the mod there is only its name.
    fn draw_lets(&self, line: &Line, name: &str, cx: &mut Context<Self>) -> Option<Div> {
        let place = div().mt(u(10.)).pt(u(10.)).border_t_1().border_color(c(theme(cx).line));
        let (label, hint) = match line.what() {
            What::Line => ("mods.line_lets", "mods.unasked_hint"),
            What::Start => ("mods.start_lets", "mods.starts_unasked_hint"),
        };
        match self.lets(line) {
            Lets::No => return None,
            Lets::AllAsk => return Some(place.child(small(cx).child(wrap(all_ask_words(cx))))),
            Lets::Offered => {}
        }
        let (on, label) = (self.is_letting(), tf(cx, label, &[("name", name)]));
        let control = switch("line lets", on, label.clone(), cx).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            if this.steady("line") {
                this.turn_letting(cx);
            }
        }));
        // With large text in a small window the control goes below its words.
        let row = div().debug_selector(|| "line lets".into()).flex().flex_wrap().items_center().gap(u(8.));
        let row = row.child(div().flex_1().min_w(u(130.)).child(wrap(label).line_height(u(18.)))).child(control);
        let means = on.then(|| {
            let words = [t(cx, hint), t(cx, "mods.lets_off")];
            let means = said(div().id("what it lets"), words.join(" "));
            means.child(small(cx).mt(u(6.)).flex().flex_col().gap(u(4.)).children(words.map(wrap)))
        });
        Some(place.child(row).children(means))
    }

    /// The switch over all mods.
    pub fn turn_unseen(&mut self, on: bool, cx: &mut Context<Self>) {
        self.mods.decided.always_ask = !on;
        self.keep_decisions(cx);
        self.type_lines(cx);
        self.tell_mods(cx);
    }

    /// The last things a mod did, for its owner. Nothing if there is nothing.
    pub fn draw_deeds(&self, id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let many = self.mods.unseen.deeds.of(id).count();
        if many == 0 {
            return None;
        }
        let all = self.mods.chosen.as_ref().is_some_and(|chosen| chosen.all_deeds);
        let first = if all { many } else { AT_FIRST };
        let mut rows = div().id("deeds").role(Role::List).aria_label(t(cx, "mods.did")).flex().flex_col();
        for (n, deed) in self.mods.unseen.deeds.of(id).take(first).enumerate() {
            rows = rows.child(self.draw_deed(n, deed, cx));
        }
        let more = (many > first).then(|| {
            button("all deeds", t(cx, "mods.did_all"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
                if let Some(chosen) = &mut this.mods.chosen {
                    chosen.all_deeds = true;
                }
                cx.notify();
            }))
        });
        let of = id.to_owned();
        let clear =
            button("clear deeds", t(cx, "mods.did_clear"), Kind::Plain, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.mods.forget_deeds(&of);
                cx.notify();
            }));
        let title = div().mt(u(12.)).font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, "mods.did")));
        let what = small(cx).child(read(wrap(t(cx, "mods.did_what")), t(cx, "mods.did_what")));
        let ways = div().mt(u(6.)).flex().flex_wrap().gap(u(8.)).children(more).child(clear);
        Some(div().child(title).child(what).child(rows).child(ways))
    }

    fn draw_deed(&self, n: usize, deed: &Deed, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        const DAY: i64 = 86_400_000;
        let which = local(deed.at_ms).div_euclid(DAY);
        let is_today = which == local(now_ms()).div_euclid(DAY);
        let day = (!is_today).then(|| day_words(which, cx).to_string());
        let how = t(cx, if deed.seen { "mods.did_seen" } else { "mods.did_unseen" }).to_string();
        let began = (deed.kind == What::Start).then(|| t(cx, "mods.did_start").to_string());
        let head = [day, Some(time_of_day(deed.at_ms)), Some(deed.name.clone()), began, Some(how)];
        let head = head.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let id: SharedString = format!("deed {n}").into();
        let row = div()
            .id(id.clone())
            .debug_selector(|| format!("deed {n}"))
            .py(u(6.))
            .px(u(6.))
            .border_b_1()
            .border_color(c(t_.line))
            .aria_label(format!("{head}: {}", deed.text))
            .child(small(cx).child(wrap(head)))
            .child(wrap(deed.text.clone()).line_height(u(18.)));
        if self.terminal(&deed.terminal).is_none() {
            return row.role(Role::ListItem);
        }
        let terminal = deed.terminal.clone();
        let row = row.role(Role::Button).cursor_pointer().hover(|d| d.bg(c(t_.select)));
        let row = row.focus_visible(|d| d.border_color(c(t_.accent)).border_1());
        stop(row, id.into(), cx).on_click(cx.listener(move |this, _: &ClickEvent, window: &mut Window, cx| {
            this.choose(&terminal, window, cx);
        }))
    }
}
