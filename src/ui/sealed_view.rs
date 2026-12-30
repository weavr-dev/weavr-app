//! What a room says about computers and about messages that are encrypted between them
//! (`conversation-10`, section 5), and the windows in which two computers are compared by a code. What
//! holds is the service's word; here are the words for people and the buttons.
//!
//! Nothing here can be shut by hand, so that nobody learns to click it away: a line goes when it does
//! not hold any more. Whoever trusts a computer presses for it, never with an Enter that was meant for
//! something else.
use std::time::Instant;

use gpui::{Context, Div, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::sealed::{self, Line, NAMED};
use weavr_app_model::talk::Person;
use weavr_client::{KnownComputer, LineCase, PairCode, Request, Response};

use super::computers_view::computer_words;
use super::dialogs::{body, buttons};
use super::keyboard::Offer;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, icon, read, said, small, telling, wrap};
use super::shell::{FAILURE_SHOWN, Shell, now_ms, refusal};
use super::stops::Stops;
use super::style::{c, mono_font, t, tf, theme, u};
use super::talk_view::date_words;

/// So much of a name fits on a button in the narrowest panel; the whole one is in the line above it.
const ON_A_BUTTON: usize = 18;

/// From where a window about a computer was opened, and where it leads back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    Messages,
    Settings,
}

/// The line that stands above a room now, and the gravest one when its owner went on to it: a graver
/// one that comes later stands there at once.
#[derive(Debug, Clone)]
pub struct Chosen {
    gravest: Line,
    line: Line,
}

/// Two computers are compared: one shows a code, the other one's person types it.
pub struct CodeWindow {
    /// The teammate; `None`: this person, at another computer of theirs.
    pub with: Option<Person>,
    pub shown: Option<ShownCode>,
    wrong: Option<SharedString>,
    pub back: Back,
}

/// It is only here and in the service: neither in a message nor in the clipboard.
pub struct ShownCode {
    code: PairCode,
    minutes: u32,
    /// Until when it works, by the app's clock.
    ends: Instant,
    since_ms: i64,
}

/// A name that nobody told is said to be missing.
pub(super) fn or_unknown(name: &str, cx: &gpui::App) -> SharedString {
    if name.is_empty() { t(cx, "questions.unknown") } else { name.to_owned().into() }
}

fn short(name: &str) -> String {
    match name.char_indices().nth(ON_A_BUTTON) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_owned(),
    }
}

pub fn line_words(line: &Line, cx: &gpui::App) -> SharedString {
    let names = [&line.who, &line.computer, &line.other].map(|name| or_unknown(name, cx));
    tf(cx, line.words(), &[("who", &names[0]), ("computer", &names[1]), ("other", &names[2])])
}

/// The sign of a row that leads to a line above a room; `place` is for the tests.
pub fn asks_sign(place: &str, size: f32, cx: &gpui::App) -> Div {
    div().debug_selector(|| format!("asks in {place}")).flex_none().child(icon("sign-waiting", size, c(theme(cx).warning)))
}

/// "It is elif", with the whole name for whoever hears the screen.
pub fn it_is(id: impl Into<gpui::ElementId>, who: &str, cx: &gpui::App) -> Stateful<Div> {
    let who = or_unknown(who, cx);
    // Never the main one: it trusts somebody.
    button(id, tf(cx, "sealed.it_is", &[("who", &short(&who))]), Kind::Plain, cx).aria_label(tf(
        cx,
        "sealed.it_is",
        &[("who", &who)],
    ))
}

impl Shell {
    /// Whether the service that runs encrypts messages at all. One that does not is asked nothing.
    pub fn locks(&self) -> bool {
        self.logged_in() && self.look.talk.as_ref().is_some_and(|talk| talk.lines.is_some())
    }

    // ---- above a room ----

    /// The one line that stands above the open room, its place among all of them, and how many.
    pub fn line_above(&self) -> Option<(&Line, usize, usize)> {
        let all = sealed::above(&self.talks.lines, self.talks.panel.room.as_deref());
        let first = *all.first()?;
        let chosen = self.talks.line.as_ref().filter(|chosen| chosen.gravest == *first);
        let at = chosen.and_then(|chosen| all.iter().position(|line| **line == chosen.line)).unwrap_or(0);
        Some((all[at], at, all.len()))
    }

    fn next_line(&mut self, cx: &mut Context<Self>) {
        let all = sealed::above(&self.talks.lines, self.talks.panel.room.as_deref());
        let Some((_, at, count)) = self.line_above() else { return };
        let chosen = Chosen { gravest: all[0].clone(), line: all[(at + 1) % count].clone() };
        self.talks.line = Some(chosen);
        cx.notify();
    }

    /// What it says, with what has to be known before its press.
    pub fn above_words(&self, line: &Line, cx: &gpui::App) -> Vec<SharedString> {
        let missing = sealed::not_named_any_more(&self.talks.lines, line);
        std::iter::once(line).chain(missing).map(|line| line_words(line, cx)).collect()
    }

    /// For `steady`: the line, and what gives its buttons their place.
    pub fn line_shown(&self) -> Option<String> {
        let panel = self.open_panel().filter(|panel| panel.commands.is_none())?;
        let (line, at, count) = self.line_above()?;
        let missing = sealed::not_named_any_more(&self.talks.lines, line);
        let rooms = self.rooms().len();
        Some(format!("{} {:?} {rooms} {line:?} {at} {count} {missing:?}", self.opened, panel.room))
    }

    pub fn draw_line_above(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let (line, at, count) = self.line_above()?;
        let words = self.above_words(line, cx);
        let mut row = div().mt(u(8.)).flex().flex_wrap().gap(u(8.));
        let mut has_buttons = false;
        for button in self.line_buttons(line, cx) {
            row = row.child(button);
            has_buttons = true;
        }
        if count > 1 {
            let label = tf(cx, "sealed.next", &[("n", &(at + 1).to_string()), ("all", &count.to_string())]);
            let next = button("line-next", label, Kind::Plain, cx);
            row = row.child(next.on_click(cx.listener(|this, _, _, cx| this.next_line(cx))));
            has_buttons = true;
        }
        let sign = div().pt(u(1.)).child(icon("sign-waiting", 14., c(t_.warning)));
        let said = words.join(" ");
        let words = words.into_iter().map(|words| wrap(words).line_height(u(18.)));
        let inside = div().flex_1().min_w_0().flex().flex_col().gap(u(4.)).children(words).children(has_buttons.then_some(row));
        let line = div().id("line above").debug_selector(|| "line above".into()).relative().flex_none().mb(u(10.));
        let line = line.p(u(10.)).bg(c(t_.screen)).rounded(u(5.)).flex().gap(u(8.)).child(sign).child(inside);
        Some(telling(line, said))
    }

    fn line_buttons(&self, line: &Line, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let mut out = Vec::new();
        let id = |what: &str| SharedString::from(format!("{what} {}", line.device.as_deref().unwrap_or_default()));
        let account = line.account.clone();
        match line.case {
            _ if line.is_theirs() => {
                if let Some(device) = line.device.clone() {
                    let yes = it_is(id("it is"), &line.who, cx);
                    out.push(yes.on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_computer("line above", &device, window, cx);
                    })));
                }
                if let Some(account) = account {
                    let with = Person { account, login: line.who.clone() };
                    let compare = button(id("compare"), t(cx, "sealed.compare"), Kind::Plain, cx);
                    out.push(compare.on_click(cx.listener(move |this, _, window, cx| {
                        this.open_compare(with.clone(), Back::Messages, window, cx);
                    })));
                }
            }
            LineCase::OwnNewComputer => {
                if let Some(device) = &line.device {
                    out = self.own_buttons(device, &line.computer, Back::Messages, cx);
                }
            }
            LineCase::OwnNotJoined => {
                let show = button("show-own-code", t(cx, "sealed.show_code"), Kind::Plain, cx);
                out.push(show.on_click(cx.listener(|this, _, window, cx| this.show_own_code(window, cx))));
                let list = button("to-the-computers", t(cx, "sealed.to_list"), Kind::Plain, cx);
                out.push(list.on_click(cx.listener(|this, _, window, cx| {
                    this.open_settings_page(Page::Team, window, cx);
                })));
            }
            LineCase::KeyLost => {
                let again = button("log-in-again", t(cx, "sealed.log_in"), Kind::Plain, cx);
                out.push(again.on_click(cx.listener(|this, _, window, cx| {
                    if this.steady("line above") {
                        this.log_in_again(window, cx);
                    }
                })));
            }
            _ => {}
        }
        out
    }

    /// For a computer that is new in one's own account.
    pub fn own_buttons(&self, device: &str, computer: &str, back: Back, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        // Above the room it answers a question.
        let (place, label) = match back {
            Back::Messages => ("line above", "sealed.type_its_code"),
            Back::Settings => ("team", "sealed.type_code"),
        };
        let of = |what: &str| SharedString::from(format!("{what} {device}"));
        let (id, name) = (device.to_owned(), computer.to_owned());
        let yes = button(of("type its code"), t(cx, label), Kind::Plain, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            this.open_type_code(None, Some((id.clone(), name.clone())), back, window, cx);
        }));
        vec![yes, self.log_out_button(device, computer, back, Some(place), cx)]
    }

    /// Asks before it does anything. `place`: whatever stood there before may have been meant.
    pub fn log_out_button(
        &self,
        device: &str,
        computer: &str,
        back: Back,
        place: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, name) = (device.to_owned(), computer.to_owned());
        let no = button(SharedString::from(format!("log it out {device}")), t(cx, "sealed.log_it_out"), Kind::Plain, cx);
        no.on_click(cx.listener(move |this, _, window, cx| {
            if place.is_none_or(|place| this.steady(place)) {
                this.ask_to_take_out(id.clone(), name.clone(), back, window, cx);
            }
        }))
    }

    /// "It is elif". `place`: where the button stands; it does nothing in the first moment after what is
    /// there came or changed.
    pub fn confirm_computer(&mut self, place: &str, device: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.steady(place) || self.talks.confirming.is_some() {
            return;
        }
        self.talks.confirming = Some(device.to_owned());
        self.ask_as_now(Request::ComputerConfirm { device: device.to_owned() }, window, cx, |this, reply, window, cx| {
            this.talks.confirming = None;
            if let Err(code) = reply {
                this.say_refusal(&code, cx);
            }
            this.load_computers(window, cx);
        });
    }

    // ---- among the messages and at the field ----

    pub fn draw_news(&self, line: &Line, cx: &mut Context<Self>) -> Div {
        let words = line_words(line, cx);
        let part = read(small(cx).flex_1().min_w_0(), words.clone()).child(wrap(words));
        // One of one's own computers that nobody confirmed: it needs a look, and nothing if it is right.
        let its = line.device.as_ref().filter(|_| line.case == LineCase::OwnFirstSeen);
        let out = its.map(|device| self.log_out_button(device, &line.computer, Back::Messages, None, cx).h(u(26.)));
        div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(u(10.))
            .px(u(8.))
            .py(u(6.))
            .child(part.min_w(u(150.)))
            .children(out)
    }

    /// Who is not covered by what is written there now, before it is sent.
    pub fn draw_at_field(&self, room: &str, cx: &gpui::App) -> Vec<Stateful<Div>> {
        let one = |(line, names): (&Line, Vec<&str>)| {
            let words = tf(cx, line.words(), &[("who", &many(&names, cx))]);
            let row = small(cx).mt(u(6.)).text_color(c(theme(cx).text));
            read(row, words.clone()).child(wrap(words))
        };
        sealed::at_field(&self.talks.lines, room).into_iter().map(one).collect()
    }

    // ---- comparing by a code ----

    pub fn open_compare(&mut self, with: Person, back: Back, window: &mut Window, cx: &mut Context<Self>) {
        let code = CodeWindow { with: Some(with), shown: None, wrong: None, back };
        self.open_overlay(Overlay::Code(code), window, cx);
    }

    /// This computer is the new one: another one of the same person takes its code.
    fn show_own_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = CodeWindow { with: None, shown: None, wrong: None, back: Back::Messages };
        self.open_overlay(Overlay::Code(code), window, cx);
        self.ask_for_code(window, cx);
    }

    /// Only by a press: a new code takes the place of the one before.
    fn ask_for_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Code(code)) = &mut self.overlay else { return };
        (code.shown, code.wrong) = (None, None);
        let account = code.with.as_ref().map(|with| with.account.clone());
        // The code can be taken as soon as the service knows it, so before its answer is here.
        let (opened, since_ms) = (self.opened, now_ms());
        self.ask_as_now(Request::CodeShow { account }, window, cx, move |this, reply, _, cx| {
            let now = this.shown.now();
            let (is_open, why) = (this.opened == opened, reply.as_ref().err().map(|code| code_refusal(code, cx)));
            let Some(Overlay::Code(window)) = this.overlay.as_mut().filter(|_| is_open) else { return };
            window.wrong = why;
            // It is the first thing to be seen, also in a low window that was scrolled to its button.
            cx.global::<Stops>().to_top();
            if let Ok(Response::CodeShown { code, expires_in_secs }) = reply {
                let lasts = std::time::Duration::from_secs(expires_in_secs.into());
                let minutes = expires_in_secs.div_ceil(60);
                window.shown = Some(ShownCode { code, minutes, ends: now + lasts, since_ms });
                // It says by itself that it is over.
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(lasts).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        });
        cx.notify();
    }

    /// What came of a code that is shown. That the other computer took it is only what the service says
    /// among its lines; that nobody asks for it any more can also mean that this computer was logged out.
    fn fate_of_code(&self, code: &CodeWindow, cx: &gpui::App) -> Option<SharedString> {
        let since = code.shown.as_ref()?.since_ms;
        let whose = code.with.as_ref().map(|with| with.account.as_str()).or(self.me().map(|(me, _)| me));
        let is_it = |line: &&Line| line.case == LineCase::Compared && line.at_ms >= since && line.account.as_deref() == whose;
        let line = self.talks.lines.iter().filter(is_it).max_by_key(|line| line.at_ms);
        let waits = || self.talks.lines.iter().any(|line| line.case == LineCase::OwnNotJoined);
        match (line, &code.with) {
            (Some(line), Some(_)) => Some(line_words(line, cx)),
            (Some(_), None) => Some(t(cx, "sealed.joined")),
            (None, None) if !waits() => Some(t(cx, "sealed.code_unwanted")),
            _ => None,
        }
    }

    pub fn code_words(&self, code: &CodeWindow, cx: &gpui::App) -> (SharedString, SharedString) {
        match &code.with {
            Some(with) => {
                let who = [("who", &*or_unknown(&with.login, cx))];
                (tf(cx, "sealed.compare_with", &who), tf(cx, "sealed.compare_what", &who))
            }
            None => (t(cx, "sealed.code_title"), SharedString::default()),
        }
    }

    pub fn draw_code_window(&self, code: &CodeWindow, cx: &mut Context<Self>) -> Div {
        let (title, what) = self.code_words(code, cx);
        let who = code.with.as_ref().map(|with| or_unknown(&with.login, cx)).unwrap_or_default();
        let text = |text: SharedString| wrap(text).mt(u(10.)).line_height(u(19.));
        let out = body(460.).child(self.draw_title(title, cx));
        let close = |key: &str, cx: &mut Context<Self>| {
            let close = button("cancel", t(cx, key), Kind::Plain, cx).track_focus(&self.panel);
            close.on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)))
        };
        let show = |key: &str, cx: &mut Context<Self>| {
            let show = button("show-code", t(cx, key), Kind::Plain, cx);
            show.on_click(cx.listener(|this, _, window, cx| this.ask_for_code(window, cx)))
        };
        // What became of it is said, also to whoever only hears the screen.
        let fate = |words: SharedString| said(div().id("code-fate"), words.clone()).child(text(words));
        if let Some(words) = self.fate_of_code(code, cx) {
            return out.child(fate(words)).child(buttons().child(close("button.close", cx)));
        }
        if let Some(wrong) = &code.wrong {
            let again = show("sealed.code_new", cx);
            return out.child(fate(wrong.clone())).child(buttons().child(again).child(close("button.close", cx)));
        }
        let Some(shown) = &code.shown else {
            let Some(with) = code.with.clone() else { return out.child(buttons().child(close("button.cancel", cx))) };
            let back = code.back;
            let here = button("type-code", t(cx, "sealed.type_here"), Kind::Plain, cx);
            let here = here.on_click(cx.listener(move |this, _, window, cx| {
                this.open_type_code(Some(with.clone()), None, back, window, cx);
            }));
            let choice = buttons().child(show("sealed.show_here", cx)).child(here).child(close("button.cancel", cx));
            return out.child(text(what)).child(choice);
        };
        // Its time is over, or wrong ones used it up. The service says so of the last code only, and one
        // that was used up before this one was shown is another.
        let used_up = |line: &Line| line.case == LineCase::CodeUsedUp && line.at_ms >= shown.since_ms;
        if self.shown.now() >= shown.ends || self.talks.lines.iter().any(used_up) {
            let again = show("sealed.code_new", cx);
            let over = fate(t(cx, "sealed.code_over"));
            return out.child(over).child(buttons().child(again).child(close("button.close", cx)));
        }
        let place = div().font(mono_font(true, false, cx)).text_size(u(26.)).line_height(u(36.));
        let place = read(place.child(wrap(shown.code.0.clone())), shown.code.0.clone().into());
        let key = if code.with.is_some() { "sealed.code_read" } else { "sealed.code_own" };
        out.child(div().mt(u(12.)).p(u(14.)).bg(c(theme(cx).screen)).rounded(u(5.)).child(place))
            .child(text(tf(cx, key, &[("who", &who), ("minutes", &shown.minutes.to_string())])))
            .child(buttons().child(close("button.close", cx)))
    }

    /// The code that was typed here was the one that the other computer shows.
    pub fn have_compared(
        &mut self,
        account: &str,
        login: &str,
        computer: &KnownComputer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_own = self.me().is_some_and(|(me, _)| me == account);
        let key = if is_own { "sealed.own_confirmed" } else { "sealed.compared" };
        let before = computer.before.as_deref().map(sealed::name).filter(|before| !before.is_empty());
        let computer = KnownComputer { name: sealed::name(&computer.name), before, ..computer.clone() };
        let (who, computer) = (sealed::name(login), computer_words(&computer, cx));
        let words = [("who", &*or_unknown(&who, cx)), ("computer", &*computer)];
        self.say(tf(cx, key, &words), None, false, cx);
        self.load_computers(window, cx);
    }

    /// Whether a press beside the window leaves it alone: the code is nowhere else.
    pub fn shows_a_code(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Code(code)) if code.shown.is_some())
    }

    /// To where such a window was opened from.
    pub fn go_back(&mut self, back: Back, window: &mut Window, cx: &mut Context<Self>) {
        match back {
            Back::Settings => self.open_settings_page(Page::Team, window, cx),
            Back::Messages => {
                self.show_messages(window, cx);
                self.go_to_field(window, cx);
            }
        }
    }

    // ---- a computer that is not one's own ----

    /// Asks before a computer leaves the account. What is known of it is looked up meanwhile.
    pub fn ask_to_take_out(&mut self, device: String, name: String, back: Back, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::TakeOut { device, name, back }, window, cx);
        self.know_own_computers(window, cx);
    }

    /// As the list has it, or as it was named where the question came from.
    fn computer_named(&self, device: &str, name: &str, cx: &gpui::App) -> SharedString {
        self.known_computer(device).map_or_else(|| or_unknown(name, cx), |computer| computer_words(computer, cx))
    }

    pub fn take_out_words(&self, device: &str, name: &str, cx: &gpui::App) -> (SharedString, SharedString) {
        let name = self.computer_named(device, name, cx);
        let since = self.known_computer(device).map(|computer| computer.since_ms).filter(|since| *since > 0);
        let title = match since {
            Some(since) => tf(cx, "sealed.out_known", &[("name", &name), ("day", &date_words(since, cx))]),
            None => tf(cx, "sealed.out_title", &[("computer", &name)]),
        };
        (title, t(cx, "sealed.out_what"))
    }

    pub fn draw_take_out(&self, device: &str, name: &str, back: Back, cx: &mut Context<Self>) -> Div {
        let (title, what) = self.take_out_words(device, name, cx);
        let (device, name) = (device.to_owned(), self.computer_named(device, name, cx).to_string());
        let yes = button("take-out-yes", t(cx, "sealed.log_it_out"), Kind::Danger, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("sure") {
                this.go_back(back, window, cx);
                this.take_out(&device, name.clone(), window, cx);
            }
        }));
        self.draw_sure(title, what, yes, cx)
    }

    fn take_out(&mut self, device: &str, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let id = device.to_owned();
        let request = Request::DeviceRemove { device: id.clone() };
        self.ask_as_now(request, window, cx, move |this, reply, window, cx| {
            match reply {
                Ok(_) => this.say(tf(cx, "sealed.out_done", &[("computer", &or_unknown(&name, cx))]), None, false, cx),
                Err(code) if code == "removed_here_only" => {
                    // Its line is gone with the press, so the way to try again stands here.
                    let words = tf(cx, "sealed.out_here_only", &[("computer", &or_unknown(&name, cx))]);
                    this.say_and_offer(words, Offer::TakeOut(id, name), FAILURE_SHOWN, cx);
                }
                Err(code) => this.say_refusal(&code, cx),
            }
            this.load_computers(window, cx);
        });
    }
}

/// Why no code can be shown or compared.
pub fn code_refusal(code: &str, cx: &gpui::App) -> SharedString {
    sealed::refused_code(code).map_or_else(|| refusal(code, cx), |key| t(cx, key))
}

/// The first few of them, and how many more.
fn many(names: &[&str], cx: &gpui::App) -> SharedString {
    if names.is_empty() {
        return t(cx, "talk.somebody");
    }
    let first = names[..names.len().min(NAMED)].join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => first.into(),
        n => tf(cx, "sealed.more_people", &[("names", &first), ("n", &n.to_string())]),
    }
}
