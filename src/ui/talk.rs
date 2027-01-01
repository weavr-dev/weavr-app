//! Messages between people of a team: what is known of them, sending, and giving one to an
//! agent (`conversation-4`). The service keeps the messages; nothing goes to an agent before
//! its owner presses, unless they let that command run by itself (`conversation-8`).
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{Context, Entity, FocusHandle, KeyDownEvent, ScrollHandle, SharedString, Window, prelude::*};
use weavr_app_model::offer::{self, Offer};
use weavr_app_model::sealed;
use weavr_app_model::settings::Settings;
use weavr_app_model::talk::{
    AN_HOUR, Given, LONGEST, MOST_SHOWN, Message, Person, Place, Room, TeamCommand, called, command_name, messages, own_names,
    quoted, rooms, shown_names,
};
use weavr_client::Request;

use super::clips::To;
use super::field::{Field, FieldEvent};
use super::overlay::Overlay;
use super::picked::Picked;
use super::sealed_view::Chosen;
use super::shell::{Service, Shell, in_front, now_ms, refusal};
use super::stops::{Stops, go_to, page};
use super::style::{t, tf};
use super::unsent::write_whole;
use super::writing::Writing;

/// From this contract on the service tells teammates the names of commands.
pub const TELLS_NAMES: u32 = 15;
/// From this contract on it has those that teammates do not see, too, for one's own phone.
pub const TELLS_OWN: u32 = 22;

/// What is open among the messages of the team.
#[derive(Default)]
pub struct TeamPanel {
    /// The room that is open; `None`: the list of them.
    pub room: Option<String>,
    /// The message whose actions are shown, and whether all terminals are among them.
    pub chosen: Option<String>,
    pub all_terminals: bool,
    /// The team commands, instead of the messages.
    pub commands: Option<CommandForm>,
    pub writing: Writing,
}

/// A command that is made or changed.
pub struct CommandForm {
    /// The list of them stands there, and not the fields.
    pub is_list: bool,
    /// The one that is changed.
    pub old: Option<String>,
    pub name: Entity<Field>,
    pub skill: Entity<Field>,
    pub to: Option<Place>,
    /// Teammates see its name.
    pub shown: bool,
    pub by_itself: bool,
    pub wrong: Option<SharedString>,
}

pub struct Talks {
    /// What is open among them, wherever they stand. Read through `open_panel`.
    pub panel: TeamPanel,
    pub messages: Vec<Message>,
    /// The commands that somebody gave to a team, from the same messages.
    pub offers: Vec<Offer>,
    revision: Option<u64>,
    /// What was begun in each room.
    pub begun: HashMap<String, Entity<Field>>,
    /// The name under which the person of a room was shown when that was begun.
    pub begun_to: HashMap<String, String>,
    pub given: Given,
    /// The text that is chosen in a message.
    pub picked: Option<Picked>,
    pub scroll: ScrollHandle,
    /// All of what is drawn while they stand beside the terminals, and their keyboard there.
    pub beside: ScrollHandle,
    pub place: FocusHandle,
    /// They were among the parts of the window when it was drawn last.
    pub is_part: bool,
    pub rooms_scroll: ScrollHandle,
    /// The people of other teams than the one that is worked with, by team.
    pub people: HashMap<String, Vec<Person>>,
    pub told: Option<ToldNames>,
    /// What the rooms say about computers (`conversation-10`), and which of it was gone on to.
    pub lines: Vec<sealed::Line>,
    pub line: Option<Chosen>,
    /// The computer whose confirmation is on its way.
    pub confirming: Option<String>,
}

/// The names of commands that the service was told, and as whom.
#[derive(Debug, PartialEq, Eq)]
pub struct ToldNames {
    account: String,
    device: String,
    /// What teammates see.
    shown: Vec<String>,
    /// All of them, for one's own phone. None for a service that does not know what to do with them.
    own: Vec<String>,
}

/// The file of what was given to agents, beside that of the settings.
pub fn given_file(settings: &Path) -> PathBuf {
    let name = settings.file_stem().unwrap_or_default().to_string_lossy();
    settings.with_file_name(format!("{name}-given.json"))
}

impl Talks {
    /// What somebody else reads: nothing of it is for another account.
    pub fn forget_account(&mut self) {
        (self.messages, self.offers, self.revision) = (Vec::new(), Vec::new(), None);
        (self.lines, self.line, self.confirming) = (Vec::new(), None, None);
        self.people.clear();
        self.picked = None;
    }

    pub fn new(settings: &Path, cx: &gpui::App) -> Talks {
        let given = std::fs::read_to_string(given_file(settings));
        Talks {
            panel: TeamPanel::default(),
            messages: Vec::new(),
            offers: Vec::new(),
            revision: None,
            begun: HashMap::new(),
            begun_to: HashMap::new(),
            given: given.map(|text| Given::read(&text)).unwrap_or_default(),
            picked: None,
            scroll: ScrollHandle::default(),
            beside: ScrollHandle::default(),
            place: cx.focus_handle(),
            is_part: false,
            rooms_scroll: ScrollHandle::default(),
            people: HashMap::new(),
            told: None,
            lines: Vec::new(),
            line: None,
            confirming: None,
        }
    }
}

/// Whether messages can be sent now, and if not, the text that says why.
pub enum Carried {
    Yes,
    No(&'static str),
}

impl Shell {
    /// Where the instructions are kept that were written here.
    pub fn skills_folder(&self) -> Option<PathBuf> {
        self.settings_file.parent().map(|folder| folder.join("team-commands"))
    }

    fn save_given(&self) -> bool {
        write_whole(&given_file(&self.settings_file), &self.talks.given.write()).is_ok()
    }

    pub fn me(&self) -> Option<(&str, &str)> {
        self.look.account.as_ref().map(|a| (a.account_id.as_str(), a.login.as_str()))
    }

    /// Every login that means this person in a message: teammates may know them by another one.
    pub fn own_logins(&self) -> Option<Vec<&str>> {
        let others = self.look.talk.iter().flat_map(|talk| &talk.own_logins).map(String::as_str);
        self.me().map(|(_, me)| std::iter::once(me).chain(others).collect())
    }

    pub fn rooms(&self) -> Vec<Room> {
        let Some((me, _)) = self.me() else { return Vec::new() };
        let active = self.desk.team().map(|t| t.id.as_str()).unwrap_or_default();
        rooms(self.desk.teams(), active, self.desk.people(), self.desk.unknown(), me, &self.talks.messages)
    }

    pub fn unread_messages(&self) -> usize {
        self.talks.messages.iter().filter(|m| offer::is_news(m)).count()
    }

    pub fn carried(&self) -> Carried {
        match (&self.look.talk, &self.look.link) {
            (None, _) => Carried::No("talk.older_service"),
            (Some(talk), _) if talk.carried == Some(false) => Carried::No("talk.older_server"),
            (_, Some(weavr_client::LinkState::Connected { .. })) => Carried::Yes,
            _ => Carried::No("talk.not_linked"),
        }
    }

    // ---- what comes in ----

    pub fn on_talk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(talk) = self.look.talk.as_ref().filter(|_| self.logged_in()) else {
            return self.talks.forget_account();
        };
        if self.talks.revision == Some(talk.revision) {
            return;
        }
        let new = messages(talk.messages.as_deref().unwrap_or_default());
        self.talks.lines = sealed::lines(talk.lines.as_deref().unwrap_or_default());
        let first = self.talks.revision.replace(talk.revision).is_none();
        if first {
            // Their rooms have names only then.
            self.load_team(window, cx);
        }
        self.load_computers(window, cx);
        self.talks.given.name_writers(&new);
        self.talks.offers = offer::offers(&new);
        let before = std::mem::replace(&mut self.talks.messages, new);
        let new = |m: &&Message| !before.iter().any(|b| m.is_same(b));
        let news: Vec<Message> = self.talks.messages.iter().filter(new).cloned().collect();
        // What came before the window did waits for its owner.
        for m in news.iter().filter(|_| !first) {
            self.run_alone(m, cx);
        }
        let news = news.into_iter().filter(|m| m.unread);
        self.read_room(window, cx);
        // What came before the window did is only marked.
        for m in news.filter(|_| !first) {
            if in_front(window) && self.sees_messages(window) && self.open_room() == Some(m.room.as_str()) {
                self.talks.scroll.scroll_to_bottom();
                continue;
            }
            // An offer is told once, not with each of its messages.
            if offer::is_news(&m) {
                self.tell_message(&m, window, cx);
            }
        }
        if first || self.talks.messages.last().is_some_and(|m| m.mine) {
            self.talks.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    /// Who, never what (WR-UI-09).
    fn tell_message(&mut self, m: &Message, window: &mut Window, cx: &mut Context<Self>) {
        let team = self.desk.teams().iter().find(|t| t.id == m.team).map(|t| t.name.clone()).unwrap_or_default();
        let key = match (m.to_all(), m.not_locked) {
            (true, false) => "told.wrote_team",
            (false, false) => "told.wrote",
            (true, true) => "told.wrote_team_open",
            (false, true) => "told.wrote_open",
        };
        let text = tf(cx, key, &[("who", &m.login), ("team", &team)]);
        if in_front(window) {
            // The card says it already.
            if self.settings.messages && self.called_card().is_none_or(|(called, _)| called.id != m.id) {
                self.say(text, Some(m.id.clone()), false, cx);
            }
        } else if self.settings.tell_questions {
            self.notify_windows(&m.id, text, window, cx);
        }
    }

    pub fn open_room(&self) -> Option<&str> {
        self.open_panel().filter(|panel| panel.commands.is_none())?.room.as_deref()
    }

    /// What is in front of a person is read.
    pub fn read_room(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !in_front(window) || !self.sees_messages(window) {
            return;
        }
        let Some(room) = self.open_room().map(str::to_owned) else { return };
        let unread = self.talks.messages.iter_mut().filter(|m| m.room == room && m.unread);
        if unread.map(|m| m.unread = false).count() > 0 {
            self.try_ask(Request::TalkRead { room }, window, cx, |_, _, _, _| {});
        }
    }

    // ---- the panel ----

    pub fn open_team(&mut self, room: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.logged_in() {
            return self.open_settings_page(super::overlay::Page::Team, window, cx);
        }
        // At a side what is open in them stays, if nothing new is elsewhere. A command that somebody
        // is making stays in any case.
        let stays = self.open_panel().filter(|_| room.is_none() && self.talk_part().is_some());
        let making = stays.and_then(|panel| panel.commands.as_ref()).map(|form| form.name.read(cx).focus.clone());
        let open = stays.and_then(|panel| panel.room.clone());
        let room = room.or_else(|| self.new_room()).or(open).or_else(|| self.room_to_open());
        self.load_team(window, cx);
        if self.settings.talk_side.is_some() && self.settings.talk_hidden {
            self.set(window, cx, |s| s.talk_hidden = false);
        }
        if let Some(name) = making {
            self.show_messages(window, cx);
            return window.focus(&name, cx);
        }
        self.show_room(room, window, cx);
    }

    pub fn new_room(&self) -> Option<String> {
        self.talks.messages.iter().rev().find(|m| m.unread).map(|m| m.room.clone())
    }

    /// One with something new, or else that of the team.
    pub fn room_to_open(&self) -> Option<String> {
        self.new_room().or_else(|| self.desk.team().map(|t| t.id.clone()))
    }

    /// From a notification or a message to where it stands.
    pub fn open_if_message(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let room = self.talks.messages.iter().find(|m| m.id == id).map(|m| m.room.clone());
        let is = room.is_some();
        if is {
            self.open_team(room, window, cx);
        }
        is
    }

    /// The person goes to this room, wherever the messages stand.
    pub fn show_room(&mut self, room: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.enter_room(room.clone(), window, cx);
        self.show_messages(window, cx);
        self.read_room(window, cx);
        self.go_to_field(window, cx);
    }

    /// Whoever comes to an open room writes there.
    pub fn go_to_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.open_room().map(str::to_owned);
        let writes =
            matches!(self.carried(), Carried::Yes) && !self.rooms().iter().any(|r| Some(&r.id) == room.as_ref() && r.is_unknown);
        if let Some(room) = room.filter(|_| writes) {
            let field = self.message_field(&room, window, cx);
            window.focus(&field.read(cx).focus.clone(), cx);
        }
    }

    /// Opens it among them. Whether they are seen, and where the keyboard is, stays.
    pub fn enter_room(&mut self, room: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.talks.scroll.scroll_to_bottom();
        if let Some(team) = self.rooms().into_iter().find(|r| Some(&r.id) == room.as_ref()).map(|r| r.team) {
            self.know_people_of(&team, window, cx);
        }
        if let Some(room) = &room {
            self.message_field(room, window, cx);
        }
        self.talks.panel = TeamPanel { room, ..TeamPanel::default() };
    }

    /// Nothing while the messages are closed: what was open then is not open any more. At a side they
    /// stay open, small ones too.
    pub fn open_panel(&self) -> Option<&TeamPanel> {
        (matches!(self.overlay, Some(Overlay::Team)) || self.talk_part().is_some()).then_some(&self.talks.panel)
    }

    pub fn team_panel(&mut self) -> Option<&mut TeamPanel> {
        self.open_panel().is_some().then_some(&mut self.talks.panel)
    }

    pub fn message_field(&mut self, room: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<Field> {
        if let Some(field) = self.talks.begun.get(room) {
            return field.clone();
        }
        let begun = self.unsent.messages.get(room).cloned().unwrap_or_default();
        let field = cx.new(|cx| Field::of_rows(t(cx, "talk.label"), t(cx, "talk.hint"), &begun, cx).hands_on());
        self.hear_unsent(&field, cx);
        let hears = cx.subscribe_in(&field, window, |this, field, event: &FieldEvent, window, cx| match event {
            FieldEvent::Changed => this.on_written(field, cx),
            FieldEvent::Clip(clip) => this.on_clip(To::People(field.clone()), clip, window, cx),
        });
        hears.detach();
        self.talks.begun.insert(room.to_owned(), field.clone());
        if !begun.is_empty() {
            self.name_again(room);
        }
        field
    }

    /// What is written there from now on is for whoever the room shows now.
    fn name_again(&mut self, room: &str) {
        let name = self.rooms().into_iter().find(|r| r.id == room && !r.to_all).map(|r| r.name);
        match name {
            Some(name) => drop(self.talks.begun_to.insert(room.to_owned(), name)),
            None => drop(self.talks.begun_to.remove(room)),
        }
    }

    /// A text was begun, or taken away: the name of its room counts from the first letter on.
    pub fn note_name(&mut self, field: &Entity<Field>, cx: &gpui::App) {
        let Some(room) = self.talks.begun.iter().find(|(_, one)| *one == field).map(|(room, _)| room.clone()) else { return };
        if field.read(cx).text().is_empty() {
            self.talks.begun_to.remove(&room);
        } else if !self.talks.begun_to.contains_key(&room) {
            self.name_again(&room);
        }
    }

    pub fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.open_room().map(str::to_owned) else { return };
        let Some(room) = self.rooms().into_iter().find(|r| r.id == id && !r.is_unknown) else { return };
        let Some(field) = self.talks.begun.get(&id).cloned() else { return };
        let text = field.read(cx).text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        if text.len() > LONGEST {
            return self.say(t(cx, "refused.message_long"), None, true, cx);
        }
        // The service refuses it if somebody else is known there by now.
        let login = (!room.to_all).then(|| self.talks.begun_to.get(&id).unwrap_or(&room.name).clone());
        let seen = login.clone();
        self.talks.begun_to.remove(&id);
        // Enter again does not send it twice, and a refusal brings it back.
        field.update(cx, |field, cx| field.set("", cx));
        let request = Request::TalkSend { team: room.team, to: (!room.to_all).then_some(room.id), login, text: text.clone() };
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            if let Err(code) = reply {
                if field.read(cx).text().is_empty() {
                    field.update(cx, |field, cx| field.set(&text, cx));
                    match (seen, code == "other_person") {
                        (Some(seen), false) => drop(this.talks.begun_to.insert(id.clone(), seen)),
                        // Whoever sends it again was told to look, and the name of now stands there.
                        _ => this.name_again(&id),
                    }
                }
                this.say_refusal(&code, cx);
            }
        });
    }

    /// A key while the keyboard is in the messages, over the terminals or beside them.
    pub fn messages_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            // Beside the terminals they stay open.
            if !self.close_offered(window, cx) {
                self.focus_terminal(window, cx);
            }
            return true;
        }
        if self.writing_key(ev, window, cx) {
            return true;
        }
        if matches!(key, "pageup" | "pagedown") {
            let whole = if self.overlay.is_some() { &cx.global::<Stops>().scroll } else { &self.talks.beside };
            page(if self.open_room().is_some() { &self.talks.scroll } else { whole }, key == "pagedown");
            cx.notify();
            return true;
        }
        self.team_key(ev, window, cx)
    }

    /// Enter, while the keyboard is in one of the panel's fields. With Shift it begins a row, which
    /// is the field's to do, and a key that stays down sends nothing.
    fn team_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.open_panel() else { return false };
        if ev.keystroke.key != "enter" || ev.keystroke.modifiers.shift {
            return false;
        }
        if ev.is_held {
            return true;
        }
        if let Some(form) = &panel.commands {
            let fields = [&form.name, &form.skill];
            let typed = fields.iter().any(|field| field.read(cx).focus.is_focused(window));
            if typed {
                self.save_command(window, cx);
            }
            return typed;
        }
        let Some(field) = self.writes_in(window, cx) else { return false };
        // What an input method is still making is not written yet.
        if !field.read(cx).is_marked() {
            self.send_message(window, cx);
        }
        true
    }

    // ---- to an agent ----

    /// The command a message calls here, unless it was given away or put aside.
    pub fn called_by(&self, m: &Message) -> Option<&TeamCommand> {
        let done = self.talks.given.terminal(&m.id).is_some() || self.talks.given.is_aside(&m.id) || self.waits_for_agent(&m.id);
        called(m, &self.own_logins()?, &self.settings.commands).filter(|_| !done)
    }

    /// The newest unread message with a command, for the card over the terminals.
    pub fn called_card(&self) -> Option<(&Message, &TeamCommand)> {
        let unread = self.talks.messages.iter().rev().filter(|m| m.unread);
        unread.filter_map(|m| Some((m, self.called_by(m)?))).next()
    }

    /// The card about it for whoever hears the screen.
    pub fn called_words(&self, cx: &gpui::App) -> Option<SharedString> {
        let (m, command) = self.called_card()?;
        let title = tf(cx, "talk.card_title", &[("who", &m.login), ("command", &command.name)]);
        Some(if m.not_locked { format!("{title}, {}", t(cx, "sealed.mark")).into() } else { title })
    }

    /// The terminal in front, if an agent is open in it.
    pub fn agent_in_front(&self) -> Option<String> {
        self.current().filter(|id| self.has_agent(id))
    }

    fn has_agent(&self, id: &str) -> bool {
        self.terminal(id).is_some_and(|t| t.agent.is_some())
    }

    /// Terminals with an agent, the one in front first.
    pub fn with_agents(&self) -> Vec<String> {
        let front = self.agent_in_front();
        let mut all: Vec<String> = self.terminals.iter().filter(|t| t.agent.is_some()).map(|t| t.id.clone()).collect();
        all.sort_by_key(|id| Some(id) != front.as_ref());
        all
    }

    pub fn place_of(&self, id: &str) -> Option<Place> {
        self.terminal(id).map(|t| Place { project: t.project.clone(), name: t.name.clone() })
    }

    /// Where a command goes now, or the text that says why nowhere.
    pub fn target_of(&self, command: &TeamCommand) -> Result<String, &'static str> {
        let Some(to) = &command.to else { return self.agent_in_front().ok_or("talk.none_in_front") };
        let there = self.terminals.iter().find(|t| t.project == to.project && t.name == to.name);
        let there = there.ok_or("talk.not_open")?;
        there.agent.as_ref().map(|_| there.id.clone()).ok_or("talk.no_agent_there")
    }

    /// The one line an agent gets: Weavr's words, and the message only between quotation marks.
    pub fn line_of(&self, m: &Message, command: Option<&TeamCommand>, cx: &gpui::App) -> SharedString {
        let text = quoted(&m.text);
        let who = quoted(&m.login);
        match command {
            // Whose instructions they are is said, for they are followed.
            Some(TeamCommand { name, skill, from: Some(from), .. }) => {
                let key = if m.mine { "offer.line_own" } else { "offer.line" };
                let (file, maker) = (skill.display().to_string(), quoted(&from.login));
                tf(cx, key, &[("who", &who), ("command", name), ("maker", &maker), ("file", &file), ("text", &text)])
            }
            Some(command) => {
                let key = if m.mine { "talk.line_skill_own" } else { "talk.line_skill" };
                let file = command.skill.display().to_string();
                tf(cx, key, &[("who", &who), ("command", &command.name), ("file", &file), ("text", &text)])
            }
            None => tf(cx, if m.mine { "talk.line_own" } else { "talk.line" }, &[("who", &who), ("text", &text)]),
        }
    }

    pub fn waits_for_agent(&self, message: &str) -> bool {
        self.mods.lines.iter().any(|line| line.message.as_deref() == Some(message))
    }

    /// A message whose command its owner lets run by itself goes without a press, if it may now.
    fn run_alone(&mut self, m: &Message, cx: &mut Context<Self>) {
        let Some(command) = self.called_by(m).filter(|command| command.goes_alone() && m.may_run_alone()) else { return };
        let Ok(terminal) = self.target_of(command) else { return };
        let line = self.line_of(m, Some(command), cx).to_string();
        self.put_message_alone(&m.id, &terminal, line, cx);
    }

    /// Whether this line still is what its owner let go: they may have turned it off or changed the
    /// command since.
    pub fn goes_alone(&self, message: &str, terminal: &str, line: &str, cx: &gpui::App) -> bool {
        let Some(m) = self.talks.messages.iter().find(|m| m.id == message && m.may_run_alone()) else { return false };
        let command = self.own_logins().and_then(|me| called(m, &me, &self.settings.commands));
        command.filter(|command| command.goes_alone() && command.skill.is_file()).is_some_and(|command| {
            self.target_of(command).is_ok_and(|there| there == terminal) && self.line_of(m, Some(command), cx) == line
        })
    }

    /// Writes down that this one goes now without a press. Whether it may: not beyond the limit, and
    /// nothing goes that its owner could not read about afterwards.
    pub fn note_alone(&mut self, message: &str, terminal: &str, cx: &mut Context<Self>) -> bool {
        if self.talks.given.are_enough(now_ms()) {
            if self.is_new_in_hour("", "talk.enough", cx) {
                self.say(tf(cx, "talk.enough", &[("count", &AN_HOUR.to_string())]), None, false, cx);
            }
            return false;
        }
        let (before, name) = (self.talks.given.clone(), self.full_name(terminal).unwrap_or_default());
        self.talks.given.went_alone(message, &name, now_ms());
        let is_noted = self.save_given();
        if !is_noted {
            self.talks.given = before;
        }
        is_noted
    }

    /// The person gave this message to the agent in `terminal`.
    pub fn give_message(&mut self, id: &str, terminal: &str, with_command: bool, cx: &mut Context<Self>) {
        let Some(m) = self.talks.messages.iter().find(|m| m.id == id).cloned() else { return };
        // An offer is read in its window and is work for nobody.
        if self.waits_for_agent(id) || !self.has_agent(terminal) || offer::part(&m).is_some() {
            return;
        }
        let command = self.called_by(&m).filter(|_| with_command).cloned();
        if let Some(command) = &command
            && !command.skill.is_file()
        {
            return self.say(no_file(command, cx), None, true, cx);
        }
        // From now on commands from the computer that wrote it may run by themselves. One that the
        // service did not hear of is asked about once more, and nothing else comes of it.
        if command.is_some() && m.may_run.is_some() {
            let request = Request::TalkGiven { message: m.sent_id.clone(), account: m.account.clone() };
            drop(self.link.ask(request));
        }
        let line = self.line_of(&m, command.as_ref(), cx).to_string();
        self.put_message(id, terminal, line, cx);
        if let Some(panel) = self.team_panel() {
            (panel.chosen, panel.all_terminals) = (None, false);
        }
        self.type_lines(cx);
        cx.notify();
    }

    pub fn take_message_back(&mut self, id: &str, cx: &mut Context<Self>) {
        self.mods.lines.retain(|line| line.message.as_deref() != Some(id));
        cx.notify();
    }

    pub fn put_message_aside(&mut self, id: &str, cx: &mut Context<Self>) {
        self.talks.given.put_aside(id);
        self.save_given();
        cx.notify();
    }

    /// What came of a message that was given to an agent.
    pub fn on_given(&mut self, id: &str, terminal: &str, went: bool, cx: &mut Context<Self>) {
        let name = self.full_name(terminal).unwrap_or_default();
        if went && self.talks.given.is_alone(id) {
            // It is written down already.
            let m = self.talks.messages.iter().find(|m| m.id == id);
            let command = m.and_then(|m| Some((m, called(m, &self.own_logins()?, &self.settings.commands)?)));
            if let Some((m, command)) = command {
                let about = [("who", m.login.as_str()), ("command", &command.name), ("terminal", &name)];
                self.say(tf(cx, "talk.went_alone", &about), Some(terminal.to_owned()), false, cx);
            }
        } else if went {
            self.talks.given.went(id, &name);
            self.save_given();
            self.say(tf(cx, "talk.went", &[("terminal", &name)]), Some(terminal.to_owned()), false, cx);
        } else {
            self.say(tf(cx, "talk.went_not", &[("terminal", &name)]), Some(id.to_owned()), true, cx);
        }
    }

    // ---- the commands ----

    /// The commands. The fields only for the first one: under a list nobody would see them.
    pub fn open_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_command(None, window, cx);
        let is_list = !self.settings.commands.is_empty();
        if let Some(TeamPanel { commands: Some(form), .. }) = self.team_panel().filter(|_| is_list) {
            form.is_list = true;
            go_to("command-new".into(), window, cx);
        }
    }

    /// The fields for one of them, or for a new one.
    pub fn open_command(&mut self, name: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let old = name.and_then(|name| self.settings.commands.iter().find(|c| c.name == name)).cloned();
        // What a teammate wrote is not changed here.
        if let Some(TeamCommand { name, from: Some(_), .. }) = &old {
            return self.open_accepted(name, window, cx);
        }
        let (typed, file) = old.as_ref().map(|c| (c.name.clone(), c.skill.display().to_string())).unwrap_or_default();
        let name = cx.new(|cx| Field::new(t(cx, "talk.command_name"), "review".into(), &typed, false, cx));
        let skill = cx.new(|cx| Field::new(t(cx, "talk.command_file"), t(cx, "talk.command_file_hint"), &file, false, cx));
        let focus = name.read(cx).focus.clone();
        let shown = old.as_ref().is_none_or(|c| c.shown);
        let by_itself = old.as_ref().is_some_and(TeamCommand::goes_alone);
        let form = CommandForm {
            is_list: false,
            old: old.as_ref().map(|c| c.name.clone()),
            name,
            skill,
            to: old.and_then(|c| c.to),
            shown,
            by_itself,
            wrong: None,
        };
        let room = self.team_panel().and_then(|panel| panel.room.clone());
        self.talks.panel = TeamPanel { room, commands: Some(form), ..TeamPanel::default() };
        self.show_messages(window, cx);
        window.focus(&focus, cx);
    }

    pub fn save_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.skills_folder();
        let Some(TeamPanel { commands: Some(form), .. }) = self.open_panel() else { return };
        let (old, to, shown) = (form.old.clone(), form.to.clone(), form.shown);
        let by_itself = form.by_itself && to.is_some();
        let file = form.skill.read(cx).text().trim().trim_matches('"').to_owned();
        let name = command_name(form.name.read(cx).text());
        let taken = |name: &String| {
            let same = |c: &&TeamCommand| c.name.eq_ignore_ascii_case(name) && Some(&c.name) != old.as_ref();
            self.settings.commands.iter().any(|c| same(&c))
        };
        let made = match (name, file.is_empty()) {
            (None, _) => Err("talk.wrong_name"),
            (Some(name), _) if taken(&name) => Err("talk.name_taken"),
            _ if shown && self.shows_most(old.as_deref()) => Err("talk.too_many_shown"),
            (Some(name), true) => write_template(folder, &name, cx).map(|file| (name, file, true)),
            (Some(name), false) => {
                let file = PathBuf::from(file);
                let there = file.is_absolute() && file.is_file() && is_text(&file);
                if there { Ok((name, file, false)) } else { Err("talk.wrong_file") }
            }
        };
        let (name, skill, new) = match made {
            Ok(made) => made,
            Err(why) => {
                let why = t(cx, why);
                if let Some(TeamPanel { commands: Some(form), .. }) = self.team_panel() {
                    form.wrong = Some(why);
                }
                return cx.notify();
            }
        };
        let command = TeamCommand { name, skill: skill.clone(), to, shown, by_itself, from: None };
        self.change_commands(window, cx, |s| {
            s.commands.retain(|c| Some(&c.name) != old.as_ref());
            s.commands.push(command);
            s.commands.sort_by_key(|c| c.name.to_lowercase());
        });
        if new {
            self.open_skill(&skill, cx);
        }
        self.open_commands(window, cx);
    }

    pub fn change_commands(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.set(window, cx, change);
        self.tell_names(window, cx);
    }

    /// Whether teammates see its name.
    pub fn show_command(&mut self, name: &str, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        if shown && self.shows_most(Some(name)) {
            return self.say(t(cx, "talk.too_many_shown"), None, true, cx);
        }
        self.change_commands(window, cx, |s| {
            s.commands.iter_mut().filter(|c| c.name == name).for_each(|c| c.shown = shown);
        });
    }

    /// Whether a command goes to the agent without a press.
    pub fn let_run(&mut self, name: &str, by_itself: bool, window: &mut Window, cx: &mut Context<Self>) {
        let of = |c: &TeamCommand| c.name == name;
        if by_itself && self.settings.commands.iter().any(|c| of(c) && c.from.is_some()) {
            return;
        }
        if by_itself && self.settings.commands.iter().any(|c| of(c) && c.to.is_none()) {
            return self.say(t(cx, "talk.alone_where"), None, true, cx);
        }
        self.set(window, cx, |s| s.commands.iter_mut().filter(|c| of(c)).for_each(|c| c.by_itself = by_itself));
    }

    /// Whether there is no room for another name beside those shown, `but` one.
    pub fn shows_most(&self, but: Option<&str>) -> bool {
        let others = self.settings.commands.iter().filter(|c| c.shown && Some(c.name.as_str()) != but);
        others.count() >= MOST_SHOWN
    }

    /// Says to the service which names teammates may see, and all of them for one's own phone. It
    /// tells them by itself from then on, but has to hear it anew after it started and for another
    /// account.
    pub fn tell_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let knows = matches!(self.service, Service::Up) && self.look.contract >= TELLS_NAMES;
        let Some(account) = self.look.account.as_ref().filter(|_| knows) else {
            self.talks.told = None;
            return;
        };
        let own = if self.look.contract >= TELLS_OWN { own_names(&self.settings.commands) } else { Vec::new() };
        let now = ToldNames {
            account: account.account_id.clone(),
            device: account.device_id.clone(),
            shown: shown_names(&self.settings.commands),
            own,
        };
        if self.talks.told.as_ref() == Some(&now) {
            return;
        }
        // What is said then is about teammates: they miss nothing where none is shown, or where only
        // a hidden one changed.
        let quiet = match &self.talks.told {
            None => now.shown.is_empty(),
            Some(told) => (&told.account, &told.device, &told.shown) == (&now.account, &now.device, &now.shown),
        };
        let request = Request::TalkCommands { names: now.shown.clone(), own: now.own.clone() };
        self.talks.told = Some(now);
        self.try_ask(request, window, cx, move |this, reply, _, cx| match reply {
            Err(code) if !quiet => this.say(tf(cx, "talk.not_told", &[("why", &refusal(&code, cx))]), None, true, cx),
            _ => {}
        });
    }

    pub fn forget_command(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Its file may be used elsewhere, and may be work: it stays.
        self.change_commands(window, cx, |s| s.commands.retain(|c| c.name != name));
        self.open_commands(window, cx);
    }

    /// Opens the instructions in the program that this computer uses for such files.
    pub fn open_skill(&mut self, file: &Path, cx: &mut Context<Self>) {
        self.say(tf(cx, "talk.file_is", &[("file", &file.display().to_string())]), None, false, cx);
        cx.open_with_system(file);
    }
}

/// Where the instructions of a command are gone: who can bring them back.
pub fn no_file(command: &TeamCommand, cx: &gpui::App) -> SharedString {
    match &command.from {
        Some(from) => tf(cx, "offer.gone", &[("command", &command.name), ("who", &from.login)]),
        None => tf(cx, "talk.no_file", &[("command", &command.name)]),
    }
}

/// Only such a file is opened with the program of this computer: another kind could start.
fn is_text(file: &Path) -> bool {
    let ending = file.extension().map(|e| e.to_string_lossy().to_lowercase());
    ending.is_some_and(|e| matches!(e.as_str(), "md" | "txt"))
}

/// A file to begin with. One that is there already is somebody's work and is used as it is.
fn write_template(folder: Option<PathBuf>, name: &str, cx: &gpui::App) -> Result<PathBuf, &'static str> {
    let folder = folder.ok_or("talk.not_written")?;
    let file = weavr_app_model::talk::skill_file(&folder, name);
    if !file.is_file() {
        let text = tf(cx, "talk.template", &[("command", name)]);
        write_whole(&file, &text).map_err(|_| "talk.not_written")?;
    }
    Ok(file)
}
