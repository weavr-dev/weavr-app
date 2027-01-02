//! What an agent offers in its chat (`session-22`): the commands that come up after a `/`, its models,
//! what it may do unasked from the beginning, and the way to stop it.
use gpui::{AnyElement, Context, Div, FontWeight, Role, ScrollHandle, SharedString, Window, div, prelude::*};
use weavr_app_model::mentions::{begun, find, named};
use weavr_app_model::settings::Begins;
use weavr_client::{ChatBegins, ChatOffers, Request};
use weavr_types::{ChatMode, ChatState};

use super::chat_field::Menu;
use super::chat_view::Chat;
use super::dialogs::segments;
use super::palette::{hints, row};
use super::parts::{cut, icon, said_chosen, small};
use super::settings_view::setting;
use super::shell::Shell;
use super::style::{c, t, theme, u};
use super::writing::sheet;

/// The contract of a service that tells all of this and can stop an agent.
pub const OFFERS: u32 = 36;
/// More rows than these are for writing on.
const MOST_ROWS: usize = 60;
/// The command that Weavr does itself: its models are a list here.
const MODEL: &str = "model";
/// The least width of a name, so that what the commands are about begins at one place.
const NAMES: f32 = 150.;

/// What belongs to the list of one chat.
#[derive(Default)]
pub struct Slash {
    /// `None` until the service told.
    pub told: Option<ChatOffers>,
    pub at: usize,
    scroll: ScrollHandle,
    /// The text for which somebody closed the list. It stays closed until they write on.
    closed: Option<String>,
    /// What a control below the text opened.
    pub menu: Option<Menu>,
    /// The files that can be named, and when they were looked for.
    pub files: Vec<String>,
    pub files_at: Option<i64>,
}

/// A row: a command, or a model.
#[derive(Clone)]
pub struct Offer {
    pub name: SharedString,
    pub about: SharedString,
    pub does: Does,
    /// It is so now.
    pub on: bool,
    /// Its name has the colour of a warning.
    pub warns: bool,
}

impl Offer {
    pub fn new(name: impl Into<SharedString>, about: SharedString, does: Does) -> Offer {
        Offer { name: name.into(), about, does, on: false, warns: false }
    }
}

#[derive(Clone)]
pub enum Does {
    /// This stands in the field then.
    Write(String),
    Model(String),
    Effort(String),
    May(ChatMode),
    /// This is written where the cursor is.
    Put(&'static str),
    /// The file stands for what was written from here on.
    Name(usize, String),
    /// Files are chosen in the window of the system.
    Files,
}

impl Slash {
    pub fn go_to(&mut self, at: usize) {
        self.at = at;
        self.scroll.scroll_to_item(at);
    }

    /// The files for the word with an `@` before the cursor.
    fn files(&self, text: &str, cursor: usize) -> Vec<Offer> {
        let Some((at, typed)) = begun(text, cursor).filter(|_| self.closed.as_deref() != Some(text)) else {
            return Vec::new();
        };
        let row = |path: &str| {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            Offer::new(name.to_owned(), folder.to_owned().into(), Does::Name(at, path.to_owned()))
        };
        find(&self.files, typed).into_iter().map(row).collect()
    }

    fn rows(&self, text: &str, model_words: &SharedString) -> Vec<Offer> {
        let Some(told) = &self.told else { return Vec::new() };
        if self.closed.as_deref() == Some(text) || text.contains('\n') {
            return Vec::new();
        }
        let Some(typed) = text.strip_prefix('/') else { return Vec::new() };
        let has_models = !told.models.is_empty();
        let of_model = typed.split_once(' ').filter(|(name, _)| *name == MODEL && has_models);
        if let Some((_, typed)) = of_model {
            let all = told.models.iter().map(|model| {
                let about = if model.name == model.id { SharedString::default() } else { model.id.clone().into() };
                Offer::new(model.name.clone(), about, Does::Model(model.id.clone()))
            });
            return fits(all.collect(), typed.trim());
        }
        if typed.contains(char::is_whitespace) {
            return Vec::new();
        }
        let command = |name: &str, hint: &str, about: SharedString| {
            let words = [&format!("/{name}"), hint].join(" ").trim_end().to_owned();
            Offer::new(words, about, Does::Write(format!("/{name} ")))
        };
        let named = told.commands.iter().filter(|one| !has_models || one.name != MODEL);
        let mut all: Vec<_> = named.map(|one| command(&one.name, &one.hint, one.about.clone().into())).collect();
        if has_models {
            all.insert(0, command(MODEL, "", model_words.clone()));
        }
        fits(all, text)
    }
}

/// Those that begin with what was written, and then those that have it in them.
fn fits(all: Vec<Offer>, typed: &str) -> Vec<Offer> {
    let typed = typed.to_lowercase();
    let word = typed.trim_start_matches('/');
    let begins = |one: &Offer| one.name.to_lowercase().trim_start_matches('/').starts_with(word);
    let has = |one: &Offer| one.name.to_lowercase().contains(word) || one.about.to_lowercase().contains(word) && word.len() > 2;
    let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(begins);
    first.into_iter().chain(rest.into_iter().filter(has)).take(MOST_ROWS).collect()
}

impl Shell {
    fn slash_rows(&self, id: &str, cx: &gpui::App) -> Vec<Offer> {
        let Some(chat) = self.chats.of(id) else { return Vec::new() };
        let field = chat.field.read(cx);
        if field.is_marked() {
            return Vec::new();
        }
        if let Some(menu) = chat.slash.menu {
            return self.menu_rows(chat, menu, cx);
        }
        let rows = chat.slash.rows(field.text(), &t(cx, "chat.model_about"));
        if rows.is_empty() { chat.slash.files(field.text(), field.cursor()) } else { rows }
    }

    /// With every change in the field of a chat.
    pub fn on_chat_written(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(chat) = self.chats.of_mut(id) else { return };
        chat.slash.menu = None;
        chat.slash.go_to(0);
        let field = chat.field.read(cx);
        let names_a_file = begun(field.text(), field.cursor()).is_some();
        if field.text() == "/" {
            self.ask_offers(id, window, cx);
        } else if names_a_file {
            self.look_for_files(id, window, cx);
        }
    }

    /// The keys of the list; whether it was open and took this one.
    pub fn slash_key(&mut self, id: &str, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let rows = self.slash_rows(id, cx);
        let Some(last) = rows.len().checked_sub(1) else { return false };
        let Some(chat) = self.chats.of_mut(id) else { return false };
        let at = chat.slash.at.min(last);
        let to = match key {
            "up" => at.checked_sub(1).unwrap_or(last),
            "down" if at == last => 0,
            "down" => at + 1,
            "escape" => {
                if chat.slash.menu.take().is_none() {
                    chat.slash.closed = Some(chat.field.read(cx).text().to_owned());
                }
                cx.notify();
                return true;
            }
            "enter" | "tab" => {
                // Whoever wrote all of a command sends it with this.
                let whole = matches!(&rows[at].does, Does::Write(words) if words.trim_end() == chat.field.read(cx).text());
                let model = chat.field.read(cx).text() == format!("/{MODEL}");
                if key == "enter" && whole && !model {
                    return false;
                }
                self.take_slash(id, rows[at].clone(), window, cx);
                return true;
            }
            _ => return false,
        };
        chat.slash.at = to;
        chat.slash.scroll.scroll_to_item(to);
        cx.notify();
        true
    }

    fn take_slash(&mut self, id: &str, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.chat_field(id) else { return };
        window.focus(&field.read(cx).focus.clone(), cx);
        let by_menu = self.chats.of_mut(id).is_some_and(|chat| chat.slash.menu.take().is_some());
        let target = id.to_owned();
        match offer.does {
            Does::Write(words) => field.update(cx, |field, cx| field.set(&words, cx)),
            Does::Model(model) => {
                // By the button what was written stays.
                if !by_menu {
                    field.update(cx, |field, cx| field.set("", cx));
                }
                let words = super::style::tf(cx, "chat.model_now", &[("model", &offer.name)]);
                let request = Request::ChatModel { target: target.clone(), model };
                self.ask(request, window, cx, move |this, _, window, cx| {
                    this.say(words, None, false, cx);
                    this.ask_offers(&target, window, cx);
                });
            }
            Does::Effort(effort) => {
                let words = super::style::tf(cx, "chat.model_now", &[("model", &offer.name)]);
                let request = Request::ChatEffort { target: target.clone(), effort };
                self.ask(request, window, cx, move |this, _, window, cx| {
                    this.say(words, None, false, cx);
                    this.ask_offers(&target, window, cx);
                });
            }
            Does::May(mode) => self.ask(Request::ChatMode { target, mode }, window, cx, |_, _, _, _| {}),
            Does::Put(sign) => field.update(cx, |field, cx| {
                // A command stands at the beginning, and a name begins a word.
                let apart = sign == "@" && !field.text()[..field.cursor()].chars().next_back().is_none_or(char::is_whitespace);
                match sign {
                    "/" => field.set(&format!("/{}", field.text().trim_start_matches('/')), cx),
                    _ if apart => field.insert(&format!(" {sign}"), cx),
                    _ => field.insert(sign, cx),
                }
            }),
            Does::Name(at, path) => field.update(cx, |field, cx| {
                let now = named(field.text(), at, field.cursor(), &path);
                field.write(now, cx);
            }),
            Does::Files => self.choose_files(id, window, cx),
        }
        cx.notify();
    }

    /// Above the field, over what was said.
    pub fn draw_slash(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = self.slash_rows(id, cx);
        let last = rows.len().checked_sub(1)?;
        let slash = &self.chats.of(id)?.slash;
        let at = slash.at.min(last);
        let chosen = said_chosen(rows[at].name.clone());
        let mut list = div()
            .id("slash-list")
            .role(Role::ListBox)
            .aria_label(t(cx, if slash.menu.is_some() { "chat.choices" } else { "chat.commands" }))
            .max_h(u(232.))
            .overflow_y_scroll()
            .track_scroll(&slash.scroll);
        for (n, offer) in rows.into_iter().enumerate() {
            let words = offer.name.clone();
            let name = cut(words.clone()).flex_none().min_w(u(NAMES)).max_w_1_2().font_weight(FontWeight::SEMIBOLD);
            let name = name.when(offer.warns, |d| d.text_color(c(theme(cx).warning)));
            let on = offer.on.then(|| icon("check", 14., c(theme(cx).accent)));
            let about = small(cx).flex_1().min_w_0().child(cut(offer.about.clone()));
            let of = id.to_owned();
            let press = cx.listener(move |this, _, window, cx| this.take_slash(&of, offer.clone(), window, cx));
            let part = row(("slash", n), n == at, cx).child(name).child(about).children(on);
            list = list.child(part.debug_selector(|| format!("slash {words}")).aria_label(words.clone()).on_click(press));
        }
        let keys = hints(&["hint.move", "hint.pick", "hint.close"], cx);
        Some(sheet("slash", None, cx).child(list).child(chosen).child(keys).into_any_element())
    }

    // ---- stopping ----

    /// Whether the button stops the agent: it works, and nothing is written that could be sent.
    pub fn can_stop(&self, id: &str, cx: &gpui::App) -> bool {
        let Some(chat) = self.chats.of(id) else { return false };
        let written = !chat.field.read(cx).text().trim().is_empty() || self.pictures.get(id).is_some_and(|all| !all.is_empty());
        self.look.contract >= OFFERS && chat.state != ChatState::Idle && !written
    }

    /// A message that waits goes now: the agent leaves what it is at, and hears this next.
    pub fn send_now(&mut self, id: &str, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.of_mut(id) else { return };
        let Some(text) = chat.queue.remove(at) else { return };
        chat.queue.push_front(text);
        if self.stop_chat(id, window, cx) {
            if let Some(chat) = self.chats.of_mut(id) {
                (chat.held, chat.stopped) = (false, false);
            }
        } else {
            self.send_next(id, window, cx);
        }
        cx.notify();
    }

    /// The button, and Esc with or without words in the field.
    pub fn stop_chat(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let old = self.look.contract < OFFERS;
        let Some(chat) = self.chats.of_mut(id).filter(|chat| !old && chat.state != ChatState::Idle) else { return false };
        if chat.stops {
            return true;
        }
        chat.stops = true;
        // What waits was meant for what came then: its person says whether it still goes.
        if !chat.queue.is_empty() {
            (chat.held, chat.stopped) = (true, true);
        }
        let of = id.to_owned();
        self.try_ask(Request::ChatStop { target: id.to_owned() }, window, cx, move |this, reply, _, cx| {
            let Err(code) = reply else { return };
            if let Some(chat) = this.chats.of_mut(&of) {
                chat.stops = false;
            }
            // It had ended by itself.
            if code != "agent_rests" {
                this.say_refusal(&code, cx);
            }
        });
        cx.notify();
        true
    }

    // ---- what it may do ----

    /// What may be chosen in this chat.
    pub fn chat_modes(chat: &Chat) -> Vec<(ChatMode, &'static str)> {
        let all = [
            (ChatMode::Ask, "chat.ask"),
            (ChatMode::Edits, "chat.edits"),
            (ChatMode::Plan, "chat.plan"),
            (ChatMode::Auto, "chat.auto"),
            (ChatMode::All, "chat.all"),
        ];
        // An earlier service does not say which; its one tool has three.
        let old = [ChatMode::Ask, ChatMode::Edits, ChatMode::Plan];
        let has = if chat.modes.is_empty() { &old[..] } else { &chat.modes };
        all.into_iter().filter(|(mode, _)| has.contains(mode)).collect()
    }

    pub fn chat_begins(&self) -> Option<ChatBegins> {
        (self.look.contract >= OFFERS).then_some(match self.settings.chat_begins {
            Begins::AsThere => ChatBegins::AsThere,
            Begins::All => ChatBegins::With(ChatMode::All),
            Begins::Edits => ChatBegins::With(ChatMode::Edits),
            Begins::Ask => ChatBegins::With(ChatMode::Ask),
            Begins::Plan => ChatBegins::With(ChatMode::Plan),
        })
    }

    pub fn draw_chat_begins(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.look.contract < OFFERS {
            return None;
        }
        let ways = [
            (Begins::AsThere, "chat.as_there"),
            (Begins::Ask, "chat.ask"),
            (Begins::Edits, "chat.edits"),
            (Begins::Plan, "chat.plan"),
            (Begins::All, "chat.all"),
        ];
        let now = self.settings.chat_begins;
        let ways = ways.map(|(way, key)| (t(cx, key), way == now, way)).to_vec();
        let ways = segments("chat-begins", ways, cx, |this, way, window, cx| {
            this.set(window, cx, |settings| settings.chat_begins = way);
        });
        Some(setting("experimental.begins", "experimental.begins_hint", ways, cx))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use weavr_types::{ChatCommand, ChatModel};

    use super::*;

    fn slash() -> Slash {
        let command = |name: &str, about: &str| ChatCommand { name: name.into(), about: about.into(), hint: String::new() };
        let model = |id: &str, name: &str| ChatModel { id: id.into(), name: name.into(), efforts: Vec::new() };
        Slash {
            told: Some(ChatOffers {
                commands: vec![command("İncele", "Kodu okur"), command("compact", "Özetler"), command("model", "its own")],
                models: vec![model("opus", "Opus 5.6"), model("haiku", "Haiku 5.5")],
                model: None,
                efforts: Vec::new(),
                effort: None,
            }),
            ..Slash::default()
        }
    }

    fn names(slash: &Slash, text: &str) -> Vec<String> {
        slash.rows(text, &"models".into()).iter().map(|one| one.name.to_string()).collect()
    }

    /// AC-6.
    #[test]
    fn what_is_written_narrows_the_list() {
        let mut slash = slash();
        assert_eq!(names(&slash, "/"), ["/model", "/İncele", "/compact"], "the models are one of them, once");
        assert_eq!(names(&slash, "/c"), ["/compact", "/İncele"]);
        assert_eq!(names(&slash, "/özet"), ["/compact"], "by what it is about");
        for other in ["", "a /c", "/compact now", "/c\n", "/nothing"] {
            assert!(names(&slash, other).is_empty(), "{other:?}");
        }
        assert_eq!(names(&slash, "/model "), ["Opus 5.6", "Haiku 5.5"]);
        assert_eq!(names(&slash, "/model ha"), ["Haiku 5.5"]);
        slash.closed = Some("/c".into());
        assert!(names(&slash, "/c").is_empty() && !names(&slash, "/co").is_empty());
        slash.told.as_mut().unwrap().models.clear();
        assert_eq!(names(&slash, "/mo"), ["/model"], "then it is the tool's own");
        assert!(names(&slash, "/model ").is_empty());
        slash.told = None;
        assert!(names(&slash, "/").is_empty());
    }
}
