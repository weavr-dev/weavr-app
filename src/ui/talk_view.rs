//! The panel for the team: rooms, messages, what can be done with one, and the team commands.
//! A message is somebody else's text: it is shown as plain text and does nothing by itself.
use gpui::{ClipboardItem, Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*};
use weavr_app_model::talk::{Message, Room, TeamCommand};
use weavr_client::TalkState;

use super::column::ago;
use super::overlay::Page;
use super::palette::row;
use super::parts::{Kind, button, cut, icon, icon_button, line, sign, small, telling, wrap};
use super::shell::{Shell, now_ms};
use super::style::{c, mono_font, t, tf, theme, u};
use super::talk::{Carried, CommandForm, TeamPanel};

/// More of a room is not drawn: whoever looks for older ones asks their author.
const DRAWN: usize = 200;
/// A message as long as this is shown whole over the field, which shows one line.
const FITS: usize = 44;

impl Shell {
    pub fn draw_team_panel(&self, panel: &TeamPanel, cx: &mut Context<Self>) -> Div {
        let out = div().size_full().px(u(20.)).py(u(16.)).flex().flex_col();
        if let Some(form) = &panel.commands {
            return out.child(self.draw_commands(form, cx));
        }
        let rooms = self.rooms();
        let commands = button("team-commands", t(cx, "talk.commands"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_command(None, window, cx)));
        let manage = button("team-manage", t(cx, "talk.manage"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.open_settings_page(Page::Team, window, cx)));
        let out = out
            .child(self.draw_title(t(cx, "talk.title"), cx))
            .child(div().flex().flex_wrap().gap(u(8.)).mb(u(12.)).child(commands).child(manage));
        if rooms.is_empty() {
            let key = if self.desk.loading { "team.loading" } else { "talk.no_team" };
            return out.child(wrap(t(cx, key)).flex_1().line_height(u(19.)).text_color(c(theme(cx).muted)));
        }
        let mut list = div().id("rooms").max_h(u(164.)).overflow_y_scroll().flex_none();
        for room in &rooms {
            list = list.child(self.draw_room(room, panel.room.as_ref() == Some(&room.id), cx));
        }
        let out = out.child(list).child(line(cx).my(u(10.)));
        match rooms.iter().find(|room| Some(&room.id) == panel.room.as_ref()) {
            Some(room) => out.child(self.draw_messages_of(room, panel, cx)).child(self.draw_composer(room, cx)),
            None => out.child(wrap(t(cx, "talk.choose")).text_color(c(theme(cx).muted))),
        }
    }

    fn draw_room(&self, room: &Room, chosen: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let new = room.unread > 0;
        let name = if room.to_all { tf(cx, "talk.everyone", &[("team", &room.name)]) } else { format!("@{}", room.name).into() };
        let count = new.then(|| tf(cx, "talk.new", &[("n", &room.unread.to_string())]));
        let said = count.as_ref().map_or(name.to_string(), |count| format!("{name}, {count}"));
        let id = room.id.clone();
        row(format!("room {}", room.id), chosen, cx)
            .aria_label(said)
            .h(u(30.))
            .child(icon(if room.to_all { "people" } else { "right" }, 14., c(if new { t_.accent } else { t_.muted })))
            .child(cut(name).flex_1().when(new, |d| d.font_weight(FontWeight::SEMIBOLD)))
            .children(count.map(|count| small(cx).flex_none().text_color(c(t_.accent)).child(wrap(count))))
            .on_click(cx.listener(move |this, _, window, cx| this.show_room(Some(id.clone()), window, cx)))
    }

    fn draw_messages_of(&self, room: &Room, panel: &TeamPanel, cx: &mut Context<Self>) -> Stateful<Div> {
        let all: Vec<&Message> = self.talks.messages.iter().filter(|m| m.room == room.id).collect();
        let shown = &all[all.len().saturating_sub(DRAWN)..];
        let list = div().id("messages").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.talks.scroll);
        if shown.is_empty() {
            let none = tf(cx, if room.to_all { "talk.none_team" } else { "talk.none" }, &[("who", &room.name)]);
            return list.child(wrap(none).line_height(u(19.)).text_color(c(theme(cx).muted)));
        }
        // What has just come is said to somebody who hears the screen.
        let last = shown.last().filter(|m| !m.mine).map(|m| format!("@{}: {}", m.login, m.text)).unwrap_or_default();
        let mut list = telling(list, last);
        for m in shown {
            list = list.child(self.draw_written(m, panel, cx));
        }
        list
    }

    fn draw_written(&self, m: &Message, panel: &TeamPanel, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let chosen = panel.chosen.as_ref() == Some(&m.id);
        let who = if m.mine { t(cx, "talk.you") } else { format!("@{}", m.login).into() };
        let head = div().flex().items_center().gap(u(8.)).child(cut(who.clone()).font_weight(FontWeight::SEMIBOLD));
        let head = head.child(small(cx).flex_1().child(cut(ago(m.at_ms, now_ms(), cx))));
        let more = t(cx, "talk.actions");
        let id = m.id.clone();
        let head = head.child(
            icon_button(SharedString::from(format!("more {}", m.id)), "menu", more, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_message(&id, cx))),
        );
        let state = self.state_of_message(m, cx);
        let id = m.id.clone();
        let part = div()
            .id(SharedString::from(m.id.clone()))
            .debug_selector(|| format!("message {}", m.id))
            .px(u(8.))
            .py(u(6.))
            .mb(u(4.))
            .rounded(u(5.))
            .when(chosen || m.unread, |d| d.bg(c(t_.select)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| this.choose_message(&id, cx)))
            .child(head)
            .child(wrap(m.text.clone()).line_height(u(19.)))
            .children(
                state.map(|(text, trouble)| small(cx).mt(u(3.)).when(trouble, |d| d.text_color(c(t_.warning))).child(wrap(text))),
            );
        let part = match self.called_by(m) {
            Some(command) => part.child(self.draw_called(m, command, "strip", cx)),
            None => part,
        };
        if chosen { part.child(self.draw_actions(m, panel.all_terminals, cx)) } else { part }
    }

    /// How far a message came, and whether that is worth a look.
    fn state_of_message(&self, m: &Message, cx: &gpui::App) -> Option<(SharedString, bool)> {
        if let Some(line) = self.mods.lines.iter().find(|line| line.message.as_ref() == Some(&m.id)) {
            let terminal = self.full_name(&line.terminal).unwrap_or_default();
            return Some((tf(cx, "talk.waits_agent", &[("terminal", &terminal)]), false));
        }
        if let Some(terminal) = self.talks.given.terminal(&m.id) {
            return Some((tf(cx, "talk.given", &[("terminal", terminal)]), false));
        }
        if !m.mine {
            return None;
        }
        match &m.state {
            TalkState::Sending => Some((t(cx, "talk.sending"), false)),
            TalkState::GivenUp => Some((tf(cx, "talk.given_up", &[("who", &self.people_called(&m.waits_for, cx))]), true)),
            TalkState::Refused(_) => Some((t(cx, "talk.refused"), true)),
            TalkState::Sent if m.waits_for.is_empty() => None,
            TalkState::Sent => Some((tf(cx, "talk.waits_for", &[("who", &self.people_called(&m.waits_for, cx))]), false)),
        }
    }

    fn people_called(&self, accounts: &[String], cx: &gpui::App) -> String {
        let people = self.desk.people();
        let name = |id: &String| people.iter().find(|p| p.account == *id).map(|p| format!("@{}", p.login));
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
        div().mt(u(8.)).pl(u(10.)).border_l_2().border_color(c(t_.accent)).child(words).child(buttons)
    }

    fn draw_actions(&self, m: &Message, all: bool, cx: &mut Context<Self>) -> Div {
        let mut buttons = div().mt(u(8.)).flex().flex_wrap().gap(u(8.));
        if self.waits_for_agent(&m.id) {
            let id = m.id.clone();
            let back = button("message-back", t(cx, "talk.take_back"), Kind::Plain, cx);
            return buttons.child(back.on_click(cx.listener(move |this, _, _, cx| this.take_message_back(&id, cx))));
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
        let text = m.text.clone();
        let copy = button("message-copy", t(cx, "talk.copy"), Kind::Plain, cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            this.say(t(cx, "team.copied"), None, false, cx);
        }));
        let buttons = buttons.child(copy);
        let none = agents.is_empty().then(|| small(cx).mt(u(6.)).child(wrap(t(cx, "talk.no_agents"))));
        div().child(buttons).children(none)
    }

    fn draw_composer(&self, room: &Room, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let out = div().flex_none().mt(u(10.));
        if let Carried::No(why) = self.carried() {
            let sign = div().pt(u(1.)).child(icon("sign-waiting", 14., c(t_.warning)));
            let words = wrap(t(cx, why)).flex_1().line_height(u(18.)).text_color(c(t_.muted));
            return out.child(div().flex().gap(u(8.)).child(sign).child(words));
        }
        let Some(field) = self.talks.begun.get(&room.id) else { return out };
        let text = field.read(cx).text().trim().to_owned();
        let long = (text.chars().count() > FITS).then(|| {
            let whole = div().id("whole").max_h(u(120.)).overflow_y_scroll().mb(u(6.)).p(u(8.)).rounded(u(5.)).bg(c(t_.screen));
            whole.child(wrap(text.clone()).line_height(u(18.)))
        });
        let frame = div().h(u(34.)).flex_1().min_w_0().px(u(10.)).flex().items_center().bg(c(t_.screen));
        let frame = frame.border_1().border_color(c(t_.accent)).rounded(u(5.)).child(field.clone());
        let send = button("send-message", t(cx, "talk.send"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.send_message(window, cx)));
        let passes = small(cx).mt(u(6.)).child(wrap(t(cx, "talk.passes")));
        out.children(long).child(div().flex().items_center().gap(u(8.)).child(frame).child(send)).child(passes)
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
        let card = card.child(wrap(title.clone()).font_weight(FontWeight::SEMIBOLD)).child(text);
        Some((card.child(self.draw_called(m, command, "card", cx)), title))
    }

    // ---- the commands ----

    fn draw_commands(&self, form: &CommandForm, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let room = self.panel_room();
        let back = button("commands-back", t(cx, "talk.back"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.show_room(room.clone(), window, cx)));
        let about = wrap(t(cx, "talk.commands_what")).line_height(u(19.)).text_color(c(t_.muted));
        let mut out = div().id("commands").size_full().overflow_y_scroll();
        out = out.child(self.draw_title(t(cx, "talk.commands"), cx)).child(div().flex().mb(u(12.)).child(back)).child(about);
        for command in &self.settings.commands {
            out = out.child(self.draw_command(command, cx));
        }
        out = out.child(line(cx).my(u(14.)));
        let title = t(cx, if form.old.is_some() { "talk.change" } else { "talk.make" });
        out = out.child(div().mb(u(8.)).font_weight(gpui::FontWeight::SEMIBOLD).child(title));
        let frame = |field: &gpui::Entity<super::field::Field>| {
            let frame = div().h(u(34.)).px(u(10.)).mt(u(4.)).mb(u(10.)).flex().items_center().bg(c(t_.screen));
            frame.border_1().border_color(c(t_.border)).rounded(u(5.)).child(field.clone())
        };
        out = out.child(wrap(t(cx, "talk.command_name"))).child(frame(&form.name));
        out = out.child(wrap(t(cx, "talk.command_file"))).child(frame(&form.skill));
        out = out.child(wrap(t(cx, "talk.command_to"))).child(self.draw_targets(form, cx));
        let wrong = form.wrong.clone().map(|text| wrap(text).mt(u(8.)).text_color(c(t_.danger)));
        let save = button("command-save", t(cx, "talk.save"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.save_command(window, cx)));
        out.children(wrong).child(div().mt(u(12.)).flex().child(save))
    }

    fn panel_room(&self) -> Option<String> {
        match &self.overlay {
            Some(super::overlay::Overlay::Team(panel)) => panel.room.clone(),
            _ => None,
        }
    }

    fn draw_command(&self, command: &TeamCommand, cx: &mut Context<Self>) -> Div {
        let to = match &command.to {
            Some(to) => SharedString::from(to.name.clone()),
            None => t(cx, "talk.in_front"),
        };
        let there = command.skill.is_file();
        let file = command.skill.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let what = if there { format!("{file} · {to}").into() } else { tf(cx, "talk.no_file", &[("command", &command.name)]) };
        let words = div().flex_1().min_w(u(120.)).child(cut(format!("/{}", command.name)).font_weight(FontWeight::SEMIBOLD));
        let words = words.child(small(cx).when(!there, |d| d.text_color(c(theme(cx).warning))).child(wrap(what)));
        let id = |what: &str| SharedString::from(format!("{what} {}", command.name));
        let (name, skill, gone) = (command.name.clone(), command.skill.clone(), command.name.clone());
        let open = there.then(|| {
            button(id("open"), t(cx, "talk.open_file"), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.open_skill(&skill, cx)))
        });
        let change = button(id("change"), t(cx, "talk.change_it"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.open_command(Some(&name), window, cx)));
        let remove = button(id("remove"), t(cx, "talk.remove"), Kind::Plain, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.forget_command(&gone, window, cx)));
        div().mt(u(12.)).flex().flex_wrap().items_center().gap(u(8.)).child(words).children(open).child(change).child(remove)
    }

    /// The terminal in front, or one of those with an agent now.
    fn draw_targets(&self, form: &CommandForm, cx: &mut Context<Self>) -> Div {
        let mut places = vec![None];
        // The one it had may not be open now.
        places.extend(form.to.clone().map(Some));
        for place in self.with_agents().iter().filter_map(|id| self.place_of(id)).map(Some) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        let mut out = div().mt(u(4.));
        for (n, place) in places.into_iter().enumerate() {
            let chosen = place == form.to;
            let terminal =
                place.as_ref().and_then(|p| self.terminals.iter().find(|t| t.project == p.project && t.name == p.name));
            let name = match &place {
                None => t(cx, "talk.in_front"),
                Some(place) => terminal.map_or(place.name.clone(), |t| t.full_name()).into(),
            };
            let mark = terminal.map(|t| sign(t.mark, 14., cx));
            let row = row(format!("target {n}"), chosen, cx).aria_label(name.clone()).h(u(30.)).children(mark);
            out = out.child(row.child(cut(name).flex_1()).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(TeamPanel { commands: Some(form), .. }) = this.team_panel() {
                    form.to = place.clone();
                }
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
