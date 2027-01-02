//! The page of the agents (`adapter-20`): every one that Weavr can start, with its version and how its
//! person wants it started, and those that they added, such as a second account. The service keeps it
//! and starts from it.
use std::collections::HashMap;

use gpui::{Context, Div, Entity, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::entries::{line, name_of_tool, of_variables, page_of, second_folder, variables, words};
use weavr_app_model::names::two_letters;
use weavr_client::{AgentEntries, AgentEntry, EntryView, ReadCommand, Request, Response};
use weavr_types::ChatMode;

use super::agents::badge_alone;
use super::dialogs::segments;
use super::field::Field;
use super::mods_view::{field_box, part_heading};
use super::parts::{Kind, button, cut, icon_button, small, tip, wrap};
use super::settings_view::{note, setting, switch};
use super::shell::Shell;
use super::style::{c, mono_font, t, tf, theme, u};

/// The contract of a service that keeps entries.
const KNOWS: u32 = 37;

/// What waits for a yes of its person.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Sure {
    Remove(String),
    /// Full access, for one or, without an id, for all.
    All(Option<String>),
}

/// The fields of what is open: an entry, or a new one.
struct Form {
    /// `None`: it is not there yet.
    id: Option<String>,
    tool: String,
    /// A new one only: its own name, and the command of a shell it is read from.
    name: Option<Entity<Field>>,
    command: Option<Entity<Field>>,
    second: bool,
    program: Entity<Field>,
    model: Entity<Field>,
    args: Entity<Field>,
    variables: Entity<Field>,
    /// What is wrong with what stands in them.
    wrong: Option<&'static str>,
    read: Option<ReadCommand>,
    reading: bool,
}

#[derive(Default)]
pub struct AgentsPage {
    /// `None` until the service told.
    pub told: Option<AgentEntries>,
    asking: bool,
    form: Option<Form>,
    sure: Option<Sure>,
    /// Those that are not installed are shown, too.
    others: bool,
    /// Terminals that become a chat after their first answer, and whether the agent was seen at work.
    pub to_chat: HashMap<String, bool>,
}

impl AgentsPage {
    /// What can be pressed on the page, and where.
    pub fn state(&self) -> String {
        let form = self.form.as_ref().map(|form| (&form.id, &form.tool, form.second, form.wrong, &form.read));
        format!("{:?} {form:?} {:?} {}", self.told, self.sure, self.others)
    }
}

fn mode_key(mode: ChatMode) -> &'static str {
    match mode {
        ChatMode::Ask => "chat.ask",
        ChatMode::Edits => "chat.edits",
        ChatMode::Plan => "chat.plan",
        ChatMode::Auto => "chat.auto",
        ChatMode::All => "chat.all",
    }
}

fn named(what: &str, id: &str) -> SharedString {
    SharedString::from(format!("{what} {id}"))
}

fn chip(words: SharedString, warns: bool, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let (edge, tint) = if warns { (t_.warning, t_.warning) } else { (t_.line, t_.muted) };
    let chip = div().flex_none().px(u(6.)).rounded(u(3.)).border_1().border_color(c(edge)).text_color(c(tint));
    chip.text_size(u(11.)).line_height(u(16.)).child(wrap(words))
}

/// A field with its name above it and what it is for below.
fn labelled(field: &Entity<Field>, hint: Option<SharedString>, cx: &gpui::App) -> Div {
    let name = field.read(cx).name.clone();
    let place = div().flex_1().min_w(u(220.)).child(small(cx).mb(u(3.)).child(wrap(name)));
    place.child(field_box(field, cx)).children(hint.map(|hint| small(cx).mt(u(3.)).child(wrap(hint))))
}

impl Shell {
    pub fn knows_entries(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.agents.form, self.agents.sure) = (None, None);
        self.ask_entries(Request::AgentEntries, window, cx);
        self.load_versions(window, cx);
    }

    pub fn ask_entries(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_entries() || self.agents.asking {
            return;
        }
        let quiet = matches!(request, Request::AgentEntries);
        let was_new = matches!(&request, Request::AgentEntrySet { entry } if entry.id.is_empty());
        let closes = was_new || matches!(request, Request::AgentEntryRemove { .. });
        self.agents.asking = true;
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            this.agents.asking = false;
            match reply {
                Ok(Response::AgentEntries { all }) => {
                    let login = was_new.then(|| this.needs_login(&all)).flatten();
                    this.change_startable(|this| this.agents.told = Some(*all));
                    if closes {
                        this.agents.form = None;
                    }
                    if let Some(name) = login {
                        this.say(tf(cx, "agents.log_in", &[("name", &name)]), None, false, cx);
                    }
                    cx.notify();
                }
                Ok(_) => {}
                Err(code) if !quiet => this.say_refusal(&code, cx),
                Err(_) => {}
            }
        });
    }

    /// The name of one that was added now and has a folder of its own for its login.
    fn needs_login(&self, now: &AgentEntries) -> Option<String> {
        let before = self.agents.told.as_ref()?;
        let is_new = |view: &&EntryView| !before.entries.iter().any(|old| old.entry.id == view.entry.id);
        let new = now.entries.iter().find(is_new)?;
        let variable = new.home_variable.as_ref()?;
        new.entry.variables.contains_key(variable).then(|| new.entry.name.clone())
    }

    fn entry(&self, id: &str) -> Option<&EntryView> {
        self.agents.told.as_ref()?.entries.iter().find(|view| view.entry.id == id)
    }

    fn change_entry(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut AgentEntry)) {
        let Some(mut entry) = self.entry(id).map(|view| view.entry.clone()) else { return };
        change(&mut entry);
        self.ask_entries(Request::AgentEntrySet { entry: Box::new(entry) }, window, cx);
    }

    // ---- as a chat ----

    /// Whether what this starts is to become a chat (E-8).
    pub fn opens_as_chat(&self, request: &Request) -> bool {
        let Request::StartEntry { entry, .. } = request else { return false };
        self.entry(entry).is_some_and(|view| view.entry.opens_as_chat && view.chats)
    }

    /// A chat takes up a conversation: each is turned once, when its agent rests after its first
    /// answer. From then on its person decides.
    pub fn turn_to_chats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One that was started just now is not in the list yet; one that was seen at work is.
        let left = |id: &String, worked: bool| self.is_chat(id) || worked && self.terminal(id).is_none();
        let gone: Vec<String> = self.agents.to_chat.iter().filter(|(id, w)| left(id, **w)).map(|(id, _)| id.clone()).collect();
        for id in gone {
            self.agents.to_chat.remove(&id);
        }
        let mut turns = Vec::new();
        for (id, worked) in &self.agents.to_chat {
            let mark = self.terminal(id).and_then(|terminal| terminal.mark);
            let works = mark.is_some_and(|mark| mark.works());
            if works && !worked {
                turns.push((id.clone(), false));
            } else if *worked && !works && self.offers_view(id) && self.view_waits(id).is_none() {
                turns.push((id.clone(), true));
            }
        }
        for (id, now) in turns {
            if now {
                self.agents.to_chat.remove(&id);
                self.move_view(&id, true, false, window, cx);
            } else {
                self.agents.to_chat.insert(id, true);
            }
        }
    }

    // ---- writing ----

    fn field_for(&self, name: &str, hint: &str, text: &str, mono: bool, cx: &mut Context<Self>) -> Entity<Field> {
        cx.new(|cx| Field::new(t(cx, name), t(cx, hint), text, mono, cx))
    }

    fn open_form(&mut self, view: Option<&EntryView>, cx: &mut Context<Self>) {
        let entry = view.map(|view| view.entry.clone()).unwrap_or_default();
        let is_new = view.is_none();
        let first = self.agents.told.iter().flat_map(|told| &told.entries).find(|view| !view.own && view.installed);
        let tool = view.or(first).map(|view| view.entry.tool.clone()).unwrap_or_default();
        let new = |name, hint, cx: &mut Context<Self>| is_new.then(|| self.field_for(name, hint, "", false, cx));
        let form = Form {
            id: view.map(|view| view.entry.id.clone()),
            tool,
            name: new("agents.name", "agents.name_hint", cx),
            command: new("agents.command", "agents.command_hint", cx),
            second: false,
            program: self.field_for("agents.program", "agents.as_found", entry.program.as_deref().unwrap_or_default(), true, cx),
            model: self.field_for("agents.model", "agents.as_tool", entry.model.as_deref().unwrap_or_default(), true, cx),
            args: self.field_for("agents.args", "agents.none", &line(entry.args), true, cx),
            variables: self.field_for("agents.variables", "agents.none", &of_variables(&entry.variables), true, cx),
            wrong: None,
            read: None,
            reading: false,
        };
        (self.agents.form, self.agents.sure) = (Some(form), None);
        cx.notify();
    }

    /// What stands in the fields, put into `entry`.
    fn written(form: &Form, mut entry: AgentEntry, cx: &gpui::App) -> Result<AgentEntry, &'static str> {
        let text = |field: &Entity<Field>| field.read(cx).text().trim().to_owned();
        let some = |field: &Entity<Field>| Some(text(field)).filter(|text| !text.is_empty());
        (entry.program, entry.model) = (some(&form.program), some(&form.model));
        entry.args = words(&text(&form.args)).ok_or("agents.quote_open")?;
        entry.variables = variables(&text(&form.variables)).ok_or("agents.variable_invalid")?;
        if let Some(name) = &form.name {
            entry.name = text(name);
            entry.tool.clone_from(&form.tool);
            if entry.name.is_empty() {
                return Err("agents.name_invalid");
            }
        }
        Ok(entry)
    }

    /// Enter in a field, and the button.
    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.agents.form else { return };
        let before = form.id.as_ref().and_then(|id| self.entry(id)).map(|view| view.entry.clone());
        if form.id.is_some() && before.is_none() {
            return;
        }
        let mut entry = Self::written(form, before.unwrap_or_default(), cx);
        if let Ok(entry) = &mut entry
            && form.second
            && let Some(variable) = self.home_variable(&form.tool)
            && let Some(home) = weavr_client::user_home()
        {
            let folder = second_folder(&home.to_string_lossy(), &form.tool, &entry.name);
            entry.variables.entry(variable).or_insert(folder);
        }
        let wrong = entry.as_ref().err().copied();
        if let Some(form) = &mut self.agents.form {
            form.wrong = wrong;
        }
        if let Ok(entry) = entry {
            self.ask_entries(Request::AgentEntrySet { entry: Box::new(entry) }, window, cx);
        }
        cx.notify();
    }

    fn home_variable(&self, tool: &str) -> Option<String> {
        let told = self.agents.told.as_ref()?;
        let own = told.entries.iter().find(|view| view.entry.tool == tool)?;
        own.home_variable.clone()
    }

    pub fn agents_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = &self.agents.form else { return false };
        let on = |field: &Entity<Field>| field.read(cx).focus.is_focused(window);
        if key == "escape" {
            self.agents.form = None;
            cx.notify();
            return true;
        }
        if key != "enter" {
            return false;
        }
        if form.command.as_ref().is_some_and(on) {
            self.read_command(window, cx);
            return true;
        }
        let others = [&form.program, &form.model, &form.args, &form.variables];
        let there = others.into_iter().any(on) || form.name.as_ref().is_some_and(on);
        if there {
            self.save_form(window, cx);
        }
        there
    }

    /// E-15: the service asks the shell for the text of the command and fills in the form.
    fn read_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.agents.form.as_mut().filter(|form| !form.reading) else { return };
        let Some(command) = &form.command else { return };
        let name = command.read(cx).text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        (form.reading, form.read) = (true, None);
        cx.notify();
        self.try_ask(Request::ShellCommandRead { name: name.clone() }, window, cx, move |this, reply, _, cx| {
            let Some(form) = this.agents.form.as_mut().filter(|form| form.id.is_none()) else { return };
            form.reading = false;
            cx.notify();
            let found = match reply {
                Ok(Response::ShellCommand { command }) => *command,
                Ok(_) => return,
                Err(code) => return this.say_refusal(&code, cx),
            };
            if let Some(tool) = &found.tool {
                form.tool.clone_from(tool);
            }
            let (fields, command) = ([&form.program, &form.args, &form.variables], found.clone());
            let texts = [command.program.unwrap_or_default(), line(command.args), of_variables(&command.variables)];
            for (field, text) in fields.into_iter().zip(texts) {
                field.update(cx, |field, cx| field.set(&text, cx));
            }
            if let Some(field) = form.name.as_ref().filter(|field| field.read(cx).text().trim().is_empty()) {
                field.update(cx, |field, cx| field.set(&name, cx));
            }
            form.read = Some(found);
        });
    }

    /// For tests: as if somebody wrote that into the field.
    pub fn write_in_agent_form(&mut self, field: &str, text: &str, cx: &mut Context<Self>) {
        let Some(form) = &self.agents.form else { return };
        let field = match field {
            "name" => form.name.as_ref(),
            "command" => form.command.as_ref(),
            "variables" => Some(&form.variables),
            "args" => Some(&form.args),
            _ => Some(&form.model),
        };
        field.iter().for_each(|field| field.update(cx, |field, cx| field.set(text, cx)));
    }

    // ---- drawing ----

    pub fn draw_agents(&self, cx: &mut Context<Self>) -> Div {
        if !self.knows_entries() {
            return div().child(note(t(cx, "terminals.awake_old"), cx));
        }
        let page = div().child(note(t(cx, "agents.about"), cx));
        let Some(told) = &self.agents.told else { return page.child(note(t(cx, "versions.asking"), cx)) };
        let (here, others): (Vec<_>, Vec<_>) = told.entries.iter().partition(|view| view.installed);
        let adding = self.agents.form.as_ref().is_some_and(|form| form.id.is_none());
        let add = button("agent add", t(cx, "agents.add"), if adding { Kind::Plain } else { Kind::Main }, cx);
        let add = add.on_click(cx.listener(|this, _, _, cx| match &this.agents.form {
            Some(form) if form.id.is_none() => {
                this.agents.form = None;
                cx.notify();
            }
            _ => this.open_form(None, cx),
        }));
        let again = button("agent again", t(cx, "agents.look_again"), Kind::Plain, cx);
        let again = again.on_click(cx.listener(|this, _, window, cx| {
            this.ask_entries(Request::AgentEntries, window, cx);
            this.load_versions(window, cx);
        }));
        let count = tf(cx, "agents.count", &[("n", &here.len().to_string())]);
        let heading = div().flex().flex_wrap().items_end().gap(u(10.));
        let heading = heading.child(part_heading(t(cx, "agents.installed"), Some(count), cx).flex_1().min_w(u(140.)));
        let heading = heading.child(div().mb(u(6.)).flex().gap(u(8.)).child(again).child(add));
        let rows: Vec<_> = here.into_iter().map(|view| self.draw_entry_row(view, cx)).collect();
        let form = self.agents.form.as_ref().filter(|_| adding).map(|form| self.draw_new(form, cx));
        page.child(self.draw_for_all(told, cx))
            .child(heading)
            .children(form)
            .child(self.boxed(rows, cx))
            .children(self.draw_not_here(&others, cx))
    }

    fn boxed(&self, rows: Vec<Div>, cx: &gpui::App) -> Div {
        let t_ = theme(cx);
        div().rounded(u(6.)).border_1().border_color(c(t_.line)).bg(c(t_.base)).overflow_hidden().children(rows)
    }

    fn draw_for_all(&self, told: &AgentEntries, cx: &mut Context<Self>) -> Div {
        let offered = told.entries.iter().filter(|view| view.installed && !view.entry.off);
        let firsts = std::iter::once((t(cx, "agents.last_used"), told.first.is_none(), None));
        let firsts = firsts.chain(offered.map(|view| {
            let id = &view.entry.id;
            (SharedString::from(view.entry.name.clone()), told.first.as_ref() == Some(id), Some(id.clone()))
        }));
        let firsts = segments("agent first", firsts.collect(), cx, |this, first, window, cx| {
            let may = this.agents.told.as_ref().and_then(|told| told.may);
            this.ask_entries(Request::AgentEntriesAll { may, first }, window, cx);
        });
        let modes = [ChatMode::Ask, ChatMode::Edits, ChatMode::Plan, ChatMode::All];
        let may = self.draw_modes("agents may", &modes, told.may, "agents.as_tool", None, cx);
        let sure = (self.agents.sure == Some(Sure::All(None))).then(|| self.draw_sure_of_all(None, cx));
        div()
            .child(setting("agents.first", "agents.first_hint", firsts.text_size(u(12.)), cx))
            .child(setting("agents.may", "agents.may_all_hint", may, cx))
            .children(sure)
    }

    /// What it may do unasked. Full access is asked about once more (E-10).
    fn draw_modes(
        &self,
        name: &'static str,
        modes: &[ChatMode],
        now: Option<ChatMode>,
        none: &str,
        of: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let first = (t(cx, none), now.is_none(), (of.map(str::to_owned), None));
        let others = modes.iter().map(|mode| (t(cx, mode_key(*mode)), now == Some(*mode), (of.map(str::to_owned), Some(*mode))));
        let all = std::iter::once(first).chain(others).collect();
        let modes = segments(name, all, cx, |this, (of, mode): (Option<String>, Option<ChatMode>), window, cx| {
            if mode == Some(ChatMode::All) {
                this.agents.sure = Some(Sure::All(of));
                return cx.notify();
            }
            this.agents.sure = None;
            this.set_may(of.as_deref(), mode, window, cx);
        });
        modes.text_size(u(12.))
    }

    fn set_may(&mut self, of: Option<&str>, may: Option<ChatMode>, window: &mut Window, cx: &mut Context<Self>) {
        match of {
            Some(id) => self.change_entry(id, window, cx, |entry| entry.may = may),
            None => {
                let first = self.agents.told.as_ref().and_then(|told| told.first.clone());
                self.ask_entries(Request::AgentEntriesAll { may, first }, window, cx);
            }
        }
    }

    fn draw_sure_of_all(&self, of: Option<&str>, cx: &mut Context<Self>) -> Div {
        let of = of.map(str::to_owned);
        let yes = button("agent all yes", t(cx, "agents.all_yes"), Kind::Danger, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("agents") {
                this.agents.sure = None;
                this.set_may(of.as_deref(), Some(ChatMode::All), window, cx);
            }
        }));
        self.draw_surely(t(cx, "agents.all_sure"), yes, cx)
    }

    /// A question in the place where it came up.
    fn draw_surely(&self, words: SharedString, yes: Stateful<Div>, cx: &mut Context<Self>) -> Div {
        let no = button("agent sure no", t(cx, "button.cancel"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.agents.sure = None;
            cx.notify();
        }));
        let row = div().my(u(8.)).p(u(10.)).rounded(u(6.)).border_1().border_color(c(theme(cx).warning));
        let row = row.flex().flex_wrap().items_center().gap(u(10.));
        row.child(wrap(words).flex_1().min_w(u(200.))).child(div().flex().gap(u(8.)).child(yes).child(no))
    }

    fn badge_of(&self, view: &EntryView, cx: &gpui::App) -> Div {
        let tool = self.agents.told.as_ref().map(|told| name_of_tool(told, &view.entry.tool)).unwrap_or_default();
        self.badge_with(&view.entry.id, tool, view.own.then_some(view.entry.name.as_str()), cx)
    }

    /// Two of one tool look the same: one that was added has letters of its `own` name, too.
    pub fn badge_with(&self, id: &str, tool: &str, own: Option<&str>, cx: &gpui::App) -> Div {
        let badge = badge_alone(&format!("entry {id}"), Some(tool), cx);
        let t_ = theme(cx);
        let letter = own.map(|name| {
            let letters: String = two_letters(name).chars().take(2).collect();
            let sign = div().absolute().right(u(-7.)).bottom(u(-5.)).px(u(2.)).rounded(u(2.)).bg(c(t_.accent));
            sign.text_color(c(t_.on_fill)).text_size(u(9.)).line_height(u(11.)).font_weight(FontWeight::BOLD).child(letters)
        });
        div().relative().flex_none().mr(u(4.)).child(badge).children(letter)
    }

    fn draw_entry_row(&self, view: &EntryView, cx: &mut Context<Self>) -> Div {
        let (t_, entry, id) = (theme(cx), &view.entry, view.entry.id.clone());
        let version = self.usage.versions.iter().flatten().find(|version| version.tool == entry.tool).cloned();
        let number = version.as_ref().and_then(|version| version.version.clone());
        let is_second = view.home_variable.as_ref().is_some_and(|name| entry.variables.contains_key(name));
        let chips = [
            is_second.then(|| chip(t(cx, "agents.own_account"), false, cx)),
            (entry.opens_as_chat && view.chats).then(|| chip(t(cx, "agents.as_chat"), false, cx)),
            view.all.then(|| chip(t(cx, "chat.all"), true, cx)),
        ];
        let name = div().flex().flex_wrap().items_center().gap(u(8.));
        let name = name.child(wrap(entry.name.clone()).font_weight(FontWeight::SEMIBOLD));
        let name = name.children(number.map(|number| small(cx).child(wrap(number)))).children(chips.into_iter().flatten());
        let started = small(cx).font(mono_font(false, false, cx)).child(cut(view.line.clone()));
        let words = div().flex_1().min_w(u(180.)).child(name).child(started);
        let update = version.filter(|version| !version.update.is_empty() && !view.own).map(|version| {
            let press = button(named("agent update", &id), t(cx, "versions.update"), Kind::Plain, cx).h(u(26.)).px(u(10.));
            let press = press.debug_selector(|| format!("agent update {id}"));
            press.on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("agents") {
                    this.update_tool(&version, window, cx);
                }
            }))
        });
        let (of, off) = (id.clone(), entry.off);
        let turn = switch(named("agent on", &id), !off, entry.name.clone().into(), cx);
        let turn = turn.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("agents") {
                this.change_entry(&of, window, cx, |entry| entry.off = !off);
            }
        }));
        let form = self.agents.form.as_ref().filter(|form| form.id.as_ref() == Some(&id));
        let label = tf(cx, "part.does", &[("name", &entry.name), ("what", &t(cx, "cmd.settings"))]);
        let (of, is_open) = (id.clone(), form.is_some());
        let opens = icon_button(named("agent open", &id), if is_open { "down" } else { "right" }, label.clone(), cx);
        let opens = opens.debug_selector(|| format!("agent open {id}")).tooltip(tip(label));
        let opens = opens.on_click(cx.listener(move |this, _, _, cx| {
            if is_open {
                this.agents.form = None;
                return cx.notify();
            }
            let view = this.entry(&of).cloned();
            this.open_form(view.as_ref(), cx);
        }));
        let ways = div().ml_auto().max_w_full().flex().flex_wrap().items_center().justify_end().gap(u(10.));
        let ways = ways.children(update).child(turn).child(opens);
        let row = div().debug_selector(|| format!("agent row {id}")).px(u(12.)).py(u(8.));
        let row = row.flex().flex_wrap().items_center().gap(u(12.));
        let row = row.child(self.badge_of(view, cx)).child(words).child(ways);
        let all = div().border_b_1().border_color(c(t_.line)).child(row);
        all.children(form.map(|form| self.draw_open(view, form, cx)))
    }

    /// E-5: what can be set for one, below its row.
    fn draw_open(&self, view: &EntryView, form: &Form, cx: &mut Context<Self>) -> Div {
        let (t_, entry, id) = (theme(cx), &view.entry, view.entry.id.clone());
        let fields = div().flex().flex_wrap().gap(u(12.));
        let fields = fields.child(labelled(&form.model, None, cx)).child(labelled(&form.program, None, cx));
        let fields = fields.child(labelled(&form.args, None, cx));
        let takes = view.chats.then(|| labelled(&form.variables, Some(t(cx, "agents.variables_hint")), cx));
        let fields = fields.children(takes);
        let efforts = (!view.efforts.is_empty()).then(|| {
            let none = (t(cx, "agents.as_tool"), entry.effort.is_none(), (id.clone(), None));
            let others = view.efforts.iter().map(|effort| {
                let is = entry.effort.as_ref() == Some(effort);
                (SharedString::from(effort.clone()), is, (id.clone(), Some(effort.clone())))
            });
            let all = std::iter::once(none).chain(others).collect();
            let efforts = segments("agent effort", all, cx, |this, (id, effort): (String, Option<String>), window, cx| {
                this.change_entry(&id, window, cx, |entry| entry.effort = effort);
            });
            setting("agents.effort", "agents.effort_hint", efforts.text_size(u(12.)), cx)
        });
        let may = (!view.modes.is_empty()).then(|| {
            let modes = self.draw_modes("agent may", &view.modes, entry.may, "agents.as_all", Some(&id), cx);
            setting("agents.may", "agents.may_hint", modes, cx)
        });
        let sure = self.agents.sure.as_ref();
        let sure_all = (sure == Some(&Sure::All(Some(id.clone())))).then(|| self.draw_sure_of_all(Some(&id), cx));
        let chats = view.chats.then(|| {
            let ways = [("chat.cli", false), ("chat.gui", true)];
            let ways = ways.map(|(key, chat)| (t(cx, key), entry.opens_as_chat == chat, (id.clone(), chat))).to_vec();
            let ways = segments("agent opens", ways, cx, |this, (id, chat): (String, bool), window, cx| {
                // Without it there is no chat at all; who chooses it here wants it.
                if chat && !this.settings.chat_view {
                    this.set(window, cx, |settings| settings.chat_view = true);
                }
                this.change_entry(&id, window, cx, |entry| entry.opens_as_chat = chat);
            });
            setting("agents.opens", "agents.opens_hint", ways, cx)
        });
        let wrong = form.wrong.map(|key| wrap(t(cx, key)).mt(u(8.)).text_color(c(t_.danger)));
        let save = button("agent save", t(cx, "button.save"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.save_form(window, cx)));
        let back = weavr_app_model::entries::is_set(view, None) && !view.own;
        let of = id.clone();
        let back = back.then(|| {
            button("agent back", t(cx, "agents.back"), Kind::Plain, cx).on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("agents") {
                    this.ask_entries(Request::AgentEntryRemove { id: of.clone() }, window, cx);
                }
            }))
        });
        let of = id.clone();
        let remove = view.own.then(|| {
            button("agent remove", t(cx, "mods.remove"), Kind::Danger, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.agents.sure = Some(Sure::Remove(of.clone()));
                cx.notify();
            }))
        });
        let ways = div().mt(u(10.)).flex().flex_wrap().gap(u(8.)).child(save).children(back).children(remove);
        let sure_gone = (sure == Some(&Sure::Remove(id.clone()))).then(|| {
            let yes = button("agent gone yes", t(cx, "mods.remove"), Kind::Danger, cx);
            let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("agents") {
                    this.agents.sure = None;
                    this.ask_entries(Request::AgentEntryRemove { id: id.clone() }, window, cx);
                }
            }));
            self.draw_surely(t(cx, "agents.gone_sure"), yes, cx)
        });
        let place = div().px(u(14.)).pt(u(4.)).pb(u(12.)).bg(c(t_.raised));
        place
            .children(may)
            .children(sure_all)
            .children(efforts)
            .children(chats)
            .child(fields.mt(u(10.)))
            .children(wrong)
            .child(small(cx).mt(u(8.)).child(wrap(t(cx, "agents.holds_for"))))
            .child(ways)
            .children(sure_gone)
    }

    /// E-13 to E-15: a new one.
    fn draw_new(&self, form: &Form, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let told = self.agents.told.iter().flat_map(|told| &told.entries);
        let tools = told.filter(|view| !view.own && view.installed).map(|view| {
            let (id, name) = (view.entry.tool.clone(), view.entry.name.clone());
            (SharedString::from(name), form.tool == id, id)
        });
        let tools = segments("agent tool", tools.collect(), cx, |this, tool: String, _, cx| {
            if let Some(form) = &mut this.agents.form {
                form.tool = tool;
                form.second &= this
                    .agents
                    .told
                    .iter()
                    .flat_map(|told| &told.entries)
                    .any(|v| v.entry.tool == form.tool && v.home_variable.is_some());
            }
            cx.notify();
        });
        let reads = button("agent read", t(cx, if form.reading { "agents.reading" } else { "agents.read" }), Kind::Plain, cx)
            .when(form.reading, |d| d.opacity(0.5))
            .on_click(cx.listener(|this, _, window, cx| this.read_command(window, cx)));
        let command = form.command.as_ref().map(|command| {
            let row = div().flex().flex_wrap().items_end().gap(u(8.)).child(labelled(command, None, cx)).child(reads);
            div().child(row).child(small(cx).mt(u(3.)).child(wrap(t(cx, "agents.command_what"))))
        });
        let second = self.home_variable(&form.tool).map(|_| {
            let on = form.second;
            let turn = switch("agent second", on, t(cx, "agents.second"), cx).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.agents.form {
                    form.second = !on;
                }
                cx.notify();
            }));
            setting("agents.second", "agents.second_hint", turn, cx)
        });
        let fields = div().mt(u(10.)).flex().flex_wrap().gap(u(12.));
        let fields = fields.children(form.name.as_ref().map(|name| labelled(name, None, cx)));
        let fields = fields.child(labelled(&form.program, None, cx)).child(labelled(&form.model, None, cx));
        let fields = fields.child(labelled(&form.args, None, cx));
        let fields = fields.child(labelled(&form.variables, Some(t(cx, "agents.variables_hint")), cx));
        let wrong = form.wrong.map(|key| wrap(t(cx, key)).mt(u(8.)).text_color(c(t_.danger)));
        let add = button("agent new yes", t(cx, "agents.add_yes"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.save_form(window, cx)));
        let place = div().debug_selector(|| "agent new".into()).mb(u(12.)).p(u(14.)).rounded(u(6.));
        place
            .border_1()
            .border_color(c(t_.border))
            .bg(c(t_.base))
            .children(command)
            .children(form.read.as_ref().map(|read| self.draw_found(read, cx)))
            .child(div().mt(u(12.)).child(small(cx).mb(u(3.)).child(wrap(t(cx, "agents.tool")))).child(tools.text_size(u(12.))))
            .children(second)
            .child(fields)
            .children(wrong)
            .child(div().mt(u(12.)).flex().child(add))
    }

    /// What was found in a command, and what its person has to look at themselves.
    fn draw_found(&self, read: &ReadCommand, cx: &gpui::App) -> Div {
        let t_ = theme(cx);
        let mut lines =
            vec![(t(cx, if read.tool.is_some() { "agents.read_found" } else { "agents.read_no_tool" }), read.tool.is_none())];
        if !read.keys.is_empty() {
            lines.push((tf(cx, "agents.read_keys", &[("names", &read.keys.join(", "))]), true));
        }
        for (number, word) in &read.unread {
            lines.push((tf(cx, "agents.read_line", &[("n", &number.to_string()), ("word", word)]), true));
        }
        let line = |(words, warns): (SharedString, bool)| wrap(words).text_color(c(if warns { t_.warning } else { t_.muted }));
        div().mt(u(8.)).flex().flex_col().gap(u(3.)).children(lines.into_iter().map(line))
    }

    /// Folded: nobody has to do anything about them.
    fn draw_not_here(&self, others: &[&EntryView], cx: &mut Context<Self>) -> Option<Div> {
        if others.is_empty() {
            return None;
        }
        let open = self.agents.others;
        let count = tf(cx, "agents.count", &[("n", &others.len().to_string())]);
        let words = t(cx, if open { "agents.others_hide" } else { "agents.others_show" });
        let turn = button("agent others", words, Kind::Plain, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.agents.others = !open;
            cx.notify();
        }));
        let heading = part_heading(t(cx, "agents.not_installed"), Some(count), cx).flex_1().min_w(u(140.));
        let heading = div().flex().flex_wrap().items_end().gap(u(10.)).child(heading).child(div().mb(u(6.)).child(turn));
        let rows = others.iter().filter(|_| open).map(|view| {
            let id = &view.entry.id;
            let page = page_of(&view.entry.tool).map(|page| {
                let press = button(named("agent site", id), t(cx, "agents.site"), Kind::Plain, cx).h(u(26.)).px(u(10.));
                press.debug_selector(|| format!("agent site {id}")).on_click(move |_, _, cx| cx.open_url(page))
            });
            let row = div().debug_selector(|| format!("agent away {id}")).px(u(12.)).py(u(7.)).flex().items_center().gap(u(12.));
            let row = row.border_b_1().border_color(c(theme(cx).line)).child(self.badge_of(view, cx));
            row.child(cut(view.entry.name.clone()).flex_1()).children(page)
        });
        let rows: Vec<_> = rows.collect();
        Some(div().child(heading).children((!rows.is_empty()).then(|| self.boxed(rows, cx))))
    }
}
