//! The people of the team and their computers, and how each is known here (`conversation-10`, 3.2): a
//! part of the team's page in the settings. A service that encrypts nothing is not asked for it.
use gpui::{Context, Div, FontWeight, SharedString, Window, div, prelude::*};
use weavr_app_model::sealed::{Line, known_words, name, people, refused};
use weavr_app_model::talk::Person;
use weavr_client::{KnownBy, KnownComputer, KnownPerson, LineCase, Request, Response};

use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, icon, small, wrap};
use super::sealed_view::{Back, it_is, or_unknown};
use super::settings_view::note;
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};

/// The least width for a computer beside its buttons; in a small window they go below it.
const WORDS: f32 = 190.;

impl Shell {
    /// Asks how the computers are known while somebody looks at the page.
    pub fn load_computers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.locks() || !matches!(self.overlay, Some(Overlay::Settings(Page::Team))) {
            return;
        }
        let team = self.desk.team().map(|team| team.id.clone());
        self.ask_as_now(Request::Computers { team: None }, window, cx, move |this, reply, window, cx| {
            // One that does not know them has no list, and nothing is wrong with the page. Where it says
            // why, that stands in place of the list.
            let why = reply.as_ref().err().and_then(|code| refused(code)).map(|key| t(cx, key));
            if why.is_some() {
                this.desk.computers.clear();
            }
            this.desk.no_computers = why;
            let Ok(Response::Computers { people: own }) = reply else { return };
            let Some(team) = team else {
                this.desk.computers = people(own, Vec::new());
                return;
            };
            this.ask_as_now(Request::Computers { team: Some(team) }, window, cx, move |this, reply, _, _| {
                if let Ok(Response::Computers { people: team }) = reply {
                    this.desk.computers = people(own, team);
                }
            });
        });
    }

    /// What is known of the person's own computers, for the question before one is taken out.
    pub fn know_own_computers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locks() {
            self.ask_as_now(Request::Computers { team: None }, window, cx, |this, reply, _, _| {
                if let Ok(Response::Computers { people: own }) = reply {
                    let others = std::mem::take(&mut this.desk.computers);
                    this.desk.computers = people(own, others);
                }
            });
        }
    }

    pub fn known_computer(&self, device: &str) -> Option<&KnownComputer> {
        self.desk.computers.iter().flat_map(|person| &person.computers).find(|computer| computer.device == device)
    }

    pub fn draw_computers(&self, cx: &mut Context<Self>) -> Option<Div> {
        let all = &self.desk.computers;
        let why = self.desk.no_computers.clone();
        if all.is_empty() && why.is_none() || !self.locks() {
            return None;
        }
        let title = div().mt(u(18.)).mb(u(4.)).font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, "sealed.computers")));
        let out = div().child(title).child(note(why.unwrap_or_else(|| t(cx, "sealed.computers_what")), cx));
        Some(out.children(all.iter().map(|person| self.draw_person(person, cx)).collect::<Vec<_>>()))
    }

    fn draw_person(&self, person: &KnownPerson, cx: &mut Context<Self>) -> Div {
        let is_me = self.me().is_some_and(|(me, _)| me == person.account);
        let name = if is_me { tf(cx, "sealed.you", &[("who", &person.login)]) } else { format!("@{}", person.login).into() };
        // Keys are what two computers compare.
        let has_key = person.computers.iter().any(|computer| computer.has_key);
        let compare = (!is_me && has_key).then(|| {
            let with = Person { account: person.account.clone(), login: person.login.clone() };
            let compare = button(format!("compare with {}", person.account), t(cx, "sealed.compare"), Kind::Plain, cx);
            let compare = compare.h(u(26.)).aria_label(tf(cx, "sealed.compare_with", &[("who", &person.login)]));
            compare.on_click(cx.listener(move |this, _, window, cx| {
                this.open_compare(with.clone(), Back::Settings, window, cx);
            }))
        });
        let head = div().mt(u(10.)).min_h(u(28.)).flex().flex_wrap().items_center().gap(u(10.));
        let head = head.child(cut(name).flex_1().min_w(u(120.)).font_weight(FontWeight::SEMIBOLD)).children(compare);
        let none = person.computers.is_empty().then(|| {
            let key = if is_me { "sealed.no_computers" } else { "sealed.no_computer" };
            small(cx).child(wrap(t(cx, key)))
        });
        let computers = person.computers.iter().map(|one| self.draw_computer(one, person, is_me, cx)).collect::<Vec<_>>();
        div().child(head).children(none).children(computers)
    }

    /// The words of the line in the room, or the same if the service sent none.
    fn why_ask(&self, computer: &KnownComputer, person: &KnownPerson, cx: &gpui::App) -> Vec<SharedString> {
        let is_its = |line: &&Line| line.is_theirs() && line.device.as_ref() == Some(&computer.device);
        let line = self.talks.lines.iter().find(is_its).cloned().unwrap_or_else(|| Line {
            case: LineCase::NewComputerAlone,
            at_ms: 0,
            room: None,
            account: Some(person.account.clone()),
            who: name(&person.login),
            device: Some(computer.device.clone()),
            computer: match &computer.before {
                Some(before) => format!("{} ({})", name(before), name(&computer.name)),
                None => name(&computer.name),
            },
            other: String::new(),
        });
        self.above_words(&line, cx)
    }

    fn draw_computer(&self, computer: &KnownComputer, person: &KnownPerson, is_me: bool, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let waits = computer.known == KnownBy::NotConfirmed;
        let known = t(cx, known_words(computer.known));
        let key = (!computer.has_key && computer.known != KnownBy::Gone).then(|| t(cx, "sealed.without_key"));
        let how: SharedString = key.map_or(known.clone(), |key| format!("{known} · {key}").into());
        let how = small(cx).when(waits, |d| d.text_color(c(t_.warning))).child(wrap(how));
        // Of two names neither is cut away.
        let called = computer_words(computer, cx);
        let called = if computer.before.is_some() { wrap(called) } else { cut(called) };
        let words = div().flex_1().min_w(u(WORDS)).child(called).child(how);
        let mut buttons = div().flex().flex_wrap().gap(u(8.));
        if is_me && waits {
            buttons = buttons.children(self.own_buttons(&computer.device, &computer.name, Back::Settings, cx));
        } else if is_me && computer.known != KnownBy::Gone {
            // One that its person does not have any more is taken out here.
            let out = self.log_out_button(&computer.device, &computer.name, Back::Settings, Some("team"), cx);
            buttons = buttons.child(out.h(u(26.)));
        } else if computer.by_press {
            let device = computer.device.clone();
            let yes = it_is(format!("it is, in the list {device}"), &person.login, cx).h(u(26.));
            buttons = buttons.child(yes.on_click(cx.listener(move |this, _, window, cx| {
                this.confirm_computer("team", &device, window, cx);
            })));
        }
        // What has to be known before that press stands here, too.
        let why = computer.by_press.then(|| {
            let words = self.why_ask(computer, person, cx);
            small(cx).mt(u(2.)).text_color(c(t_.text)).children(words.into_iter().map(wrap))
        });
        let words = words.children(why);
        let row = div().py(u(5.)).flex().flex_wrap().items_center().gap(u(10.)).border_b_1().border_color(c(t_.line));
        row.child(icon("terminal", 14., c(t_.muted))).child(words).child(buttons)
    }
}

/// A computer by the name that the server has now, and beside it the first one if that was another.
pub fn computer_words(computer: &KnownComputer, cx: &gpui::App) -> SharedString {
    let name = or_unknown(&computer.name, cx);
    match &computer.before {
        Some(before) => tf(cx, "sealed.before", &[("name", &name), ("before", before)]),
        None => name,
    }
}
