//! What comes up while somebody writes to the team (`conversation-5`): people, commands and emojis
//! for the word that is written, and the picker of all emojis. The keyboard stays in the field.
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Role, ScrollHandle, SharedString,
    Stateful, Window, div, prelude::*,
};
use weavr_app_model::emojis::{self, Emoji, Shelf, Step, find, shelves, step};
use weavr_app_model::numbers::{Kind as Of, Open, filter};
use weavr_app_model::talk::{ALL, Person, Room, people as people_in};
use weavr_app_model::writing::{Begun, List, Shown, Written, begun, commands, people, place_of_everyone, shown_in, with_sign};
use weavr_client::{Request, Response};

use super::field::{Field, FieldEvent};
use super::numbers::kind_words;
use super::palette::{hints, row};
use super::parts::{Kind, button, cut, icon, said_chosen, small, tip, wrap};
use super::peek::Peeked;
use super::shell::Shell;
use super::stops::{Stops, into_sight_if, page, stop};
use super::style::{Style, c, t, tf, theme, u, ui_font};
use super::talk_view::circle;

/// More emojis than these are for the picker.
const FEW: usize = 24;
/// One emoji of the picker, and the most that stand in a row.
const CELL: f32 = 36.;
const COLUMNS: usize = 10;
/// What the panel and the picker need at their sides.
const SIDES: f32 = 60.;
/// The least height of what comes up at the field, and what is between them.
const LEAST: f32 = 84.;
const BETWEEN: f32 = 6.;
/// From the edge around the field to its rows.
pub const INSET: f32 = 8.;
/// Of the panel what stands below the messages without the field.
const BELOW: f32 = 166. - super::shell::TITLE_HEIGHT;

/// Where something comes up at the field.
pub struct AtField {
    height: f32,
    /// Whether that is enough to say its keys, too.
    roomy: bool,
    /// So far below the upper edge around the field, and not above it.
    pub below: Option<f32>,
}

/// In the panel for the team.
#[derive(Default)]
pub struct Writing {
    /// Which row of the list is chosen, and what the list scrolls with.
    at: usize,
    scroll: ScrollHandle,
    /// Where the word begins whose list somebody closed. It stays closed while they write it.
    closed: Option<usize>,
    picker: Option<Picker>,
}

impl Writing {
    pub fn choose(&mut self, at: usize) {
        self.at = at;
        self.scroll.scroll_to_item(at);
    }
}

pub struct Picker {
    search: Entity<Field>,
    at: usize,
    scroll: ScrollHandle,
    /// The arrows chose another one, which is to be brought into sight.
    moved: Rc<Cell<bool>>,
}

/// What is offered for the word before the cursor.
pub struct Offered {
    pub list: List,
    text: String,
    cursor: usize,
    to_all: bool,
    /// Empty only where there is nothing to choose from at all, and that is said.
    pub items: Vec<Item>,
    pub chosen: usize,
}

pub enum Item {
    /// Each reader in the room of a team.
    Everyone,
    Person(Person),
    Command(Shown),
    Number(Open),
    Emoji(&'static Emoji),
}

impl Offered {
    fn written(&self, n: usize) -> Option<Written> {
        let begun: Begun = begun(&self.text, self.cursor)?;
        Some(match self.items.get(n)? {
            Item::Everyone => begun.everyone(),
            Item::Person(person) => begun.person(&person.login),
            Item::Command(command) => begun.command(command, self.to_all),
            Item::Number(open) => begun.number(&open.number),
            Item::Emoji(emoji) => begun.emoji(emoji.sign),
        })
    }
}

impl Shell {
    /// The people of a team, oneself among them. Of another than the one that is worked with they
    /// are asked for when one of its rooms is opened.
    pub fn people_of(&self, team: &str) -> &[Person] {
        if self.desk.members_of() == Some(team) {
            return self.desk.people();
        }
        self.talks.people.get(team).map(Vec::as_slice).unwrap_or_default()
    }

    /// The commands that the readers of this room show, and one's own.
    pub fn shown_in(&self, room: &Room) -> Vec<Shown> {
        let Some((account, login)) = self.me() else { return Vec::new() };
        let me = Person { account: account.to_owned(), login: login.to_owned() };
        let all = self.look.talk.as_ref().and_then(|talk| talk.commands.as_deref()).unwrap_or_default();
        shown_in(room, self.people_of(&room.team), &me, all, &self.settings.commands)
    }

    /// The service says which commands teammates show; one from before them does not.
    fn names_are_known(&self) -> bool {
        self.look.talk.as_ref().is_some_and(|talk| talk.commands.is_some())
    }

    pub fn know_people_of(&mut self, team: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Those of the team that is worked with are asked for with it.
        if self.desk.members_of() == Some(team) || !self.logged_in() {
            return;
        }
        let team = team.to_owned();
        self.try_ask(Request::TeamMembers { team: team.clone() }, window, cx, move |this, reply, _, cx| {
            if let Ok(Response::Json { value }) = reply {
                this.desk.know(&value);
                this.talks.people.insert(team, people_in(&value));
                cx.notify();
            }
        });
    }

    fn written_room(&self) -> Option<Room> {
        let id = self.open_room()?;
        self.rooms().into_iter().find(|room| room.id == id)
    }

    /// The field of the open room, while the keyboard is in it.
    pub fn writes_in(&self, window: &Window, cx: &gpui::App) -> Option<&Entity<Field>> {
        self.talks.begun.get(self.open_room()?).filter(|field| field.read(cx).focus.is_focused(window))
    }

    fn picker(&self, window: &Window, cx: &gpui::App) -> Option<&Picker> {
        self.open_panel()?.writing.picker.as_ref().filter(|picker| picker.search.read(cx).focus.is_focused(window))
    }

    pub fn search_of_emojis(&self, window: &Window, cx: &gpui::App) -> Option<FocusHandle> {
        self.picker(window, cx).map(|picker| picker.search.read(cx).focus.clone())
    }

    pub fn offered(&self, window: &Window, cx: &gpui::App) -> Option<Offered> {
        let panel = self.open_panel()?;
        let field = self.writes_in(window, cx)?.read(cx);
        if field.is_marked() || !field.selected().is_empty() {
            return None;
        }
        let begun = begun(field.text(), field.cursor()).filter(|b| panel.writing.closed != Some(b.at))?;
        let room = self.written_room()?;
        let (me, _) = self.me()?;
        let typed = begun.typed();
        let shown = self.shown_in(&room);
        let items: Vec<Item> = match begun.list {
            List::People => {
                let found = people(typed, self.people_of(&room.team), me);
                let everyone = place_of_everyone(typed, &found, &t(cx, "talk.all_word")).filter(|_| room.to_all);
                let mut items: Vec<Item> = found.into_iter().cloned().map(Item::Person).collect();
                if let Some(at) = everyone {
                    items.insert(at, Item::Everyone);
                }
                items
            }
            List::Commands => commands(typed, &shown).into_iter().cloned().map(Item::Command).collect(),
            List::Numbers => filter(typed, self.numbers.all(me)).into_iter().cloned().map(Item::Number).collect(),
            List::Emojis => find(typed, cx.global::<Style>().texts.lang).into_iter().take(FEW).map(Item::Emoji).collect(),
        };
        let none_at_all = match begun.list {
            List::Commands => shown.is_empty(),
            List::Numbers => self.numbers.all(me).is_empty(),
            List::People | List::Emojis => false,
        };
        if items.is_empty() && !none_at_all {
            return None;
        }
        let chosen = panel.writing.at.min(items.len().saturating_sub(1));
        let (list, text, cursor) = (begun.list, field.text().to_owned(), field.cursor());
        Some(Offered { list, text, cursor, to_all: room.to_all, items, chosen })
    }

    /// Another word may have been begun, and the first row fits best.
    pub fn on_written(&mut self, field: &Entity<Field>, cx: &mut Context<Self>) {
        // Beside the terminals nothing else keeps the keyboard here, as when one of them has started.
        self.note_typed();
        self.note_name(field, cx);
        let field = field.read(cx);
        let word = begun(field.text(), field.cursor()).map(|b| b.at);
        if let Some(panel) = self.team_panel() {
            panel.writing.closed = panel.writing.closed.filter(|at| Some(*at) == word);
            panel.writing.choose(0);
        }
        cx.global::<Stops>().again();
        cx.notify();
    }

    fn pick(&mut self, offered: &Offered, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.room_field() else { return };
        // It may have been pressed when something else was already written.
        if field.read(cx).text() != offered.text {
            return;
        }
        let Some(written) = offered.written(n) else { return };
        if let Some(Item::Emoji(emoji)) = offered.items.get(n) {
            self.note_emoji(emoji.sign, cx);
        }
        window.focus(&field.read(cx).focus.clone(), cx);
        field.update(cx, |field, cx| field.write(written, cx));
        cx.notify();
    }

    fn room_field(&self) -> Option<Entity<Field>> {
        self.talks.begun.get(self.open_room()?).cloned()
    }

    fn note_emoji(&mut self, sign: &str, cx: &mut Context<Self>) {
        emojis::used(&mut self.settings.emojis, sign);
        self.save_settings(cx);
    }

    /// The keys of a list or of the picker; whether one of them was open and took it.
    pub fn writing_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if ev.keystroke.modifiers.shift {
            return false;
        }
        let key = ev.keystroke.key.as_str();
        if self.picker(window, cx).is_some() {
            return self.picker_key(key, window, cx);
        }
        let Some(offered) = self.offered(window, cx).filter(|offered| !offered.items.is_empty()) else { return false };
        let last = offered.items.len() - 1;
        let at = match key {
            "up" => offered.chosen.checked_sub(1).unwrap_or(last),
            "down" if offered.chosen == last => 0,
            "down" => offered.chosen + 1,
            "enter" | "tab" => {
                self.pick(&offered, offered.chosen, window, cx);
                return true;
            }
            _ => return false,
        };
        if let Some(panel) = self.team_panel() {
            panel.writing.choose(at);
        }
        cx.notify();
        true
    }

    /// Escape closes what came up while somebody writes, before it closes the panel.
    pub fn close_offered(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.picker(window, cx).is_some() {
            self.close_picker(window, cx);
            return true;
        }
        let Some(offered) = self.offered(window, cx) else { return false };
        let word = begun(&offered.text, offered.cursor).map(|b| b.at);
        if let Some(panel) = self.team_panel() {
            panel.writing.closed = word;
        }
        cx.notify();
        true
    }

    /// The button below the field: it writes the sign, and the list opens as if it had been typed.
    fn press_sign(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.room_field() else { return };
        if let Some(panel) = self.team_panel() {
            (panel.writing.closed, panel.writing.picker) = (None, None);
        }
        field.update(cx, |field, cx| {
            let there = begun(field.text(), field.cursor()).is_some_and(|b| b.list == list && b.typed().is_empty());
            if !there {
                field.write(with_sign(field.text(), field.selected(), list), cx);
            }
        });
        window.focus(&field.read(cx).focus.clone(), cx);
        cx.notify();
    }

    // ---- the picker ----

    fn press_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker(window, cx).is_some() {
            return self.close_picker(window, cx);
        }
        let search = cx.new(|cx| Field::new(t(cx, "talk.emoji_search"), t(cx, "talk.emoji_search"), "", false, cx));
        cx.subscribe(&search, |this, _, _: &FieldEvent, cx| {
            if let Some(picker) = this.team_panel().and_then(|panel| panel.writing.picker.as_mut()) {
                picker.at = 0;
                picker.moved.set(true);
            }
            cx.notify();
        })
        .detach();
        window.focus(&search.read(cx).focus.clone(), cx);
        if let Some(panel) = self.team_panel() {
            panel.writing.picker =
                Some(Picker { search, at: 0, scroll: ScrollHandle::default(), moved: Rc::new(Cell::new(false)) });
        }
        cx.notify();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.team_panel() {
            panel.writing.picker = None;
        }
        if let Some(field) = self.room_field() {
            window.focus(&field.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    fn columns(&self, window: &Window) -> usize {
        (((self.talk_size(window).0 - SIDES) / CELL) as usize).clamp(4, COLUMNS)
    }

    fn shelves(&self, picker: &Picker, cx: &gpui::App) -> Vec<Shelf> {
        shelves(picker.search.read(cx).text(), &self.settings.emojis, cx.global::<Style>().texts.lang)
    }

    fn picker_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(picker) = self.picker(window, cx) else { return false };
        let shelves = self.shelves(picker, cx);
        let how = match key {
            "left" => Step::Left,
            "right" => Step::Right,
            "up" => Step::Up,
            "down" => Step::Down,
            "enter" | "tab" => {
                if let Some(emoji) = shelves.iter().flat_map(|shelf| &shelf.emojis).nth(picker.at) {
                    self.pick_emoji(emoji.sign, window, cx);
                }
                return true;
            }
            "pageup" | "pagedown" => {
                page(&picker.scroll, key == "pagedown");
                cx.notify();
                return true;
            }
            _ => return false,
        };
        let at = step(&shelves, self.columns(window), picker.at, how);
        if let Some(picker) = self.team_panel().and_then(|panel| panel.writing.picker.as_mut()) {
            picker.at = at;
            picker.moved.set(true);
        }
        cx.notify();
        true
    }

    fn pick_emoji(&mut self, sign: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.note_emoji(sign, cx);
        self.close_picker(window, cx);
        if let Some(field) = self.room_field() {
            field.update(cx, |field, cx| field.insert(sign, cx));
        }
    }

    // ---- drawn above the field ----

    /// Over the field. Where the messages stand low at a side there is no room for that below their
    /// header: then it stands below the field, over what follows there.
    pub fn place_at_field(&self, window: &Window, cx: &gpui::App) -> AtField {
        let field = self.room_field().map_or(0., |field| f32::from(field.read(cx).height()) / Self::scale(window));
        let height = self.talk_size(window).1 - BELOW - field;
        let beside = self.overlay.is_none() && self.sides(window).open(&Peeked::Messages).is_some();
        let is_below = beside && height < LEAST;
        let height = height.max(LEAST);
        AtField { height, roomy: height > 170., below: is_below.then_some(INSET + field + BETWEEN) }
    }

    pub fn draw_offered(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(picker) = self.picker(window, cx) {
            return Some(self.draw_picker(picker, window, cx).into_any_element());
        }
        let offered = Rc::new(self.offered(window, cx)?);
        let panel = self.open_panel()?;
        let AtField { height, roomy, below } = self.place_at_field(window, cx);
        let numbers = offered.list == List::Numbers;
        if numbers {
            cx.defer_in(window, |this, window, cx| this.look_at_numbers(window, cx));
        }
        if offered.items.is_empty() {
            let own = (!numbers).then(|| {
                stays(button("own-commands", t(cx, "talk.commands"), Kind::Plain, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.open_commands(window, cx)))
            });
            let words = match numbers {
                true => self.numbers.nothing(cx),
                false => t(cx, if self.names_are_known() { "talk.none_shown" } else { "talk.commands_unknown" }),
            };
            let line = wrap(words.clone()).flex_1().min_w(u(140.)).line_height(u(18.)).text_color(c(theme(cx).muted));
            let line =
                div().id("none-offered").px(u(10.)).flex().flex_wrap().items_center().gap(u(10.)).child(line).children(own);
            // With little room there is not a pixel to spare.
            let most = if below.is_some() { height } else { height - 14. };
            let line = line.py(u(if height < 110. { 0. } else { 6. })).max_h(u(most)).overflow_y_scroll();
            return Some(sheet("offered", below, cx).child(line).child(said_chosen(words)).into_any_element());
        }
        let name = match offered.list {
            List::People => "talk.people",
            List::Commands => "talk.commands",
            List::Numbers => "numbers.list",
            List::Emojis => "talk.emojis",
        };
        // Whose list it is stands below it, or as its last row where there is no room for that.
        let login = self.numbers.login(cx).filter(|_| numbers);
        let foot = if roomy { 46. } else { 14. } + if roomy && login.is_some() { 20. } else { 0. };
        let mut list = div()
            .id("offered-list")
            .role(Role::ListBox)
            .aria_label(t(cx, name))
            .max_h(u((height - foot).min(232.)))
            .overflow_y_scroll()
            .track_scroll(&panel.writing.scroll);
        for (n, item) in offered.items.iter().enumerate() {
            let (part, words) = Self::draw_item(row(("offered", n), n == offered.chosen, cx), item, cx);
            let offered = offered.clone();
            let press = cx.listener(move |this, _, window, cx| this.pick(&offered, n, window, cx));
            list = list.child(part.debug_selector(|| format!("offered {words}")).aria_label(words).on_click(press));
        }
        let note = |words| small(cx).px(u(12.)).py(u(2.)).child(wrap(words));
        list = list.children(self.numbers.trouble(cx).filter(|_| numbers).map(note));
        list = list.children(login.clone().filter(|_| !roomy).map(note));
        let login = login.filter(|_| roomy).map(|words| small(cx).h(u(20.)).px(u(12.)).pt(u(4.)).child(cut(words)));
        let chosen = offered.items.get(offered.chosen).map(|item| said_chosen(Self::item_words(item, cx)));
        let keys = roomy.then(|| hints(&["hint.move", "hint.pick", "hint.close"], cx));
        Some(sheet("offered", below, cx).child(list).children(login).children(chosen).children(keys).into_any_element())
    }

    fn item_words(item: &Item, cx: &gpui::App) -> SharedString {
        match item {
            Item::Everyone => format!("@{ALL}, {}", t(cx, "talk.all_who")).into(),
            Item::Person(person) => format!("@{}", person.login).into(),
            Item::Command(Shown { name, mine: true, .. }) => tf(cx, "talk.own_command", &[("command", name)]),
            Item::Command(Shown { owner, name, .. }) => format!("/{name}, @{}", owner.login).into(),
            Item::Number(Open { number, kind, title, author, .. }) => {
                let kind = kind_words(*kind, cx);
                let author = author.as_ref().map(|login| format!("@{login}, ")).unwrap_or_default();
                format!("{kind} #{}, {title}, {author}{}", number.number, number.repository.name()).into()
            }
            Item::Emoji(emoji) => emoji.name(cx.global::<Style>().texts.lang).into(),
        }
    }

    fn draw_item(part: Stateful<Div>, item: &Item, cx: &gpui::App) -> (Stateful<Div>, SharedString) {
        let words = Self::item_words(item, cx);
        let part = match item {
            Item::Everyone => {
                let sign = div().size(u(22.)).flex_none().flex().items_center().justify_center();
                part.child(sign.child(icon("people", 16., c(theme(cx).accent))))
                    .child(cut(format!("@{ALL}")).flex_1().font_weight(FontWeight::SEMIBOLD))
                    .child(small(cx).child(cut(t(cx, "talk.all_who"))))
            }
            Item::Person(person) => part.child(circle(&person.login, 22., cx)).child(cut(words.clone()).flex_1()),
            Item::Command(Shown { owner, name, mine }) => {
                let whose = if *mine { t(cx, "talk.yours") } else { format!("@{}", owner.login).into() };
                part.child(cut(format!("/{name}")).flex_1().font_weight(FontWeight::SEMIBOLD))
                    .child(circle(&owner.login, 18., cx))
                    .child(small(cx).max_w(u(150.)).child(cut(whose)))
            }
            Item::Number(Open { number, kind, title, author, .. }) => {
                let t_ = theme(cx);
                let (picture, colour) = match kind {
                    Of::PullRequest => ("pull-request", t_.accent),
                    Of::Draft => ("draft", t_.muted),
                    Of::Issue => ("issue", t_.working),
                };
                let id = div().flex_none().font_weight(FontWeight::SEMIBOLD).child(format!("#{}", number.number));
                let from = author.as_ref().map(|login| format!(" · @{login}")).unwrap_or_default();
                let from = small(cx).child(cut(format!("{}{from}", number.repository.name())));
                let top = div().flex().gap(u(6.)).child(id).child(cut(title.clone()).flex_1());
                part.h(u(42.)).child(icon(picture, 16., c(colour))).child(div().flex_1().min_w_0().child(top).child(from))
            }
            Item::Emoji(emoji) => part.child(face(emoji.sign, 18.)).child(cut(words.clone()).flex_1()),
        };
        (part, words)
    }

    fn draw_picker(&self, picker: &Picker, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let lang = cx.global::<Style>().texts.lang;
        let shelves = self.shelves(picker, cx);
        let chosen = shelves.iter().flat_map(|shelf| &shelf.emojis).nth(picker.at).copied();
        let AtField { height, roomy, below } = self.place_at_field(window, cx);
        let mut all = div()
            .id("emojis")
            .role(Role::ListBox)
            .aria_label(t(cx, "talk.emojis"))
            .h(u((height - if roomy { 80. } else { 50. }).min(260.)))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        let mut n = 0;
        for shelf in &shelves {
            let heading = shelf.heading.map(|key| small(cx).px(u(4.)).pt(u(8.)).pb(u(4.)).child(wrap(t(cx, key))));
            let mut cells = div().flex().flex_wrap().w(u(CELL * self.columns(window) as f32));
            for emoji in &shelf.emojis {
                let (sign, name, is) = (emoji.sign, emoji.name(lang), n == picker.at);
                let cell = div()
                    .id(("emoji", n))
                    .debug_selector(|| format!("emoji {name}"))
                    .role(Role::ListBoxOption)
                    .aria_label(name)
                    .aria_selected(is)
                    .size(u(CELL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(6.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .hover(|d| d.bg(c(t_.select)))
                    .cursor_pointer()
                    .tooltip(tip(name))
                    .child(face(sign, 20.))
                    .when(is, |d| {
                        let sight = into_sight_if(picker.moved.clone(), picker.scroll.clone());
                        d.aria_active_descendant().relative().bg(c(t_.select)).border_color(c(t_.accent)).child(sight)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.pick_emoji(sign, window, cx)));
                cells = cells.child(cell);
                n += 1;
            }
            all = all.children(heading).child(cells);
        }
        let none = chosen.is_none().then(|| wrap(t(cx, "talk.emoji_none")).p(u(8.)).text_color(c(t_.muted)));
        let search = div().h(u(34.)).px(u(8.)).text_size(u(13.)).flex().items_center().gap(u(8.));
        let search = search.child(icon("find", 14., c(t_.muted))).child(picker.search.clone());
        let foot =
            div().flex().items_center().child(small(cx).px(u(8.)).flex_1().child(cut(chosen.map_or("", |e| e.name(lang)))));
        let foot = foot.child(hints(&["hint.pick", "hint.close"], cx).pt(u(4.)));
        let words = chosen.map(|e| said_chosen(e.name(lang)));
        let foot = roomy.then_some(foot);
        sheet("picker", below, cx)
            .child(search)
            .child(super::parts::line(cx))
            .child(all.children(none))
            .children(foot)
            .children(words)
    }

    /// Below the field: nobody has to know the signs.
    pub fn draw_signs(&self, cx: &mut Context<Self>) -> Div {
        let sign = |id: &'static str, picture: &'static str, key: &str| {
            let (t_, name) = (theme(cx), t(cx, key));
            let part = div()
                .id(id)
                .debug_selector(|| format!("button {name}"))
                .role(Role::Button)
                .aria_label(name.clone())
                .size(u(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(5.))
                .border_1()
                .border_color(gpui::transparent_black())
                .hover(|d| d.bg(c(t_.select)))
                .focus_visible(|d| d.border_color(c(t_.text)))
                .cursor_pointer()
                .tooltip(tip(name))
                .child(icon(picture, 16., c(t_.muted)));
            stays(stop(part, id.into(), cx))
        };
        let at = sign("sign-people", "at", "talk.name_somebody")
            .on_click(cx.listener(|this, _, window, cx| this.press_sign(List::People, window, cx)));
        let slash = sign("sign-commands", "slash", "talk.call_command")
            .on_click(cx.listener(|this, _, window, cx| this.press_sign(List::Commands, window, cx)));
        let hash = sign("sign-numbers", "hash", "numbers.name_one")
            .on_click(cx.listener(|this, _, window, cx| this.press_sign(List::Numbers, window, cx)));
        let smile = sign("sign-emojis", "smile", "talk.emojis")
            .on_click(cx.listener(|this, _, window, cx| this.press_picker(window, cx)));
        div().flex().items_center().gap(u(2.)).child(at).child(slash).child(hash).child(smile)
    }
}

/// An emoji, `size` high. Its colours are its own.
pub fn face(sign: &str, size: f32) -> Div {
    let text = SharedString::from(sign.to_owned());
    div().flex_none().font(ui_font(FontWeight::NORMAL)).text_size(u(size)).line_height(u(size * 1.35)).child(text)
}

/// A press on it leaves the keyboard where it is: what is open there would close under the press.
fn stays<T: InteractiveElement>(part: T) -> T {
    part.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// What stands over the messages, on top of the field or so far `below` the edge around it.
pub fn sheet(id: &'static str, below: Option<f32>, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    stays(div())
        .debug_selector(|| id.to_owned())
        .absolute()
        .left_0()
        .right_0()
        .map(|d| match below {
            Some(top) => d.top(u(top)),
            None => d.bottom_full().mb(u(BETWEEN)),
        })
        .p(u(6.))
        .occlude()
        .bg(c(t_.raised))
        .border_1()
        .border_color(c(t_.border))
        .rounded(u(8.))
        .shadow_lg()
}
