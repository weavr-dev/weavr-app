//! The panel for the team: rooms, messages, what can be done with one, and the team commands.
//! A message is somebody else's text: it is shown as plain text and does nothing by itself.
use std::ops::Range;

use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight, HighlightStyle, InteractiveText, MouseButton,
    MouseDownEvent, Role, SharedString, Stateful, StyledText, Window, deferred, div, prelude::*, px,
};
use weavr_app_model::conversation::{Day, Line, Mark, day, is_large, letter, lines, marks};
use weavr_app_model::numbers::{Number, numbers_in, shortened};
use weavr_app_model::sealed::{self, Waits};
use weavr_app_model::talk::{Message, Place, Room, Sign, TeamCommand};
use weavr_app_model::time::{DAY, date};
use weavr_client::{TalkSign, TalkState};

use super::overlay::{Overlay, Page};
use super::palette::row;
use super::parts::{Kind, button, cut, icon, icon_button, line, sign, small, telling, tip, tip_under, wrap};
use super::peek::Peeked;
use super::picked::with_picked;
use super::sealed_view::asks_sign;
use super::settings_view::switch;
use super::shell::{Shell, now_ms};
use super::stops::{Stops, stop_in, watch};
use super::style::{c, mono_font, t, tf, theme, u, ui_font};
use super::talk::{Carried, CommandForm, TELLS_NAMES, TeamPanel, no_file};
use super::writing::INSET;
use crate::clock::{local, time_of_day};

/// More of a room is not drawn: whoever looks for older ones asks their author.
const DRAWN: usize = 200;
/// Of so many numbers in a message the actions are offered.
const NUMBERS: usize = 3;
/// Between two things that are said of one message.
const BETWEEN: &str = " · ";
/// The circle at the left of what somebody writes.
pub const CIRCLE: f32 = 28.;
/// Above and below the words of one's own message, and how high one with a single line is.
const OWN_PAD: f32 = 5.;
const OWN_ROW: f32 = 19. + 2. * OWN_PAD + 2.;
/// So much of the width one's own message takes at most, so that its side is seen.
pub const OWN_WIDTH: f32 = 0.85;

/// The first letter of somebody's name, in the colour that is theirs. Always beside the name.
pub fn circle(name: &str, size: f32, cx: &gpui::App) -> Div {
    let (ground, colour) = theme(cx).circle(name);
    let part = div().size(u(size)).flex_none().rounded_full().flex().items_center().justify_center().bg(c(ground));
    part.text_color(c(colour)).text_size(u(size * 0.46)).font_weight(FontWeight::SEMIBOLD).child(letter(name))
}

/// What is set off in the messages of a room.
struct Known {
    me: Vec<String>,
    people: Vec<String>,
    /// The commands that readers of the room show, and one's own.
    commands: Vec<String>,
}

impl Shell {
    /// Over the terminals, with a title, or beside them, where their part has one.
    pub fn draw_team_panel(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let over = matches!(self.overlay, Some(Overlay::Team)) || self.lies_below_menu(window);
        let inside = self.draw_in_team_panel(over, window, cx);
        // Beside them the whole part fades.
        match self.faded(&Peeked::Messages, cx).filter(|_| over) {
            Some(veil) => div().relative().size_full().child(inside).child(veil).into_any_element(),
            None => inside,
        }
    }

    fn draw_in_team_panel(&self, over: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let panel = &self.talks.panel;
        let (beside, above) = if over { (20., 16.) } else { (12., 10.) };
        let out = div().size_full().px(u(beside)).py(u(above)).flex().flex_col();
        if let Some(form) = &panel.commands {
            return out.child(self.draw_commands(form, over, cx)).into_any_element();
        }
        let rooms = self.rooms();
        let commands = button("team-commands", t(cx, "talk.commands"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_commands(window, cx)));
        let manage = button("team-manage", t(cx, "talk.manage"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_settings_page(Page::Team, window, cx)));
        // In a low window all of it scrolls: the field is always within reach.
        let scroll = if over { cx.global::<Stops>().scroll.clone() } else { self.talks.beside.clone() };
        let title = over.then(|| {
            let menu = self.part_menu_button(&Peeked::Messages, cx);
            // They are taken by their title, up to its two buttons.
            let hold = self.takes_part(div(), &Peeked::Messages, cx).debug_selector(|| "hold of the messages".into());
            let hold = hold.absolute().left_0().top_0().bottom_0().right(u(76.)).cursor_grab();
            self.draw_title_with(t(cx, "talk.title"), Some(menu), cx).flex_none().relative().child(hold)
        });
        let out = out.id("team").overflow_y_scroll().track_scroll(&scroll);
        let out =
            out.children(title).child(div().flex_none().flex().flex_wrap().gap(u(8.)).mb(u(12.)).child(commands).child(manage));
        if rooms.is_empty() {
            let key = if self.desk.loading { "team.loading" } else { "talk.no_team" };
            let none = wrap(t(cx, key)).flex_1().line_height(u(19.)).text_color(c(theme(cx).muted));
            return out.child(none).into_any_element();
        }
        let list = div().id("rooms").role(Role::ListBox).aria_label(t(cx, "talk.rooms")).flex_none();
        // Where they share a side the messages need the room more.
        let list = list.max_h(u(if over { 164. } else { (self.talk_size(window).1 * 0.2).clamp(64., 164.) }));
        let mut list = list.overflow_y_scroll().track_scroll(&self.talks.rooms_scroll);
        for room in &rooms {
            list = list.child(self.draw_room(room, panel.room.as_ref() == Some(&room.id), cx));
        }
        let out = out.child(list).child(line(cx).my(u(10.))).children(self.draw_line_above(cx));
        let out = match rooms.iter().find(|room| Some(&room.id) == panel.room.as_ref()) {
            Some(room) => out.child(self.draw_messages_of(room, panel, over, cx)).child(self.draw_composer(room, window, cx)),
            None => out.child(wrap(t(cx, "talk.choose")).text_color(c(theme(cx).muted))),
        };
        out.into_any_element()
    }

    fn draw_room(&self, room: &Room, chosen: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let new = room.unread > 0;
        // Its line is seen only where the room is open.
        let asks = (!chosen && sealed::asks_in(&self.talks.lines, &room.id)).then(|| t(cx, "sealed.asks"));
        let name = if room.to_all { tf(cx, "talk.everyone", &[("team", &room.name)]) } else { format!("@{}", room.name).into() };
        let count = new.then(|| tf(cx, "talk.new", &[("n", &room.unread.to_string())]));
        let said = std::iter::once(&name).chain(&count).chain(&asks).map(|part| part.as_ref()).collect::<Vec<_>>().join(", ");
        let id = room.id.clone();
        let picture = if room.to_all {
            let people = icon("people", 14., c(if new { t_.accent } else { t_.muted }));
            div().size(u(20.)).flex_none().flex().items_center().justify_center().child(people)
        } else {
            circle(&room.name, 20., cx)
        };
        let part = row(format!("room {}", room.id), chosen, cx)
            .aria_label(said)
            .h(u(30.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .child(picture)
            .child(cut(name).flex_1().when(new, |d| d.font_weight(FontWeight::SEMIBOLD)))
            .children(count.map(|count| small(cx).flex_none().text_color(c(t_.accent)).child(wrap(count))))
            .children(asks.map(|_| asks_sign(&room.id, 12., cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.show_room(Some(id.clone()), window, cx)));
        stop_in(part, SharedString::from(format!("room {}", room.id)).into(), Some(self.talks.rooms_scroll.clone()), cx)
    }

    fn draw_messages_of(&self, room: &Room, panel: &TeamPanel, over: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let all: Vec<&Message> = self.talks.messages.iter().filter(|m| m.room == room.id && !self.is_told_elsewhere(m)).collect();
        let shown = &all[all.len().saturating_sub(DRAWN)..];
        let mut news = sealed::among(&self.talks.lines, &room.id, room.to_all);
        if let Some(first) = shown.first().filter(|_| shown.len() < all.len()) {
            news.retain(|line| line.at_ms >= first.at_ms);
        }
        let scroll = &self.talks.scroll;
        // The field grows, or something opens below a message: whoever read the last one still does.
        if scroll.offset().y <= px(1.) - scroll.max_offset().y {
            scroll.scroll_to_bottom();
        }
        let list = div().id("messages").flex_1().min_h(u(if over { 110. } else { 60. })).overflow_y_scroll().track_scroll(scroll);
        if shown.is_empty() {
            let none = tf(cx, if room.to_all { "talk.none_team" } else { "talk.none" }, &[("who", &room.name)]);
            let news: Vec<_> = news.into_iter().map(|line| self.draw_news(line, cx)).collect();
            return list.child(wrap(none).line_height(u(19.)).text_color(c(theme(cx).muted))).children(news);
        }
        let known = self.known_in(room, shown);
        // What has just come is said to somebody who hears the screen.
        let last = shown.last().filter(|m| !m.mine).map(|m| match self.offer_at(&m.id) {
            Some(offer) => self.offer_words(offer, cx).to_string(),
            None => format!("@{}: {}", m.login, m.text),
        });
        let last = last.unwrap_or_default();
        let mut list = telling(list, last);
        for line in lines(shown, &news, local) {
            list = match line {
                Line::Day(day) => list.child(draw_day(day, cx)),
                Line::News(line) => list.child(self.draw_news(line, cx)),
                Line::Message { of, head } => match self.offer_at(&of.id) {
                    Some(offer) => list.child(self.draw_offer_card(of, offer, cx)),
                    None => list.child(self.draw_written(of, head, panel, &known, cx)),
                },
            };
        }
        list
    }

    /// Also whoever left the team and still stands here.
    fn known_in(&self, room: &Room, messages: &[&Message]) -> Known {
        let mut people: Vec<String> = self.people_of(&room.team).iter().map(|p| p.login.clone()).collect();
        people.extend(messages.iter().map(|m| m.login.clone()));
        people.sort_unstable();
        people.dedup();
        let commands = self.shown_in(room).into_iter().map(|c| c.name).collect();
        Known { me: self.own_logins().into_iter().flatten().map(str::to_owned).collect(), people, commands }
    }

    fn draw_written(&self, m: &Message, head: bool, panel: &TeamPanel, known: &Known, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let chosen = panel.chosen.as_ref() == Some(&m.id);
        let who = if m.mine { t(cx, "talk.you") } else { format!("@{}", m.login).into() };
        let when = time_of_day(m.at_ms);
        let more = SharedString::from(format!("more {}", m.id));
        let id = m.id.clone();
        let button = icon_button(more.clone(), "menu", t(cx, "talk.actions"), cx)
            .debug_selector(|| format!("more {}", m.id))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)).opacity(1.))
            // Quiet until somebody looks at the message; the right mouse button does the same.
            .when(!chosen, |d| d.opacity(0.).group_hover("message", |d| d.opacity(1.)))
            .on_click(cx.listener(move |this, _, _, cx| this.choose_message(&id, cx)));
        let button = stop_in(button, more.into(), Some(self.talks.scroll.clone()), cx);
        let name = |who: Div| who.child(small(cx).flex_none().child(when.clone()));
        // Whoever wrote it, their circle, and the button where it stands beside all of that.
        let (gutter, top, button) = if m.mine {
            let who = small(cx).min_w_0().child(cut(who.clone()));
            let who = name(div().max_w_full().flex().items_baseline().gap(u(8.)).mb(u(3.)).child(who));
            (None, head.then_some(who), Some(div().h(u(OWN_ROW)).flex_none().flex().items_center().child(button)))
        } else {
            let gutter = div().w(u(CIRCLE)).flex_none();
            if head {
                let who = cut(who.clone()).font_weight(FontWeight::SEMIBOLD);
                let who = name(div().flex_1().min_w_0().flex().items_baseline().gap(u(8.)).child(who));
                let top = div().flex().items_center().child(who).child(button);
                (Some(gutter.child(circle(&m.login, CIRCLE, cx))), Some(top), None)
            } else {
                (Some(gutter.child(div().h(u(19.)).flex().items_center().child(button))), None, None)
            }
        };
        let (shown, numbers) = shortened(&m.text);
        let everyone = m.to_all().then_some(if m.mine { Mark::Person } else { Mark::Me });
        let marks = marks(&shown, &known.me, everyone, &known.people, &known.commands);
        let for_me = !m.mine && marks.iter().any(|(_, mark)| *mark == Mark::Me);
        let (ground, behind_name) = t_.called();
        let bold = HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..HighlightStyle::default() };
        let looks = marks.into_iter().map(|(at, mark)| {
            let look = match mark {
                Mark::Me => HighlightStyle { color: Some(c(t_.text)), background_color: Some(c(behind_name)), ..bold },
                Mark::Person | Mark::Command => HighlightStyle { color: Some(c(t_.accent)), ..bold },
            };
            (at, look)
        });
        let number = HighlightStyle { color: Some(c(t_.accent)), ..bold };
        let mut looks: Vec<_> = looks.chain(numbers.iter().map(|(at, _)| (at.clone(), number))).collect();
        looks.sort_by_key(|(at, _)| at.start);
        let picked = self.picked_in(&m.id).filter(|at| shown.get(at.clone()).is_some());
        let text = StyledText::new(shown).with_highlights(with_picked(looks, picked, &t_));
        let text = self.draw_text_of(m, text, numbers, cx);
        let text = text.when(is_large(&m.text), |d| {
            d.font(ui_font(FontWeight::NORMAL)).text_size(u(30.)).line_height(u(40.)).debug_selector(|| format!("large {}", m.id))
        });
        let on = m.written_on.as_ref().map(|device| tf(cx, "talk.written_on", &[("device", device)]));
        let mark = m.not_locked.then(|| t(cx, "sealed.mark"));
        let (state_words, trouble) = self.state_of_message(m, cx).unzip();
        let sign = m.sign.map(|sign| (sign, sign_words(sign, cx)));
        let states: Vec<_> = on.iter().chain(&mark).chain(&state_words).map(|part| part.as_ref()).collect();
        let warns = trouble == Some(true);
        let state = (!states.is_empty() && !m.mine)
            .then(|| small(cx).mt(u(3.)).when(warns, |d| d.text_color(c(t_.warning))).child(wrap(states.join(BETWEEN))));
        let called = self.called_by(m).cloned().map(|command| self.draw_called(m, &command, "strip", cx));
        let actions = chosen.then(|| self.draw_actions(m, panel.all_terminals, cx));
        let body = div().flex_1().min_w_0();
        let body = if m.mine {
            let about: Vec<_> = on.iter().chain(&mark).map(|part| part.as_ref()).collect();
            let about = (!about.is_empty()).then(|| wrap(about.join(BETWEEN)));
            let ground = div().debug_selector(|| format!("own {}", m.id)).max_w(gpui::relative(OWN_WIDTH)).min_w_0();
            let ground = ground.px(u(10.)).py(u(OWN_PAD)).rounded(u(8.)).bg(c(t_.own_message()));
            let ground = ground.border_1().border_color(if chosen { c(t_.accent) } else { gpui::transparent_black() });
            let ground = ground.child(text).children(draw_own_state(
                m,
                about,
                state_words.map(wrap),
                warns,
                sign.as_ref().map(|(sign, words)| draw_sign(&m.id, *sign, words.clone(), cx)),
                cx,
            ));
            let row = div().w_full().flex().justify_end().gap(u(4.)).children(button).child(ground);
            // What belongs to it stands below it, at the same side.
            let below = called.into_iter().chain(actions).map(|part| part.max_w(gpui::relative(OWN_WIDTH)));
            body.flex().flex_col().items_end().children(top).child(row).children(below)
        } else {
            body.children(top).child(text).children(state).children(called).children(actions)
        };
        let id = m.id.clone();
        div()
            .id(SharedString::from(m.id.clone()))
            .debug_selector(|| format!("message {}", m.id))
            .role(Role::ListItem)
            .aria_label({
                let words = sign.as_ref().map(|(_, words)| words.as_ref());
                let about = [Some(&*who), Some(&*when), on.as_deref(), mark.as_deref(), words].into_iter().flatten();
                format!("{}: {}", about.collect::<Vec<_>>().join(", "), m.text)
            })
            .group("message")
            .relative()
            .flex()
            .gap(u(10.))
            .px(u(8.))
            .py(u(if head { 4. } else { 2. }))
            .mt(u(if head { 6. } else { 0. }))
            .rounded(u(5.))
            .when(for_me, |d| {
                let bar = div().absolute().left_0().top(u(4.)).bottom(u(4.)).w(u(3.)).rounded(u(2.)).bg(c(t_.accent));
                d.py(u(6.)).bg(c(ground)).child(bar)
            })
            .when((chosen || m.unread) && !m.mine, |d| d.bg(c(t_.select)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| this.choose_message(&id, cx)))
            .children(gutter)
            .child(body)
    }

    /// The numbers in it can be pressed. What they are called whole is said beside the pointer.
    fn draw_text_of(&self, m: &Message, text: StyledText, numbers: Vec<(Range<usize>, Number)>, cx: &mut Context<Self>) -> Div {
        let layout = text.layout().clone();
        let out = div().min_w_0().debug_selector(|| format!("words {}", m.text)).line_height(u(19.)).cursor_text();
        let (id, of) = (m.id.clone(), layout.clone());
        let pick = cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.begin_to_pick(&id, &of, ev, cx));
        let out = out.on_mouse_down(MouseButton::Left, pick).children(self.follow_pick(&m.id, layout.clone(), cx));
        if numbers.is_empty() {
            return out.child(text);
        }
        let numbers = std::rc::Rc::new(numbers);
        let (names, places) = (numbers.clone(), numbers.iter().map(|(at, _)| at.clone()).collect());
        // Its own clicks are of every button of the mouse, and the right one opens the actions: from
        // it comes only the look of the pointer.
        let text = InteractiveText::new("text", text).on_click(places, |_, _, _| {}).tooltip(move |at, window, cx| {
            let (_, number) = names.iter().find(|(place, _)| place.contains(&at))?;
            Some(tip(number.written())(window, cx))
        });
        let id = m.id.clone();
        let press = cx.listener(move |this, ev: &ClickEvent, _, cx| {
            let ClickEvent::Mouse(ev) = ev else { return };
            if this.picked_in(&id).is_some() {
                return;
            }
            let at = |place| layout.index_for_position(place).ok();
            let (Some(from), Some(to)) = (at(ev.down.position), at(ev.up.position)) else { return };
            if let Some((_, number)) = numbers.iter().find(|(place, _)| place.contains(&from) && place.contains(&to)) {
                this.open_link(&number.address(), cx);
            }
        });
        out.child(div().id(SharedString::from(format!("text {}", m.id))).child(text).on_click(press))
    }

    /// How far a message came, and whether that is worth a look.
    pub fn state_of_message(&self, m: &Message, cx: &gpui::App) -> Option<(SharedString, bool)> {
        if let Some(line) = self.mods.lines.iter().find(|line| line.message.as_ref() == Some(&m.id)) {
            let terminal = self.full_name(&line.terminal).unwrap_or_default();
            return Some((tf(cx, "talk.waits_agent", &[("terminal", &terminal)]), false));
        }
        if let Some(terminal) = self.talks.given.terminal(&m.id) {
            let key = if self.talks.given.is_alone(&m.id) { "talk.given_alone" } else { "talk.given" };
            return Some((tf(cx, key, &[("terminal", terminal)]), false));
        }
        if !m.mine {
            return None;
        }
        match &m.state {
            // The sign says it. Words are left for what asks for something.
            TalkState::Sending | TalkState::GivenUp if m.sign.is_some() => None,
            TalkState::Sending if sealed::holds_back(&self.talks.lines) => Some((t(cx, "sealed.waits_here"), false)),
            TalkState::Sending => Some((t(cx, "talk.sending"), false)),
            TalkState::GivenUp => {
                let given_up = tf(cx, "talk.given_up", &[("who", &self.people_called(m, &m.waits_for, cx))]);
                Some((std::iter::once(given_up).chain(self.who_left(m, cx)).collect::<Vec<_>>().join(BETWEEN).into(), true))
            }
            TalkState::Refused(code) => Some((t(cx, sealed::refused(code).unwrap_or("talk.refused")), true)),
            TalkState::Sent => {
                let left = self.who_left(m, cx).filter(|_| m.sign.is_none());
                let parts: Vec<_> = self.waits_of(m, cx).into_iter().chain(left).collect();
                (!parts.is_empty()).then(|| (parts.join(BETWEEN).into(), false))
            }
        }
    }

    /// For whom it still waits, by what has to happen first.
    fn waits_of(&self, m: &Message, cx: &gpui::App) -> Vec<SharedString> {
        if !m.waits_for.is_empty() && sealed::holds_back(&self.talks.lines) {
            return if m.sign.is_some() { Vec::new() } else { vec![t(cx, "sealed.waits_here")] };
        }
        let kinds = [
            (Waits::ForTheirComputer, "talk.waits_for"),
            (Waits::ForAConfirmation, "sealed.waits_confirm"),
            (Waits::ForAnUpdate, "sealed.waits_update"),
            (Waits::ForTheKnownKey, "sealed.waits_key"),
            (Waits::ForTheServersList, "sealed.waits_list"),
        ];
        let of = |kind: Waits| m.waits_for.iter().filter(move |id| sealed::waits_for(&self.talks.lines, id) == kind);
        let kinds = kinds.into_iter().filter(|(kind, _)| m.sign.is_none() || *kind != Waits::ForTheirComputer);
        let each = kinds.map(|(kind, key)| (of(kind).cloned().collect::<Vec<_>>(), key));
        let each = each.filter(|(who, _)| !who.is_empty());
        each.map(|(who, key)| tf(cx, key, &[("who", &self.people_called(m, &who, cx))])).collect()
    }

    /// Who left the team before they had it. They count as gone, not as reached.
    fn who_left(&self, m: &Message, cx: &gpui::App) -> Option<SharedString> {
        (!m.left.is_empty()).then(|| tf(cx, "sealed.left", &[("who", &self.people_called(m, &m.left, cx))]))
    }

    fn people_called(&self, m: &Message, accounts: &[String], cx: &gpui::App) -> String {
        let people = self.people_of(&m.team);
        // Whoever left is no member any more; what they wrote still names them.
        let wrote = |id: &String| self.talks.messages.iter().find(|m| m.account.as_ref() == Some(id)).map(|m| &m.login);
        let member = |id: &String| people.iter().find(|p| p.account == *id).map(|p| &p.login);
        let name = |id: &String| member(id).or_else(|| wrote(id)).map(|login| format!("@{login}"));
        let known: Vec<String> = accounts.iter().filter_map(name).collect();
        if known.len() == accounts.len() { known.join(", ") } else { t(cx, "talk.somebody").to_string() }
    }

    fn choose_message(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(panel) = self.team_panel() {
            let same = panel.chosen.as_deref() == Some(id);
            (panel.chosen, panel.all_terminals) = ((!same).then(|| id.to_owned()), false);
        }
        cx.notify();
    }

    /// What the command in a message would do here, with its yes and no.
    fn draw_called(&self, m: &Message, command: &TeamCommand, place: &'static str, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let target = self.target_of(command);
        let words = match &target {
            Ok(id) => {
                let terminal = self.full_name(id).unwrap_or_default();
                tf(cx, "talk.called", &[("command", &command.name), ("terminal", &terminal)])
            }
            Err(why) => {
                let name = command.to.as_ref().map(|to| to.name.clone()).unwrap_or_default();
                tf(cx, why, &[("command", &command.name), ("terminal", &name)])
            }
        };
        let (no, yes) = (m.id.clone(), m.id.clone());
        let no = button(SharedString::from(format!("{place} aside {no}")), t(cx, "talk.not_now"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.put_message_aside(&no, cx)));
        let read = (place == "card").then(|| {
            let id = m.id.clone();
            button("card read", t(cx, "questions.read"), Kind::Plain, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.open_if_message(&id, window, cx);
            }))
        });
        // What the press means beyond this one (M-8): it counts for all that runs by itself. What came
        // without being encrypted never runs so.
        let some_run = self.settings.commands.iter().any(TeamCommand::goes_alone);
        let next = m.may_run == Some(false) && !m.not_locked && some_run && target.is_ok();
        let next = next.then(|| small(cx).mt(u(4.)).child(wrap(tf(cx, "sealed.runs_next", &[("who", &m.login)]))));
        let mut buttons = div().mt(u(8.)).flex().flex_wrap().gap(u(8.)).child(no).children(read);
        if let Ok(terminal) = target {
            let give = button(SharedString::from(format!("{place} give {yes}")), t(cx, "talk.give"), Kind::Main, cx);
            buttons = buttons.child(give.on_click(cx.listener(move |this, _, _, cx| {
                if this.steady("message") {
                    this.give_message(&yes, &terminal, true, cx);
                }
            })));
        }
        let words = wrap(words).line_height(u(18.));
        div().mt(u(8.)).pl(u(10.)).border_l_2().border_color(c(t_.accent)).child(words).children(next).child(buttons)
    }

    fn draw_actions(&self, m: &Message, all: bool, cx: &mut Context<Self>) -> Div {
        // At the side of their message.
        let mut buttons = div().mt(u(8.)).flex().flex_wrap().gap(u(8.)).when(m.mine, |d| d.justify_end());
        if self.waits_for_agent(&m.id) {
            let id = m.id.clone();
            let back = button("message-back", t(cx, "talk.take_back"), Kind::Plain, cx);
            return buttons.child(back.on_click(cx.listener(move |this, _, _, cx| this.take_message_back(&id, cx))));
        }
        // For whoever has no pointer to rest on it.
        if let Some(sign) = m.sign {
            let words = small(cx).w_full().when(m.mine, |d| d.text_right()).child(wrap(sign_words(sign, cx)));
            buttons = buttons.child(words);
        }
        let agents = self.with_agents();
        let front = self.agent_in_front();
        let shown = agents.iter().filter(|id| all || Some(*id) == front.as_ref());
        for terminal in shown {
            let name = self.full_name(terminal).unwrap_or_default();
            let label = tf(cx, "talk.give_to", &[("terminal", &name)]);
            let (id, terminal) = (m.id.clone(), terminal.clone());
            let give = button(SharedString::from(format!("give to {terminal}")), label, Kind::Plain, cx);
            buttons = buttons.child(give.on_click(cx.listener(move |this, _, _, cx| {
                if this.steady("message") {
                    this.give_message(&id, &terminal, false, cx);
                }
            })));
        }
        if !all && agents.len() > usize::from(front.is_some()) {
            let label = t(cx, if front.is_some() { "talk.give_other" } else { "talk.give_choose" });
            buttons = buttons.child(button("message-other", label, Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
                if let Some(panel) = this.team_panel() {
                    panel.all_terminals = true;
                }
                cx.notify();
            })));
        }
        if let Some(address) = m.link().map(str::to_owned) {
            let open = button("message-link", t(cx, "talk.open_link"), Kind::Plain, cx);
            buttons = buttons.child(open.on_click(cx.listener(move |this, _, _, cx| this.open_link(&address, cx))));
        }
        let mut numbers: Vec<Number> = Vec::new();
        for (_, number) in numbers_in(&m.text) {
            if numbers.len() < NUMBERS && !numbers.contains(&number) {
                numbers.push(number);
            }
        }
        for (n, number) in numbers.into_iter().enumerate() {
            let (short, address) = (number.short(), number.address());
            let open = button(("number-open", n), tf(cx, "numbers.open", &[("number", &short)]), Kind::Plain, cx);
            let to = address.clone();
            buttons = buttons.child(open.on_click(cx.listener(move |this, _, _, cx| this.open_link(&to, cx))));
            let copy = button(("number-copy", n), tf(cx, "numbers.copy", &[("number", &short)]), Kind::Plain, cx);
            buttons = buttons.child(copy.on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(address.clone()));
                this.say(t(cx, "team.copied"), None, false, cx);
            })));
        }
        let text = m.text.clone();
        let copy = button("message-copy", t(cx, "talk.copy"), Kind::Plain, cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            this.say(t(cx, "team.copied"), None, false, cx);
        }));
        let buttons = buttons.child(copy);
        let none =
            agents.is_empty().then(|| small(cx).mt(u(6.)).when(m.mine, |d| d.text_right()).child(wrap(t(cx, "talk.no_agents"))));
        div().child(buttons).children(none)
    }

    fn draw_composer(&self, room: &Room, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let out = div().relative().flex_none().mt(u(10.));
        if let Carried::No(why) = self.carried() {
            let sign = div().pt(u(1.)).child(icon("sign-waiting", 14., c(t_.warning)));
            let words = wrap(t(cx, why)).flex_1().line_height(u(18.)).text_color(c(t_.muted));
            return out.child(div().flex().gap(u(8.)).child(sign).child(words));
        }
        if room.is_unknown {
            return out.child(wrap(t(cx, "sealed.not_alone")).line_height(u(18.)).text_color(c(t_.muted)));
        }
        let Some(field) = self.talks.begun.get(&room.id) else { return out };
        let writes = self.writes_in(window, cx).is_some();
        let focus = field.read(cx).focus.clone();
        // The search of the emojis stands on top of it.
        let sight = watch(self.search_of_emojis(window, cx).unwrap_or(focus.clone()), None);
        let send = button("send-message", t(cx, "talk.send"), Kind::Main, cx)
            .tooltip(tip(t(cx, "talk.enter_sends")))
            .on_click(cx.listener(|this, _, window, cx| this.send_message(window, cx)));
        let below = div().mt(u(6.)).flex().items_center().justify_between().child(self.draw_signs(cx)).child(send);
        let offered = self.draw_offered(window, cx);
        let is_below = offered.is_some() && self.place_at_field(window, cx).below.is_some();
        if is_below {
            // All that follows the field is seen then, and so there is room for it.
            self.talks.beside.scroll_to_bottom();
        }
        let offered = offered.map(|part| if is_below { deferred(part).into_any_element() } else { part });
        let frame = div()
            .relative()
            .pl(u(10.))
            .pr(u(6.))
            .pt(u(INSET))
            .pb(u(6.))
            .bg(c(t_.screen))
            .border_1()
            .border_color(c(if writes { t_.accent } else { t_.border }))
            .rounded(u(8.))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !window.default_prevented() {
                    window.focus(&focus, cx);
                    window.prevent_default();
                }
            })
            .child(div().flex().child(field.clone()))
            .child(below)
            .children(offered);
        let passes = small(cx).mt(u(6.)).child(wrap(t(cx, "talk.passes")));
        out.child(sight).child(frame).children(self.draw_at_field(&room.id, cx)).child(passes)
    }

    // ---- over the terminals ----

    /// A message that calls a command here, while nothing lies over the terminals.
    pub fn draw_called_card(&self, cx: &mut Context<Self>) -> Option<(Stateful<Div>, SharedString)> {
        let t_ = theme(cx);
        let (m, command) = self.called_card()?;
        let title = tf(cx, "talk.card_title", &[("who", &m.login), ("command", &command.name)]);
        let line_ = self.line_of(m, Some(command), cx);
        let text = div().id("card line").mt(u(8.)).p(u(10.)).max_h(u(180.)).overflow_y_scroll().rounded(u(5.)).bg(c(t_.screen));
        let text = text.font(mono_font(false, false, cx)).child(wrap(line_));
        let card = div().id("message card").w(u(440.)).max_w_full().p(u(14.));
        let mark = m.not_locked.then(|| small(cx).mt(u(4.)).text_color(c(t_.warning)).child(wrap(t(cx, "sealed.mark"))));
        let card = card.child(wrap(title).font_weight(FontWeight::SEMIBOLD)).children(mark).child(text);
        Some((card.child(self.draw_called(m, command, "card", cx)), self.called_words(cx)?))
    }

    // ---- the commands ----

    fn draw_commands(&self, form: &CommandForm, over: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let room = self.open_panel().and_then(|panel| panel.room.clone());
        let is_first = self.settings.commands.is_empty();
        let to_list = !form.is_list && !is_first;
        let back = button("commands-back", t(cx, if to_list { "mods.back" } else { "talk.back" }), Kind::Plain, cx).on_click(
            cx.listener(move |this, _, window, cx| match to_list {
                true => this.open_commands(window, cx),
                false => this.show_room(room.clone(), window, cx),
            }),
        );
        // Another place for each, so that the fields begin at the top.
        let id = if form.is_list { "commands-list" } else { "commands-form" };
        let mut out = div().id(id).flex_1().min_h_0().w_full().overflow_y_scroll();
        let title = t(cx, "talk.commands");
        let title = if over { self.draw_title(title, cx) } else { wrap(title).mb(u(8.)).font_weight(FontWeight::SEMIBOLD) };
        out = out.child(title).child(div().flex().mb(u(12.)).child(back));
        let foot = |inner: Div| div().flex_none().pt(u(10.)).child(inner);
        let whole = || div().id("commands").size_full().flex().flex_col();
        if form.is_list || is_first {
            out = out.child(wrap(t(cx, "talk.commands_what")).line_height(u(19.)).text_color(c(t_.muted)));
            let older = self.look.contract < TELLS_NAMES;
            out = out.children(older.then(|| wrap(t(cx, "talk.commands_older")).mt(u(8.)).line_height(u(19.))));
        }
        if form.is_list {
            for command in &self.settings.commands {
                out = out.child(self.draw_command(command, cx));
            }
            let new = button("command-new", t(cx, "talk.make"), Kind::Main, cx)
                .on_click(cx.listener(|this, _, window, cx| this.open_command(None, window, cx)));
            return whole().child(out).child(foot(div().mt(u(8.)).flex().child(new)));
        }
        let title = t(cx, if form.old.is_some() { "talk.change" } else { "talk.make" });
        out = out.child(div().mt(u(if is_first { 14. } else { 0. })).mb(u(8.)).font_weight(FontWeight::SEMIBOLD).child(title));
        let frame = |field: &gpui::Entity<super::field::Field>| {
            let frame = div().h(u(34.)).px(u(10.)).mt(u(4.)).mb(u(10.)).flex().items_center().bg(c(t_.screen));
            frame.border_1().border_color(c(t_.border)).rounded(u(5.)).child(field.clone())
        };
        out = out.child(wrap(t(cx, "talk.command_name"))).child(frame(&form.name));
        out = out.child(wrap(t(cx, "talk.command_file"))).child(frame(&form.skill));
        out = out.child(wrap(t(cx, "talk.command_to"))).child({
            let set = |this: &mut Shell, place: Option<Place>| {
                if let Some(TeamPanel { commands: Some(form), .. }) = this.team_panel() {
                    form.by_itself &= place.is_some();
                    form.to = place;
                }
            };
            self.draw_targets(&form.to, set, cx)
        });
        let on = switch("command-shown", form.shown, t(cx, "talk.sees_name"), cx).on_click(cx.listener(|this, _, _, cx| {
            if let Some(TeamPanel { commands: Some(form), .. }) = this.team_panel() {
                form.shown = !form.shown;
            }
            cx.notify();
        }));
        let sees = div().mt(u(10.)).flex().items_center().gap(u(8.)).child(wrap(t(cx, "talk.sees_name")).flex_1()).child(on);
        out = out.child(sees).child(small(cx).line_height(u(17.)).child(wrap(t(cx, "talk.sees_what"))));
        let on = switch("command-alone", form.by_itself, t(cx, "talk.alone"), cx).on_click(cx.listener(|this, _, _, cx| {
            if let Some(TeamPanel { commands: Some(form), .. }) = this.team_panel() {
                form.by_itself = !form.by_itself && form.to.is_some();
                if form.to.is_none() {
                    this.say(t(cx, "talk.alone_where"), None, true, cx);
                }
            }
            cx.notify();
        }));
        let alone = div().mt(u(10.)).flex().items_center().gap(u(8.)).child(wrap(t(cx, "talk.alone")).flex_1()).child(on);
        out = out.child(alone).child(small(cx).line_height(u(17.)).child(wrap(t(cx, "talk.alone_what"))));
        let wrong = form.wrong.clone().map(|text| wrap(text).text_color(c(t_.danger)));
        let save = button("command-save", t(cx, "talk.save"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.save_command(window, cx)));
        // In sight however low the window is, and with it what is wrong.
        whole().child(out).child(foot(div().children(wrong).child(div().mt(u(8.)).flex().child(save))))
    }

    fn draw_command(&self, command: &TeamCommand, cx: &mut Context<Self>) -> Div {
        let to = match &command.to {
            Some(to) => SharedString::from(to.name.clone()),
            None => t(cx, "talk.in_front"),
        };
        let there = command.skill.is_file();
        let file = command.skill.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let what = match &command.from {
            _ if !there => no_file(command, cx),
            Some(from) => Self::accepted_what(from, &to, cx),
            None => format!("{file} · {to}").into(),
        };
        let words = div().w_full().child(cut(format!("/{}", command.name)).font_weight(FontWeight::SEMIBOLD));
        let words = words.child(small(cx).when(!there, |d| d.text_color(c(theme(cx).warning))).child(wrap(what)));
        let id = |what: &str| SharedString::from(format!("{what} {}", command.name));
        let (name, skill, gone) = (command.name.clone(), command.skill.clone(), command.name.clone());
        let open = (there && command.from.is_none()).then(|| {
            button(id("open"), t(cx, "talk.open_file"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.open_skill(&skill, cx)))
        });
        let change = button(id("change"), t(cx, "talk.change_it"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.open_command(Some(&name), window, cx)));
        let remove = button(id("remove"), t(cx, "talk.remove"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.forget_command(&gone, window, cx)));
        let (name, shown) = (command.name.clone(), command.shown);
        let on = switch(id("shown"), shown, tf(cx, "talk.sees_which", &[("command", &name)]), cx)
            .on_click(cx.listener(move |this, _, window, cx| this.show_command(&name, !shown, window, cx)));
        let sees = t(cx, if shown { "talk.sees_name" } else { "talk.hidden" });
        let sees = div().w_full().flex().items_center().gap(u(8.)).child(small(cx).flex_1().child(wrap(sees))).child(on);
        let (name, alone) = (command.name.clone(), command.goes_alone());
        let on = switch(id("alone"), alone, tf(cx, "talk.alone_which", &[("command", &name)]), cx)
            .on_click(cx.listener(move |this, _, window, cx| this.let_run(&name, !alone, window, cx)));
        let what = small(cx).flex_1().when(alone, |d| d.text_color(c(theme(cx).warning))).child(wrap(t(cx, "talk.alone")));
        // Instructions of a teammate wait for a press each time.
        let runs = command.from.is_none().then(|| div().w_full().flex().items_center().gap(u(8.)).child(what).child(on));
        let given = command.name.clone();
        let give = (command.from.is_none() && !self.desk.teams().is_empty()).then(|| {
            button(id("give"), t(cx, "offer.give"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.open_giving(&given, window, cx)))
        });
        let actions = div().mt(u(12.)).flex().flex_wrap().items_center().gap(u(8.)).child(words).children(open).child(change);
        // The longest one last: where it finds no room it has a row of its own.
        actions.child(remove).children(give).child(sees).children(runs)
    }

    /// The terminal in front, or one of those with an agent now.
    pub fn draw_targets(&self, to: &Option<Place>, set: fn(&mut Shell, Option<Place>), cx: &mut Context<Self>) -> Div {
        let mut places = vec![None];
        // The one it had may not be open now.
        places.extend(to.clone().map(Some));
        for place in self.with_agents().iter().filter_map(|id| self.place_of(id)).map(Some) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        let mut out = div().mt(u(4.));
        for (n, place) in places.into_iter().enumerate() {
            let chosen = place == *to;
            let terminal =
                place.as_ref().and_then(|p| self.terminals.iter().find(|t| t.project == p.project && t.name == p.name));
            let name = match &place {
                None => t(cx, "talk.in_front"),
                Some(place) => terminal.map_or(place.name.clone(), |t| t.full_name()).into(),
            };
            let mark = terminal.map(|t| sign(t.mark, 14., cx));
            let row = row(format!("target {n}"), chosen, cx).aria_label(name.clone()).h(u(30.)).children(mark);
            out = out.child(row.child(cut(name).flex_1()).on_click(cx.listener(move |this, _, _, cx| {
                set(this, place.clone());
                cx.notify();
            })));
        }
        out
    }

    /// The team's row in the column: what is new there, or else how the connection is.
    pub fn team_label(&self, connection: SharedString, cx: &gpui::App) -> SharedString {
        match self.unread_messages() {
            0 => connection,
            n => tf(cx, "talk.unread", &[("n", &n.to_string())]),
        }
    }
}

/// The date of a time, as it stands in a sentence: also that of today.
pub fn date_words(at_ms: i64, cx: &gpui::App) -> SharedString {
    let (year, month, day) = date(local(at_ms).div_euclid(DAY));
    let this_year = date(local(now_ms()).div_euclid(DAY)).0;
    written_date(day, month, (year != this_year).then_some(year), cx)
}

/// What a day is called, by its number.
pub fn day_words(which: i64, cx: &gpui::App) -> SharedString {
    let today = local(now_ms()).div_euclid(DAY);
    match day(which, today) {
        Day::Today => t(cx, "talk.today"),
        Day::Yesterday => t(cx, "talk.yesterday"),
        Day::On { day, month, year } => written_date(day, month, year, cx),
    }
}

fn written_date(day: u32, month: u32, year: Option<i32>, cx: &gpui::App) -> SharedString {
    let months = t(cx, "talk.months");
    let month = months.split_whitespace().nth(month as usize - 1).unwrap_or_default();
    let year = year.map(|year| year.to_string()).unwrap_or_default();
    let key = if year.is_empty() { "talk.day" } else { "talk.day_of_year" };
    tf(cx, key, &[("day", &day.to_string()), ("month", month), ("year", &year)])
}

/// The lower right of one's own message: what is said `about` it, and then how far it came. The state
/// has a place of its own at the end, for words or for a sign.
fn draw_own_state(
    m: &Message,
    about: Option<Div>,
    state: Option<Div>,
    warns: bool,
    sign: Option<Stateful<Div>>,
    cx: &gpui::App,
) -> Option<Div> {
    if about.is_none() && state.is_none() && sign.is_none() {
        return None;
    }
    let row = small(cx).debug_selector(|| format!("state {}", m.id)).mt(u(3.)).flex().flex_wrap().items_center();
    let row = row.justify_end().gap_x(u(8.));
    let state = state.map(|state| state.text_right().when(warns, |d| d.text_color(c(theme(cx).warning))));
    Some(row.children(about.map(|about| about.text_right())).children(state).children(sign))
}

/// How large the sign below one's own message is.
const SIGN: f32 = 15.;

/// How far one's own message came, in a sentence.
pub fn sign_words(sign: Sign, cx: &gpui::App) -> SharedString {
    let day = sign.until_ms.map(|until| date_words(until, cx)).unwrap_or_default();
    tf(cx, sign.words(), &[("day", &day)])
}

/// The same as a picture (`conversation-12` 4.1). Each has a shape of its own; colour only helps. Whoever
/// hears the screen gets the words with the message.
pub fn draw_sign(id: &str, sign: Sign, words: SharedString, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    let (name, picture) = sign.picture();
    let colour = match sign.came {
        TalkSign::Read => t_.accent,
        TalkSign::Late | TalkSign::GivenUp => t_.warning,
        _ => t_.muted,
    };
    let part = div().id(SharedString::from(format!("sign {id}"))).debug_selector(|| format!("sign {name} {id}"));
    part.flex_none().child(icon(picture, SIGN, c(colour))).tooltip(tip_under(SIGN, words))
}

/// A line with the name of a day.
fn draw_day(which: i64, cx: &gpui::App) -> Div {
    let name = day_words(which, cx);
    let side = || line(cx).flex_1();
    let words = super::parts::read(small(cx).flex_none(), name.clone()).child(wrap(name));
    div().flex_none().flex().items_center().gap(u(10.)).pt(u(10.)).pb(u(4.)).child(side()).child(words).child(side())
}
