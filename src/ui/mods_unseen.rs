//! Lines that mods give to agents, and what their owner sees of it (`mods-3`): when one is shown
//! first, when it waits, when it goes, and the list of what was done.
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{ClickEvent, Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*};
use tokio::sync::mpsc::unbounded_channel;
use weavr_app_model::unseen::{Deed, Deeds, Facts, LINES_AN_HOUR, Next, Word, next};
use weavr_app_model::watch::Mark;

use super::dialogs::buttons;
use super::mods::Mods;
use super::parts::{Kind, button, read, small, wrap};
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
    n: u64,
    pub of: String,
    run: u64,
    call: u32,
    pub terminal: String,
    pub line: String,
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
    /// The notice of each mod: since when it is there, how many lines it tells of, its number.
    told: HashMap<String, (Instant, usize, u64)>,
    /// When it was said that a mod wanted more than may go.
    enough: HashMap<String, Instant>,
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

    /// Whether this mod may write without its owner seeing it first.
    fn may_unseen(&self, id: &str) -> bool {
        self.kept(id).unasked && !self.decided.always_ask
    }

    /// Takes the list of what a mod did away.
    pub fn forget_deeds(&mut self, id: &str) {
        self.unseen.deeds.clear(id);
        if let Some(store) = &self.store {
            let _ = store.note(&self.unseen.deeds);
        }
    }
}

fn line(of: &str, terminal: &str, line: String, word: Word, since: Instant) -> Line {
    let (of, terminal) = (of.to_owned(), terminal.to_owned());
    Line { n: 0, of, run: 0, call: 0, terminal, line, since, word, live: None, looking: false, message: None }
}

/// Types the line and Enter.
async fn write(line: String, way: &Attachment, timer: &gpui::BackgroundExecutor) {
    let Attachment { screen, send, .. } = way;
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
        (run, call): (u64, u32),
        terminal: String,
        text: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match self.terminal(&terminal) {
            None => return Err("there is no such terminal".to_owned()),
            Some(t) if t.agent.is_none() => return Err("there is no agent in this terminal".to_owned()),
            _ => {}
        }
        if self.mods.lines.iter().filter(|line| line.of == id).count() >= AT_ONCE {
            return Err("too many lines wait already".to_owned());
        }
        let word = if self.mods.may_unseen(id) { Word::Unseen } else { Word::Shown };
        if word == Word::Unseen
            && self.mods.unseen.deeds.are_enough(now_ms())
            && facts::known(&self.look, &terminal).live.is_some_and(|live| live.is_empty())
        {
            self.mods.unseen.lines += 1;
            return Err(self.say_enough(id, cx));
        }
        let since = cx.background_executor().now();
        self.mods.put(Line { run, call, ..line(id, &terminal, text, word, since) });
        self.type_lines(cx);
        Ok(())
    }

    /// A teammate's message on its way to an agent: its owner pressed.
    pub fn put_message(&mut self, message: &str, terminal: &str, text: String, cx: &mut Context<Self>) {
        let since = cx.background_executor().now();
        let message = Some(message.to_owned());
        self.mods.put(Line { message, ..line("", terminal, text, Word::Yes(None), since) });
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
        self.mods.lines.iter().find(|line| line.word == Word::Shown && self.terminal(&line.terminal).is_some())
    }

    /// What the card about it has to be read for, and who sees the terminal.
    pub fn is_asked_about(&self) -> Option<String> {
        self.asked_line().map(|line| format!("{} {} {:?}", line.n, line.line, line.live))
    }

    /// The answer of the person to that one.
    fn answer_line(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(n) = self.asked_line().map(|line| line.n) else { return };
        let Some(at) = self.mods.lines.iter().position(|line| line.n == n) else { return };
        if yes {
            let line = &mut self.mods.lines[at];
            (line.word, line.since) = (Word::Yes(line.live.clone()), cx.background_executor().now());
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

    /// What is to become of a line, as far as the facts go. A teammate's message was given by the
    /// owner's own hand, and waits only for the agent.
    fn next_of(&self, line: &Line, facts: &Facts) -> Next {
        if line.message.is_some() { Next::Go } else { next(&line.word, self.mods.may_unseen(&line.of), facts) }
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
        for mut line in std::mem::take(&mut self.mods.lines) {
            let terminal = self.terminal(&line.terminal);
            let over = match terminal {
                None => Some("the terminal is gone"),
                Some(_) if now.saturating_duration_since(line.since) > WAITS => Some("the agent was not free in time"),
                _ => None,
            };
            if let Some(why) = over {
                self.tell_of_line(&line, Err(why), cx);
                continue;
            }
            let facts = facts::known(&self.look, &line.terminal);
            match self.next_of(&line, &facts) {
                Next::Show => (line.word, line.live) = (Word::Shown, facts.live),
                // One at a time: the agent works after the first.
                Next::Go if !busy.contains(&line.terminal) && self.is_free(&line.terminal, cx) => {
                    busy.insert(line.terminal.clone());
                    line.looking = true;
                    self.look_and_type(&line, cx);
                }
                _ => {}
            }
            self.mods.lines.push(line);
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
        let (n, terminal, is_message) = (line.n, line.terminal.clone(), line.message.is_some());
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
            let facts = if is_there && !is_message { facts::ask(&link, contract, &terminal).await } else { Facts::default() };
            // A view that could not be attached gives the same sign, but it has ended.
            is_there &= way.screen.end().is_none();
            if let Ok(Some(text)) = this.update(cx, |this, cx| this.on_facts(n, is_there, &facts, cx)) {
                write(text, &way, &timer).await;
                // A view of its own goes away with this.
                timer.timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
    }

    /// The text of the line if it goes now. It is noted before that.
    fn on_facts(&mut self, n: u64, is_there: bool, facts: &Facts, cx: &mut Context<Self>) -> Option<String> {
        let at = self.mods.lines.iter().position(|line| line.n == n)?;
        self.mods.lines[at].looking = false;
        // It is tried again with the next look.
        if !is_there {
            return None;
        }
        let (of, terminal) = (self.mods.lines[at].of.clone(), self.mods.lines[at].terminal.clone());
        let show = |this: &mut Shell, cx: &mut Context<Self>| {
            let line = &mut this.mods.lines[at];
            (line.word, line.live) = (Word::Shown, facts.live.clone());
            // What the window shows is behind.
            this.link.look_now();
            cx.notify();
            None
        };
        match self.next_of(&self.mods.lines[at], facts) {
            Next::Show => return show(self, cx),
            Next::Wait => return None,
            Next::Go if !self.is_free(&terminal, cx) => return None,
            Next::Go => {}
        }
        if self.mods.lines[at].message.is_some() {
            let line = self.mods.lines.remove(at);
            self.mods.unseen.went.insert(terminal, cx.background_executor().now());
            self.tell_of_line(&line, Ok(()), cx);
            return Some(line.line);
        }
        let (at_ms, seen) = (now_ms(), self.mods.lines[at].word != Word::Unseen);
        if !seen && self.mods.unseen.deeds.are_enough(at_ms) {
            let why = self.say_enough(&of, cx);
            let line = self.mods.lines.remove(at);
            self.tell_of_line(&line, Err(&why), cx);
            return None;
        }
        let (name, text) = (self.full_name(&terminal).unwrap_or_default(), self.mods.lines[at].line.clone());
        let before = self.mods.unseen.deeds.clone();
        self.mods.unseen.deeds.note(Deed { of: of.clone(), at_ms, terminal: terminal.clone(), name, text, seen });
        let is_noted = self.mods.store.as_ref().is_none_or(|store| store.note(&self.mods.unseen.deeds).is_ok());
        // Nothing goes unseen that its owner could not read about afterwards.
        if !is_noted && !seen {
            self.mods.unseen.deeds = before;
            return show(self, cx);
        }
        let line = self.mods.lines.remove(at);
        self.mods.unseen.went.insert(terminal.clone(), cx.background_executor().now());
        self.tell_of_line(&line, Ok(()), cx);
        if !seen {
            self.say_unseen(&of, &terminal, cx);
        }
        Some(line.line)
    }

    // ---- what its owner hears and reads ----

    /// Who wrote where, never what (WR-UI-09). Several within a minute are one notice.
    fn say_unseen(&mut self, id: &str, terminal: &str, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let told = self.mods.unseen.told.get(id).filter(|told| now.saturating_duration_since(told.0) < ONE_NOTICE).copied();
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
        let words = tf(cx, if many == 1 { "mods.wrote" } else { "mods.wrote_more" }, &about);
        let notice = self.say_noted(words, terminal.to_owned(), cx);
        self.mods.unseen.told.insert(id.to_owned(), (since, many, notice));
    }

    /// Says once an hour that this mod wants more than may go, and why in words for its author.
    fn say_enough(&mut self, id: &str, cx: &mut Context<Self>) -> String {
        let (now, count) = (cx.background_executor().now(), LINES_AN_HOUR.to_string());
        let told = self.mods.unseen.enough.get(id);
        if told.is_none_or(|at| now.saturating_duration_since(*at) >= HOUR) {
            self.mods.unseen.enough.insert(id.to_owned(), now);
            let words = tf(cx, "mods.enough", &[("name", &self.name_of_mod(id, cx)), ("count", &count)]);
            self.say(words, None, false, cx);
        }
        format!("no more than {count} lines an hour go without being seen first")
    }

    /// Who else sees the terminal of the line that is asked about, if somebody does or nobody can
    /// tell.
    fn seen_by(&self, line: &Line, cx: &gpui::App) -> Option<SharedString> {
        match line.live.as_deref() {
            Some([]) => None,
            Some(logins) => Some(tf(cx, "mods.line_live", &[("names", &logins.join(", "))])),
            None => Some(t(cx, "mods.line_untold")),
        }
    }

    /// The whole question for a screen reader.
    pub fn words_of_line(&self, cx: &gpui::App) -> Option<String> {
        let line = self.asked_line()?;
        Some([Some(line.line.clone().into()), self.seen_by(line, cx)].into_iter().flatten().collect::<Vec<_>>().join(" "))
    }

    /// The line a mod wants to give to an agent, over the terminals, until the person decides.
    pub fn draw_line_card(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let asked = self.asked_line()?;
        let terminal = self.full_name(&asked.terminal).unwrap_or_default();
        let title = tf(cx, "mods.line_title", &[("name", &self.name_of_mod(&asked.of, cx)), ("terminal", &terminal)]);
        let answer = |yes: bool| {
            cx.listener(move |this: &mut Shell, _: &ClickEvent, _, cx| {
                if this.steady("line") {
                    this.answer_line(yes, cx);
                }
            })
        };
        let (no, yes) = (answer(false), answer(true));
        let no = button("line no", t(cx, "mods.line_no"), Kind::Plain, cx).on_click(no);
        let yes = button("line yes", t(cx, "mods.line_yes"), Kind::Main, cx).on_click(yes);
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
                .child(small(cx).mt(u(6.)).child(wrap(t(cx, "mods.line_what"))))
                .child(buttons().child(no).child(yes)),
        )
    }

    /// The switch over all mods.
    pub fn turn_unseen(&mut self, on: bool, cx: &mut Context<Self>) {
        self.mods.decided.always_ask = !on;
        self.keep_decisions(cx);
        self.type_lines(cx);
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
        let head = [day, Some(time_of_day(deed.at_ms)), Some(deed.name.clone()), Some(how)];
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
