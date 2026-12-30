//! Giving a command to the team (`conversation-11`): what goes out is seen before it goes, and only
//! a person's press sends it.
use std::path::Path;

use gpui::{Context, Div, ScrollHandle, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::offer::{self, MOST, NotGiven};
use weavr_client::Request;

use super::dialogs::{body, buttons};
use super::overlay::Overlay;
use super::parts::{Kind, button, wrap};
use super::shell::Shell;
use super::style::{c, mono_font, t, tf, theme, u};
use super::talk::Carried;

/// A file with more than this holds no instructions, and is not read.
const LARGEST_FILE: u64 = 1 << 20;

/// What a window with such a text needs in height beside it.
const BESIDE_TEXT: f32 = 330.;

/// Instructions that their maker looks at before the team gets them.
pub struct Giving {
    command: String,
    team: String,
    team_name: String,
    /// As every reader gets it.
    text: String,
    messages: Vec<String>,
    /// Files that it seems to name.
    files: Vec<String>,
    pub scroll: ScrollHandle,
}

pub fn read(file: &Path) -> Result<String, &'static str> {
    let large = std::fs::metadata(file).map_err(|_| "talk.no_file")?.len() > LARGEST_FILE;
    if large { Err("offer.no_text") } else { std::fs::read_to_string(file).map_err(|_| "offer.no_text") }
}

impl Shell {
    /// The team whose room is open, or the one that is worked with: its id and its name.
    fn team_to_give(&self) -> Option<(String, String)> {
        let open = self.open_panel().and_then(|panel| panel.room.as_ref());
        let of_room = self.rooms().into_iter().find(|room| Some(&room.id) == open).map(|room| room.team);
        let team = of_room.or_else(|| self.desk.team().map(|team| team.id.clone()))?;
        self.desk.teams().iter().find(|t| t.id == team).map(|t| (t.id.clone(), t.name.clone()))
    }

    /// Shows what would go. Nothing does yet.
    pub fn open_giving(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let own = self.settings.commands.iter().find(|c| c.name == name && c.from.is_none());
        let Some(skill) = own.map(|c| c.skill.clone()) else { return };
        if let Carried::No(why) = self.carried() {
            return self.say(t(cx, why), None, true, cx);
        }
        let Some((team, team_name)) = self.team_to_give() else { return self.say(t(cx, "talk.no_team"), None, true, cx) };
        let text = match read(&skill) {
            Ok(text) => offer::clean(&text),
            Err(why) => return self.say(tf(cx, why, &[("command", name)]), None, true, cx),
        };
        let sentence =
            |n: usize, of: usize| tf(cx, "offer.sentence", &[("command", name), ("n", &n.to_string()), ("of", &of.to_string())]);
        let messages = match offer::written(name, &text, |n, of| sentence(n, of).to_string()) {
            Ok(messages) => messages,
            Err(why) => {
                let why = match why {
                    NotGiven::Empty => tf(cx, "offer.empty", &[("command", name)]),
                    NotGiven::TooLong(by) => {
                        tf(cx, "offer.too_long", &[("more", &by.to_string()), ("most", &(MOST / 1024).to_string())])
                    }
                    NotGiven::Changed => tf(cx, "offer.no_text", &[("command", name)]),
                };
                return self.say(why, None, true, cx);
            }
        };
        let files = offer::other_files(&text);
        let giving = Giving { command: name.to_owned(), team, team_name, text, messages, files, scroll: ScrollHandle::default() };
        self.open_overlay(Overlay::Give(Box::new(giving)), window, cx);
    }

    fn give_to_team(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Give(giving)) = self.overlay.take() else { return };
        self.show_room(Some(giving.team.clone()), window, cx);
        self.send_parts(giving.team, giving.messages.into_iter(), window, cx);
    }

    /// One after the other: if one is refused the rest would only be read as something that waits.
    fn send_parts(&mut self, team: String, mut rest: std::vec::IntoIter<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = rest.next() else { return };
        let request = Request::TalkSend { team: team.clone(), to: None, login: None, text };
        self.try_ask(request, window, cx, move |this, reply, window, cx| match reply {
            Ok(_) => this.send_parts(team, rest, window, cx),
            Err(code) => this.say_refusal(&code, cx),
        });
    }

    /// The title, and what has to be known before the press.
    pub fn giving_words(&self, giving: &Giving, cx: &gpui::App) -> (SharedString, Vec<SharedString>) {
        let title = tf(cx, "offer.give_title", &[("command", &giving.command), ("team", &giving.team_name)]);
        let what = tf(cx, "offer.give_what", &[("team", &giving.team_name)]);
        let files = (!giving.files.is_empty()).then(|| tf(cx, "offer.files", &[("files", &giving.files.join(", "))]));
        (title, std::iter::once(what).chain(files).chain([t(cx, "offer.give_later")]).collect())
    }

    /// Cancel has the keyboard, as wherever something cannot be taken back.
    pub fn draw_giving(&self, giving: &Giving, window: &Window, cx: &mut Context<Self>) -> Div {
        let (title, words) = self.giving_words(giving, cx);
        let yes = button("give-team", t(cx, "offer.give"), Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
            if this.steady("sure") {
                this.give_to_team(window, cx);
            }
        }));
        let no = button("cancel", t(cx, "button.cancel"), Kind::Plain, cx)
            .track_focus(&self.panel)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        body(560.)
            .child(self.draw_title(title, cx))
            .children(words.into_iter().map(|words| wrap(words).mb(u(8.)).line_height(u(19.))))
            .child(draw_text(&giving.text, &giving.scroll, window, cx))
            .child(buttons().child(yes).child(no))
    }
}

/// The whole text, in a part of its own that scrolls: the buttons below it stay in sight.
pub fn draw_text(text: &str, scroll: &ScrollHandle, window: &Window, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    let room = (Shell::height(window) - BESIDE_TEXT).clamp(80., 380.);
    let out =
        div().id("offer text").debug_selector(|| "offer text".into()).max_h(u(room)).overflow_y_scroll().track_scroll(scroll);
    let out = out.p(u(10.)).rounded(u(5.)).border_1().border_color(c(t_.border)).bg(c(t_.screen));
    out.font(mono_font(false, false, cx)).text_size(u(12.)).line_height(u(18.)).child(wrap(text.to_owned()))
}
