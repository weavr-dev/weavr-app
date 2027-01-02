//! The field of a chat (`session-23`): what belongs to the next message stands in it. What can be
//! chosen comes up above it, as the commands do after a `/`, and the keyboard stays in the field.
use std::path::PathBuf;

use gpui::{Context, Div, ElementId, MouseButton, SharedString, Stateful, Window, div, prelude::*};
use weavr_client::{Request, Response};
use weavr_types::{ChatContext, ChatMode, ChatState};

use super::chat_offers::{Does, OFFERS, Offer};
use super::chat_view::Chat;
use super::parts::{Kind, button, cut, icon, small, tip, wrap};
use super::shell::{Shell, in_front, now_ms};
use super::stops::stop;
use super::style::{c, t, tf, theme, u};
use super::tabs::{RIBBON, moving_ribbon};

/// F-5: from here on the conversation is nearly full.
const WARNS_FROM: u64 = 80;
/// The widest field there is, for the line along its edge.
const WIDEST: f32 = 800.;
/// So long the files of a folder are not looked for again.
const FILES_STAY: i64 = 30_000;
/// What tools call the command that shortens a conversation.
const SHORTENS: [&str; 2] = ["compact", "compress"];

/// What a press on a control does.
type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App)>;

/// What came up by one of the controls below the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    More,
    May,
    Model,
    Full,
}

fn mode_words(mode: ChatMode) -> (&'static str, &'static str, &'static str) {
    match mode {
        ChatMode::Ask => ("eye", "chat.ask", "chat.ask_about"),
        ChatMode::Edits => ("check", "chat.edits", "chat.edits_about"),
        ChatMode::Plan => ("comment", "chat.plan", "chat.plan_about"),
        ChatMode::Auto => ("play", "chat.auto", "chat.auto_about"),
        ChatMode::All => ("bolt", "chat.all", "chat.all_about"),
    }
}

/// How full in hundredths, 100 at most.
fn percent(context: &ChatContext) -> u64 {
    (context.used.saturating_mul(100) / context.of.max(1)).min(100)
}

impl Shell {
    /// What stands in the list that a control opened.
    pub fn menu_rows(&self, chat: &Chat, menu: Menu, cx: &gpui::App) -> Vec<Offer> {
        let told = chat.slash.told.as_ref();
        match menu {
            Menu::More => {
                let row = |name: &str, about: &str, does| Offer::new(t(cx, name), t(cx, about), does);
                let mut rows = vec![row("chat.more_file", "chat.more_file_about", Does::Files)];
                rows.push(row("chat.more_at", "chat.more_at_about", Does::Put("@")));
                if told.is_some_and(|told| !told.commands.is_empty() || !told.models.is_empty()) {
                    rows.push(row("chat.more_slash", "chat.more_slash_about", Does::Put("/")));
                }
                rows
            }
            Menu::May => {
                let rows = Self::chat_modes(chat).into_iter().map(|(mode, name)| {
                    let (.., about) = mode_words(mode);
                    let row = Offer::new(t(cx, name), t(cx, about), Does::May(mode));
                    Offer { on: mode == chat.mode, warns: mode == ChatMode::All, ..row }
                });
                rows.collect()
            }
            Menu::Model => {
                let Some(told) = told else { return Vec::new() };
                let models = told.models.iter().map(|model| {
                    let on = told.model.as_ref() == Some(&model.id);
                    Offer { on, ..Offer::new(model.name.clone(), t(cx, "chat.model"), Does::Model(model.id.clone())) }
                });
                let efforts = told.efforts.iter().map(|effort| {
                    let on = told.effort.as_ref() == Some(effort);
                    Offer { on, ..Offer::new(effort.clone(), t(cx, "chat.effort"), Does::Effort(effort.clone())) }
                });
                // What is changed more often stands nearer to the field.
                models.chain(efforts).collect()
            }
            Menu::Full => {
                let row = Self::shortens(chat).map(|name| {
                    let words = format!("/{name} ");
                    Offer::new(words.trim_end().to_owned(), t(cx, "chat.shorten"), Does::Write(words.clone()))
                });
                row.into_iter().collect()
            }
        }
    }

    fn shortens(chat: &Chat) -> Option<&str> {
        let mut all = chat.slash.told.iter().flat_map(|told| &told.commands);
        all.find(|one| SHORTENS.contains(&one.name.as_str())).map(|one| one.name.as_str())
    }

    fn turn_menu(&mut self, id: &str, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.of_mut(id) else { return };
        let open = chat.slash.menu != Some(menu);
        chat.slash.menu = open.then_some(menu);
        chat.slash.at = 0;
        window.focus(&chat.field.read(cx).focus.clone(), cx);
        if open {
            let rows = self.chats.of(id).map(|chat| self.menu_rows(chat, menu, cx)).unwrap_or_default();
            let on = rows.iter().position(|row| row.on).unwrap_or_default();
            if let Some(chat) = self.chats.of_mut(id) {
                chat.slash.go_to(on);
            }
            self.ask_offers(id, window, cx);
        }
        cx.notify();
    }

    pub fn close_chat_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(chat) = self.chats.of_mut(id)
            && chat.slash.menu.take().is_some()
        {
            cx.notify();
        }
    }

    /// Each time anew: what a tool knows changes with its skills, and how hard it thinks with its model.
    pub fn ask_offers(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.look.contract < OFFERS {
            return;
        }
        let id = id.to_owned();
        self.try_ask(Request::ChatOffers { target: id.clone() }, window, cx, move |this, reply, _, cx| {
            if let (Ok(Response::ChatOffers(offers)), Some(chat)) = (reply, this.chats.of_mut(&id)) {
                chat.slash.told = Some(*offers);
                cx.notify();
            }
        });
    }

    // ---- files ----

    /// The system's own window for choosing files.
    pub fn choose_files(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let options = gpui::PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
        let (chosen, id) = (cx.prompt_for_paths(options), id.to_owned());
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.take_files(&id, paths, window, cx));
        })
        .detach();
    }

    /// Pictures go with the next message, as those that are pasted; of other files their names.
    pub fn take_files(&mut self, id: &str, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.chat_field(id) else { return };
        let mut names = Vec::new();
        for path in paths {
            match self.given.copy_of(&path) {
                Some(Ok(picture)) => self.pictures.entry(id.to_owned()).or_default().push(picture),
                Some(Err(why)) => self.say(t(cx, why), None, true, cx),
                None => names.push(path.display().to_string()),
            }
        }
        if !names.is_empty() {
            let words = names.into_iter().map(|name| if name.contains(' ') { format!("\"{name}\" ") } else { name + " " });
            field.update(cx, |field, cx| field.insert(&words.collect::<String>(), cx));
        }
        window.focus(&field.read(cx).focus.clone(), cx);
        cx.notify();
    }

    /// An `@` was written: the files of the folder in which the agent runs.
    pub fn look_for_files(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.terminal(id).map(|one| one.runs_in.clone().unwrap_or_else(|| one.folder.clone()));
        let (Some(folder), Some(chat)) = (folder, self.chats.of_mut(id)) else { return };
        let now = now_ms();
        if chat.slash.files_at.is_some_and(|at| now - at < FILES_STAY) {
            return;
        }
        chat.slash.files_at = Some(now);
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let files = cx.background_executor().spawn(async move { crate::git::files_in(&folder) }).await;
            let _ = this.update(cx, |this, cx| this.files_came(&id, files, cx));
        })
        .detach();
    }

    pub fn files_came(&mut self, id: &str, files: Vec<String>, cx: &mut Context<Self>) {
        if let Some(chat) = self.chats.of_mut(id) {
            chat.slash.files = files;
            cx.notify();
        }
    }

    // ---- what is seen ----

    /// A small control below the text.
    fn control(&self, id: impl Into<ElementId>, name: &str, edge: u32, says: SharedString, cx: &gpui::App) -> Stateful<Div> {
        let (t_, id, name) = (theme(cx), id.into(), name.to_owned());
        let part = div().id(id.clone()).debug_selector(move || name).role(gpui::Role::Button).aria_label(says);
        let part = part.h(u(30.)).px(u(9.)).flex().items_center().gap(u(6.)).rounded(u(5.)).border_1().border_color(c(edge));
        let part = part.cursor_pointer().hover(|d| d.bg(c(t_.select))).focus_visible(|d| d.border_color(c(t_.text)).border_2());
        stop(part, id, cx)
    }

    fn opens(id: &str, menu: Menu, cx: &mut Context<Self>) -> Press {
        let of = id.to_owned();
        Box::new(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| this.turn_menu(&of, menu, window, cx)))
    }

    /// F-1: the line below the text.
    fn draw_controls(&self, id: &str, chat: &Chat, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let key = |what: &str| SharedString::from(format!("chat-{what} {id}"));
        let more = self.control(key("more"), "chat more", t_.border, t(cx, "chat.more"), cx).flex_none();
        let more =
            more.child(icon("plus", 14., c(t_.text))).tooltip(tip(t(cx, "chat.more"))).on_click(Self::opens(id, Menu::More, cx));

        // F-3, F-8: always with its word.
        let (sign, word, _) = mode_words(chat.mode);
        let all = chat.mode == ChatMode::All;
        let (edge, colour) = if all { (t_.warning, t_.warning) } else { (t_.border, t_.text) };
        let word = t(cx, word);
        let says = tf(cx, "chat.may_now", &[("mode", &word)]);
        let may = self.control(key("may"), &format!("chat may {word}"), edge, says.clone(), cx).flex_none();
        let may = may.child(icon(sign, 14., c(colour))).child(wrap(word).text_color(c(colour)).text_size(u(12.)));
        let may = may.tooltip(tip(says)).on_click(Self::opens(id, Menu::May, cx));

        let of = id.to_owned();
        let send = if self.can_stop(id, cx) {
            let words = t(cx, if chat.stops { "chat.stopping" } else { "chat.stop" });
            let stop = button(key("stop"), words, Kind::Plain, cx);
            stop.on_click(cx.listener(move |this, _, window, cx| {
                this.stop_chat(&of, window, cx);
            }))
        } else {
            let send = button(key("send"), t(cx, "chat.send"), Kind::Main, cx);
            send.on_click(cx.listener(move |this, _, window, cx| this.send_to_chat(&of, window, cx)))
        };
        let right = div().ml_auto().min_w_0().max_w_full().flex().flex_wrap().justify_end().items_center().gap(u(8.));
        let right = right.children(self.draw_model(id, chat, Self::opens(id, Menu::Model, cx), cx));
        let right = right.children(self.draw_full(id, chat, Self::opens(id, Menu::Full, cx), cx)).child(send);
        let left = div().flex().flex_wrap().items_center().gap(u(8.)).child(more).child(may);
        div().mt(u(8.)).flex().flex_wrap().items_center().gap(u(8.)).child(left).child(right)
    }

    /// F-4.
    fn draw_model(&self, id: &str, chat: &Chat, press: Press, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let told = chat.slash.told.as_ref().filter(|told| !told.models.is_empty() || !told.efforts.is_empty())?;
        let model = told.models.iter().find(|one| told.model.as_ref() == Some(&one.id));
        let model = model.map_or_else(|| t(cx, "chat.model"), |one| one.name.clone().into());
        let words = match &told.effort {
            Some(effort) if !told.efforts.is_empty() => format!("{model} · {effort}").into(),
            _ => model,
        };
        let t_ = theme(cx);
        let says = tf(cx, "chat.model_says", &[("now", &words)]);
        let part = self.control(SharedString::from(format!("chat-model {id}")), "chat model", t_.line, says.clone(), cx);
        let part = part.min_w_0().child(cut(words).text_size(u(12.))).child(icon("down", 10., c(t_.muted)));
        Some(part.tooltip(tip(says)).on_click(press))
    }

    /// F-5.
    fn draw_full(&self, id: &str, chat: &Chat, press: Press, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let context = chat.context.as_ref()?;
        let (t_, full) = (theme(cx), percent(context));
        let warns = full >= WARNS_FROM;
        let number = |n: u64| super::tokens_view::amount(n, cx);
        let values = [("n", &*full.to_string()), ("used", &*number(context.used)), ("of", &*number(context.of))];
        let says = tf(cx, "chat.full", &values);
        // Over words of its person the command would be told them.
        let can = warns && Self::shortens(chat).is_some() && chat.field.read(cx).text().is_empty();
        let says = if can { SharedString::from(format!("{says} {}", t(cx, "chat.full_press"))) } else { says };
        let colour = if warns { t_.warning } else { t_.accent };
        let ring = super::rings::rings(20., &[(full as u8, colour)], cx);
        let part = div().id(SharedString::from(format!("chat-full {id}")));
        let part = part.debug_selector(|| format!("chat full {full}{}", if warns { " warns" } else { "" }));
        let part = part.flex_none().p(u(3.)).rounded(u(12.)).tooltip(tip(says.clone())).aria_label(says).child(ring);
        Some(match can {
            true => {
                let part = part.role(gpui::Role::Button).cursor_pointer().hover(|d| d.bg(c(t_.select)));
                let part = part.focus_visible(|d| d.bg(c(t_.select)));
                stop(part, SharedString::from(format!("chat-full {id}")).into(), cx).on_click(press)
            }
            false => part.role(gpui::Role::ProgressIndicator),
        })
    }

    /// F-6: whose account it is where that is not the tool's own.
    fn draw_where(&self, id: &str, cx: &gpui::App) -> Option<Div> {
        let terminal = self.terminal(id)?;
        let folder = terminal.runs_in.as_ref().unwrap_or(&terminal.folder);
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let account = self.known.get(id).and_then(|one| {
            let told = self.agents.told.as_ref()?;
            weavr_app_model::entries::account_in(told, &one.args)
        });
        let account = account.map(|name| cut(tf(cx, "chat.account", &[("name", name)])).flex_none());
        let row = small(cx).debug_selector(|| "chat where".into()).mt(u(6.)).px(u(4.)).flex().items_center().gap(u(6.));
        Some(row.child(icon("folder", 12., c(theme(cx).muted))).child(cut(name)).children(account.map(|a| a.ml(u(8.)))))
    }

    /// F-7: the weave along the upper edge while the agent works. Behind another window, and for who
    /// asked for less movement, it stands still.
    fn draw_weaving(&self, chat: &Chat, window: &Window, cx: &gpui::App) -> Option<Div> {
        if chat.state != ChatState::Working {
            return None;
        }
        let (t_, moves) = (theme(cx), in_front(window) && !cx.reduce_motion());
        let place = div().debug_selector(|| format!("chat works{}", if moves { " moves" } else { "" }));
        let place = place.absolute().top(u(-1.)).left(u(8.)).right(u(8.)).h(u(RIBBON)).overflow_hidden();
        Some(match moves {
            true => place.children(moving_ribbon(WIDEST * Self::scale(window), [t_.accent, t_.working], window)),
            false => {
                let part = |colour| div().flex_1().h_full().bg(c(colour));
                place.flex().gap(u(4.)).child(part(t_.accent)).child(part(t_.working))
            }
        })
    }

    pub fn draw_chat_field(&self, id: &str, chat: &Chat, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let of = id.to_owned();
        let close = cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| this.close_chat_menu(&of, cx));
        let field = div()
            .debug_selector(|| format!("chat field {id}"))
            .relative()
            .children(self.draw_slash(id, cx))
            .px(u(12.))
            .py(u(10.))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(8.))
            .bg(c(t_.base))
            .children(self.draw_queue(id, chat, cx))
            .children(self.draw_waiting_pictures(id, cx))
            .child(div().flex().min_h(u(38.)).on_mouse_down(MouseButton::Left, close).child(chat.field.clone()))
            .child(self.draw_controls(id, chat, cx))
            .children(self.draw_weaving(chat, window, cx));
        div().child(field).children(self.draw_where(id, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_never_more_than_full() {
        for (used, of, wanted) in [(0, 200, 0), (159, 200, 79), (160, 200, 80), (500, 200, 100), (5, 0, 100)] {
            assert_eq!(percent(&ChatContext { used, of }), wanted);
        }
    }
}
