//! Teammates' questions: the card over the terminals and the panel. Nothing here takes the
//! keyboard by itself, and yes is said only where everything is shown (WR-UI-03).
use gpui::{ClickEvent, Context, Div, FontWeight, SharedString, Window, div, prelude::*};
use weavr_app_model::questions::{Question, State};
use weavr_app_model::time::from_iso;
use weavr_client::{QuestionWait, QuestionWay, Request};

use super::asked_view::{self, part};
use super::column::ago;
use super::overlay::{Overlay, QuestionsPanel};
use super::parts::{Kind, button, cut, icon, line, small, telling_with, wrap};
use super::shell::{Shell, now_ms};
use super::style::{c, t, tf, theme, u};

/// Longer questions are read in the panel before they are answered.
const CARD_LETTERS: usize = 240;
const CARD_LINES: usize = 5;
/// So much of a question is in the list at most; the row cuts what does not fit.
const FIRST_LETTERS: usize = 200;

impl Shell {
    pub fn questions_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mine = self.asked.iter().map(|a| &a.id);
        let ids: Vec<String> = self.questions.iter().map(|q| &q.id).chain(mine).cloned().collect();
        let Some(Overlay::Questions(panel)) = &mut self.overlay else { return false };
        let at = ids.iter().position(|id| Some(id) == panel.chosen.as_ref());
        let next = match (key, at) {
            ("up", Some(at)) => at.saturating_sub(1),
            ("down", Some(at)) => (at + 1).min(ids.len() - 1),
            ("up" | "down", None) => 0,
            _ => return false,
        };
        *panel = QuestionsPanel { chosen: ids.get(next).cloned() };
        window.focus(&self.panel.clone(), cx);
        self.read_answer(window, cx);
        cx.notify();
        true
    }

    /// Leaves a question for later; it stays in the panel.
    fn put_aside(&mut self, id: &str, updated: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.later.insert(id.to_owned(), updated);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        cx.notify();
    }

    /// Says yes or no, unless the question has just appeared in this `place`, or has just changed.
    fn decide(&mut self, place: &str, seen: &Question, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.questions.iter().any(|q| q == seen);
        // The next list may still have it as it was.
        if !self.steady(place) || !same || self.decided.as_ref() == Some(seen) {
            return;
        }
        self.decided = Some(seen.clone());
        self.try_ask(request, window, cx, |this, reply, _, cx| {
            if let Err(code) = reply {
                this.decided = None;
                this.say_refusal(&code, cx);
            }
        });
    }

    /// Opens the field for an answer of the owner's own.
    pub fn write_answer(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.written.get(id).cloned().unwrap_or_else(|| self.answer_field("", cx));
        self.open_questions(Some(id.to_owned()), window, cx);
        self.written.insert(id.to_owned(), field.clone());
        window.focus(&field.read(cx).focus.clone(), cx);
    }

    /// Who, from which computer, for which terminal, may do what, until when.
    fn facts(&self, q: &Question, cx: &gpui::App) -> [(SharedString, SharedString); 5] {
        let project = self.terminal(&q.terminal_id).map(|x| self.project_of(x));
        let known = |s: &str| if s.trim().is_empty() { t(cx, "questions.unknown") } else { SharedString::from(s.to_owned()) };
        let terminal = match &project {
            Some(project) => tf(cx, "questions.in", &[("terminal", &q.terminal), ("project", project)]),
            None => known(&q.terminal),
        };
        let ends = match self.question_ends(q) {
            0 => t(cx, "questions.unknown"),
            ends => time_left(ends - now_ms(), cx),
        };
        let facts = [
            ("questions.from", if q.from.trim().is_empty() { known("") } else { format!("@{}", q.from).into() }),
            ("questions.device", known(&q.device)),
            ("questions.for", terminal),
            ("questions.may", t(cx, "questions.ask_agent")),
            ("questions.ends", ends),
        ];
        facts.map(|(key, value)| (t(cx, key), value))
    }

    /// A question ends at its own time or with the share it came by; 0 if that is not known.
    fn question_ends(&self, q: &Question) -> i64 {
        let share = self.shares.all().iter().find(|g| g.id == q.grant_id && !g.unlimited);
        match share.and_then(|g| g.expires_at.as_deref()).and_then(from_iso) {
            Some(end) if q.expires_ms > 0 => end.min(q.expires_ms),
            _ => q.expires_ms,
        }
    }

    /// The same for a screen reader.
    pub fn facts_said(&self, q: &Question, cx: &gpui::App) -> String {
        self.facts(q, cx).map(|(name, value)| format!("{name}: {value}")).join(". ")
    }

    fn draw_facts(&self, q: &Question, cx: &Context<Self>) -> Div {
        let t_ = theme(cx);
        let mut facts = small(cx).text_color(c(t_.text));
        for (name, value) in self.facts(q, cx) {
            let name = div().w(u(84.)).flex_none().text_color(c(t_.muted)).child(wrap(name));
            facts = facts.child(div().flex().line_height(u(19.)).child(name).child(cut(value).flex_1()));
        }
        facts
    }

    pub fn draw_text(&self, text: SharedString, cx: &Context<Self>) -> Div {
        div().my(u(12.)).pl(u(12.)).border_l_2().border_color(c(theme(cx).border)).line_height(u(20.)).child(wrap(text))
    }

    /// Small, at the top right, never with the keyboard. As in the panel, what helps the asker is at the right, in colour.
    pub fn draw_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t_ = theme(cx);
        let q = self.waiting_question()?.clone();
        let waiting = self.questions.iter().filter(|q| q.needs_owner()).count();
        let title = title_of(&q, cx);
        let short = q.text.chars().count() <= CARD_LETTERS && q.text.lines().count() <= CARD_LINES;
        let can_accept = short && q.can_be_accepted();
        let reads = !can_accept && (q.can_be_accepted() || !q.can_be_written());
        let text = if short { q.text.clone() } else { q.text.chars().take(CARD_LETTERS).collect::<String>() + "…" };
        let (later, no, yes, read, write) = (q.clone(), q.clone(), q.clone(), q.id.clone(), q.id.clone());

        let mut buttons = div().mt(u(13.)).flex().flex_wrap().gap(u(8.)).child(
            card_button("card-later", "questions.later", Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.put_aside(&later.id, later.updated_ms, window, cx))),
        );
        if q.state == State::Asked {
            buttons = buttons.child(card_button("card-decline", "questions.decline", Kind::Plain, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.decide("card", &no, Request::InboxDecline { request_id: no.id.clone() }, window, cx);
                },
            )));
        }
        buttons = buttons.child(div().flex_1());
        if q.can_be_written() {
            buttons = buttons.child(
                card_button("card-write", "questions.write", if reads || can_accept { Kind::Plain } else { Kind::Main }, cx)
                    .on_click(cx.listener(move |this, _, window, cx| this.write_answer(&write, window, cx))),
            );
        }
        if can_accept {
            buttons = buttons.child(card_button("card-accept", "questions.accept", Kind::Main, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.decide("card", &yes, Request::InboxAccept { request_id: yes.id.clone() }, window, cx);
                },
            )));
        } else if reads {
            buttons = buttons.child(
                card_button("card-read", "questions.read", Kind::Main, cx)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_questions(Some(read.clone()), window, cx))),
            );
        }

        let head = div().flex().items_center().gap(u(8.)).mb(u(10.)).child(icon("question", 16., c(t_.warning)));
        let head = head.child(cut(title).flex_1().font_weight(FontWeight::SEMIBOLD));
        let more =
            (waiting > 1).then(|| small(cx).flex_none().child(wrap(tf(cx, "questions.of", &[("n", &waiting.to_string())]))));
        let card = div().w(u(400.)).max_w_full().px(u(16.)).py(u(14.)).child(head.children(more)).child(self.draw_facts(&q, cx));
        let consequence = (can_accept || q.can_be_written() && !q.can_be_accepted()).then(|| small(cx).child(wrap(way(&q, cx))));
        Some(card.child(self.draw_text(text.into(), cx)).children(consequence).child(buttons))
    }

    pub fn draw_questions(&self, panel: &QuestionsPanel, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let mut list = div().id("questions-list").max_h(u(236.)).overflow_y_scroll().flex_none();
        // Two parts, and only then two headings.
        let both = !self.questions.is_empty() && !self.asked.is_empty();
        list = list.children(both.then(|| part("asked.to_you", cx)));
        let mut rows = Vec::new();
        for q in &self.questions {
            let colour = if q.needs_owner() { t_.warning } else { t_.muted };
            rows.push((
                &q.id,
                "question",
                colour,
                format!("@{} · {}", q.from, q.terminal),
                state(q, cx),
                false,
                q.updated_ms,
                &q.text,
            ));
        }
        for a in &self.asked {
            let new = self.unread.contains(&a.id);
            let colour = if new { t_.accent } else { t_.muted };
            let who = format!("@{} · {}", a.owner, self.name_of_asked(a));
            rows.push((&a.id, "right", colour, who, asked_view::state(a, new, cx), new, a.updated_ms, &a.text));
        }
        for (i, (id, picture, colour, who, word, new, when, text)) in rows.into_iter().enumerate() {
            list = list.children((both && i == self.questions.len()).then(|| part("asked.by_you", cx)));
            let id = id.clone();
            // What it is about tells two from the same person apart.
            let first: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(FIRST_LETTERS).collect();
            let since = if when > 0 { format!(" · {}", ago(when, now_ms(), cx)) } else { String::new() };
            let word = format!("{word}{since}");
            let head = div().flex().items_center().gap(u(10.));
            let head = head.child(cut(who.clone()).flex_1().when(new, |d| d.font_weight(FontWeight::SEMIBOLD)));
            let head = head.child(small(cx).flex_none().child(wrap(word.clone())));
            list = list.child(
                super::palette::row(id.clone(), Some(&id) == panel.chosen.as_ref(), cx)
                    .aria_label(format!("{who} {word} {first}"))
                    .h(u(44.))
                    .child(icon(picture, 14., c(colour)))
                    .child(div().flex_1().min_w_0().child(head).child(small(cx).child(cut(first))))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_questions(Some(id.clone()), window, cx))),
            );
        }
        let out = div().size_full().px(u(20.)).py(u(16.)).flex().flex_col().child(self.draw_title(t(cx, "questions.title"), cx));
        if let Some(asked) = self.asked.iter().find(|a| Some(&a.id) == panel.chosen.as_ref()) {
            return out.child(list).child(line(cx).my(u(12.))).child(self.draw_asked(asked, cx));
        }
        match self.questions.iter().find(|q| Some(&q.id) == panel.chosen.as_ref()) {
            Some(q) => out.child(list).child(line(cx).my(u(12.))).child(self.draw_question(q, cx)),
            None => {
                let none = wrap(t(cx, "questions.none")).flex_1().line_height(u(19.)).text_color(c(t_.muted));
                out.child(list).child(none).child(div().flex().child(div().flex_1()).child(self.draw_cancel(cx)))
            }
        }
    }

    fn draw_question(&self, q: &Question, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let (later, no, yes) = (q.clone(), q.clone(), q.clone());
        let is_draft = matches!(q.state, State::Draft(_));
        let answer = match &q.state {
            State::Draft(text) | State::Sent(text) if !text.is_empty() => Some(text.clone()),
            _ => None,
        };
        let below = match &q.state {
            State::Asked | State::Answering(_) if q.can_be_written() && self.written.contains_key(&q.id) => {
                Some(t(cx, "questions.cannot_take_back"))
            }
            State::Asked => Some(way(q, cx)),
            State::Draft(_) => Some(t(cx, "questions.cannot_take_back")),
            State::Answering(_) if q.queued => Some(t(cx, waits(q.waits))),
            State::Ended(_, why) => why.clone().map(SharedString::from),
            _ => None,
        };
        // What changes by itself, the time that is left, is not said again and again.
        let words = [Some(title_of(q, cx)), Some(q.text.clone().into()), answer.clone().map(Into::into), below.clone()];
        let words = words.into_iter().flatten().collect::<Vec<SharedString>>().join(" ");
        let mut content = telling_with(div().id("question"), words, self.facts_said(q, cx))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(self.draw_facts(q, cx))
            .child(self.draw_text(q.text.clone().into(), cx));
        if let Some(answer) = answer {
            content = content
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(wrap(t(cx, if q.by_owner { "questions.your_answer" } else { "questions.answer" }))),
                )
                .child(self.draw_text(answer.into(), cx));
        }
        let field = self.written.get(&q.id).filter(|_| q.can_be_written());
        if let Some(field) = field {
            let t_ = theme(cx);
            let frame = div().h(u(34.)).px(u(10.)).flex().items_center().bg(c(t_.screen)).border_1().rounded(u(5.));
            content = content
                .child(div().font_weight(FontWeight::SEMIBOLD).mb(u(6.)).child(wrap(t(cx, "questions.your_answer"))))
                .child(frame.mb(u(10.)).border_color(c(t_.accent)).child(field.clone()));
            // The field shows one line of it; this is all that goes out.
            let whole = field.read(cx).text().trim().to_owned();
            content = content.children((!whole.is_empty()).then(|| self.draw_text(whole.into(), cx)));
        }
        content = content.children(below.map(|text| wrap(text).line_height(u(18.)).text_color(c(t_.muted))));

        // The keyboard starts on the button that changes nothing.
        let leave = t(cx, if q.needs_owner() { "questions.later" } else { "button.close" });
        let leave = button("later", leave, Kind::Plain, cx).track_focus(&self.panel).on_click(cx.listener(
            move |this, ev: &ClickEvent, window, cx| {
                // Enter may have been meant for the button that had the keyboard before.
                if !matches!(ev, ClickEvent::Keyboard(_)) || this.steady("questions") {
                    this.put_aside(&later.id, later.updated_ms, window, cx);
                }
            },
        ));
        let mut buttons = div().mt(u(14.)).flex().flex_wrap().gap(u(8.)).child(leave);
        if q.needs_owner() || q.is_open() {
            let key = if is_draft { "questions.discard" } else { "questions.decline" };
            buttons =
                buttons.child(button("no", t(cx, key), Kind::Plain, cx).on_click(cx.listener(move |this, _, window, cx| {
                    let request_id = no.id.clone();
                    let request =
                        if is_draft { Request::InboxDiscard { request_id } } else { Request::InboxDecline { request_id } };
                    this.decide("questions", &no, request, window, cx);
                })));
        }
        buttons = buttons.child(div().flex_1());
        let accepts = q.can_be_accepted() && field.is_none();
        if q.can_be_written() && field.is_none() {
            let id = q.id.clone();
            let kind = if accepts { Kind::Plain } else { Kind::Main };
            buttons = buttons.child(
                button("write", t(cx, "questions.write"), kind, cx)
                    .on_click(cx.listener(move |this, _, window, cx| this.write_answer(&id, window, cx))),
            );
        }
        if accepts {
            buttons = buttons.child(button("yes", t(cx, "questions.accept"), Kind::Main, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.decide("questions", &yes, Request::InboxAccept { request_id: yes.id.clone() }, window, cx);
                },
            )));
        }
        // What lets text leave this computer has a line of its own: no other button is ever there.
        let own = field.cloned();
        let seen = q.clone();
        let send = (is_draft || own.is_some()).then(|| {
            let send =
                button("send", t(cx, "questions.send"), Kind::Main, cx).on_click(cx.listener(move |this, _, window, cx| {
                    let text = own.as_ref().map(|field| field.read(cx).text().trim().to_owned());
                    if text.as_ref().is_none_or(|text| !text.is_empty()) {
                        let request = Request::InboxRelease { request_id: seen.id.clone(), text };
                        this.decide("questions", &seen, request, window, cx);
                    }
                }));
            div().flex_none().mt(u(14.)).flex().justify_end().child(send)
        });
        div().flex_1().min_h_0().flex().flex_col().child(content).children(send).child(buttons)
    }
}

fn card_button(id: &'static str, key: &str, kind: Kind, cx: &gpui::App) -> gpui::Stateful<Div> {
    button(id, t(cx, key), kind, cx)
}

pub fn title_of(q: &Question, cx: &gpui::App) -> SharedString {
    let title = if q.state == State::Asked { "questions.question_from" } else { "questions.answer_for" };
    tf(cx, title, &[("who", &q.from)])
}

/// What the agent does not have the question for yet.
fn waits(what: Option<QuestionWait>) -> &'static str {
    match what {
        Some(QuestionWait::Busy) => "questions.waits_busy",
        Some(QuestionWait::NeedsOwner) => "questions.waits_needs_owner",
        Some(QuestionWait::Typing) => "questions.waits_typing",
        Some(QuestionWait::OtherQuestion) => "questions.waits_other_question",
        Some(QuestionWait::Unseen) => "questions.waits_unseen",
        Some(QuestionWait::Unverified) => "questions.waits_unverified",
        Some(QuestionWait::Unknown) | None => "questions.queued",
    }
}

/// What a yes will do.
fn way(q: &Question, cx: &gpui::App) -> SharedString {
    let key = match q.way {
        Some(QuestionWay::Live) if q.approve_answer => "questions.way_read",
        Some(QuestionWay::Live) => "questions.way_live",
        Some(QuestionWay::Yourself) => "questions.way_yourself",
        Some(QuestionWay::None) | None => "questions.way_none",
    };
    tf(cx, key, &[("terminal", &q.terminal), ("who", &q.from)])
}

fn state(q: &Question, cx: &gpui::App) -> SharedString {
    let key = match &q.state {
        State::Asked => "questions.asked",
        State::Answering(_) if q.waits.is_some() => "questions.waits",
        State::Answering(_) => "questions.answering",
        State::Draft(_) => "questions.draft",
        State::Sent(_) => "questions.sent",
        State::Ended(how, _) => match how.as_str() {
            "declined" => "questions.declined",
            "discarded" => "questions.discarded",
            "expired" => "questions.expired",
            "cancelled" => "questions.cancelled",
            "revoked" => "questions.revoked",
            _ => "questions.failed",
        },
    };
    t(cx, key)
}

/// How long there still is for an answer.
fn time_left(ms: i64, cx: &gpui::App) -> SharedString {
    match ms.max(0) / 60_000 {
        0 => t(cx, "questions.left_soon"),
        minutes @ 1..60 => tf(cx, "questions.left_minutes", &[("n", &minutes.to_string())]),
        minutes => tf(cx, "questions.left_hours", &[("n", &(minutes / 60).to_string())]),
    }
}

/// How long something still lasts.
pub fn left(ms: i64, cx: &gpui::App) -> SharedString {
    let minutes = ms.max(0) / 60_000;
    match minutes {
        0 => t(cx, "questions.soon"),
        1..120 => tf(cx, "questions.in_minutes", &[("n", &minutes.to_string())]),
        120..2880 => tf(cx, "questions.in_hours", &[("n", &(minutes / 60).to_string())]),
        _ => tf(cx, "questions.in_days", &[("n", &(minutes / 1440).to_string())]),
    }
}
