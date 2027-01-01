//! What is pasted for an agent and is more than words (`session-18`): a picture, which it gets as a
//! file, and a key, about which the person is asked first.
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardEntry, ClipboardItem, Context, Div, Entity, Image, ImageFormat, ObjectFit, Role, SharedString,
    Stateful, Window, div, img, prelude::*,
};
use weavr_app_model::keys_in::{keys_in, without_keys};

use super::dialogs::{body, buttons};
use super::field::Field;
use super::overlay::Overlay;
use super::parts::{Kind, button, cut, icon_button, small, tip, wrap};
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};
use crate::given::LARGEST;

/// More pictures than this are not shown one beside the other.
const MOST: usize = 8;

/// What the clipboard has.
#[derive(Clone)]
pub enum Clip {
    Text(Rc<str>),
    Picture(Rc<Image>),
}

impl Clip {
    /// Words come first: a table, for one, is there as both.
    pub fn read(cx: &mut App) -> Option<Clip> {
        let item = cx.read_from_clipboard()?;
        let words = item.entries().iter().any(|entry| matches!(entry, ClipboardEntry::String(s) if !s.text().is_empty()));
        let picture = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        });
        match picture.filter(|_| !words) {
            Some(image) => Some(Clip::Picture(Rc::new(image))),
            None => item.text().filter(|text| !text.is_empty()).map(|text| Clip::Text(text.into())),
        }
    }

    pub fn has_keys(text: &str) -> bool {
        !keys_in(text).is_empty()
    }
}

/// Where something is pasted.
#[derive(Clone)]
pub enum To {
    Terminal(String),
    Chat(String),
    /// A message to people. They get no file.
    People(Entity<Field>),
}

/// Keys that wait for a word of their person.
pub struct Keys {
    to: To,
    text: Rc<str>,
}

impl Keys {
    pub fn words(&self, cx: &App) -> (SharedString, SharedString) {
        let count = keys_in(&self.text).len();
        let title = match count {
            1 => t(cx, "keys.title_one"),
            _ => tf(cx, "keys.title", &[("count", &count.to_string())]),
        };
        (title, t(cx, if matches!(self.to, To::People(_)) { "keys.people" } else { "keys.agent" }))
    }
}

impl Shell {
    pub fn ask_about_keys(&mut self, to: To, text: Rc<str>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::Keys(Keys { to, text }), window, cx);
    }

    /// Something was pasted in a field: a chat's, or that of a message.
    pub fn on_clip(&mut self, to: To, clip: &Clip, window: &mut Window, cx: &mut Context<Self>) {
        match (clip, &to) {
            (Clip::Text(text), _) => self.ask_about_keys(to, text.clone(), window, cx),
            (Clip::Picture(_), To::People(_)) => self.say(t(cx, "picture.not_here"), None, true, cx),
            (Clip::Picture(image), To::Chat(id) | To::Terminal(id)) => {
                let id = id.clone();
                let Some(file) = self.keep_picture(image, cx) else { return };
                self.pictures.entry(id.clone()).or_default().push(file.clone());
                if let To::Terminal(_) = to {
                    self.put_in_terminal(&id, &file.display().to_string(), cx);
                }
                cx.notify();
            }
        }
    }

    fn keep_picture(&mut self, image: &Image, cx: &mut Context<Self>) -> Option<PathBuf> {
        let image = as_known(image, cx);
        let end = image.as_ref().and_then(|image| end_of(image.format));
        let refused = match (&image, end) {
            (Some(image), Some(_)) if image.bytes.len() > LARGEST => "picture.too_large",
            (Some(image), Some(end)) => match self.given.picture(end, &image.bytes) {
                Ok(file) => return Some(file),
                Err(_) => "picture.not_kept",
            },
            _ => "picture.unknown",
        };
        self.say(t(cx, refused), None, true, cx);
        None
    }

    fn put_in_terminal(&mut self, id: &str, text: &str, cx: &mut Context<Self>) -> bool {
        let view = self.views.get(id).filter(|_| self.has_a_tab(id)).map(|(view, _)| view.clone());
        let put = view.is_some_and(|view| view.update(cx, |view, cx| view.put_in(text, cx)));
        if !put {
            self.say(t(cx, "paste.nowhere"), None, true, cx);
        }
        put
    }

    /// What the person chose: `as_files`, or as it is.
    fn paste_keys(&mut self, as_files: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Keys(Keys { to, text })) = self.overlay.take() else { return };
        self.close_overlay(window, cx);
        let given = self.given.clone();
        let text: Option<String> = match as_files {
            true => without_keys(&text, |key| {
                let file = given.key(key).ok()?;
                Some(format!("(in the file {})", file.display()))
            }),
            false => Some(text.to_string()),
        };
        // Then it goes nowhere: the key was not to stand there.
        let Some(text) = text else { return self.say(t(cx, "keys.not_kept"), None, true, cx) };
        match to {
            To::Terminal(id) => {
                self.put_in_terminal(&id, &text, cx);
            }
            To::Chat(id) => {
                if let Some(field) = self.chat_field(&id) {
                    field.update(cx, |field, cx| field.insert(&text, cx));
                }
            }
            To::People(field) => field.update(cx, |field, cx| field.insert(&text, cx)),
        }
    }

    /// Cancel has the keyboard, and no button acts at once: as for several lines.
    pub fn draw_keys(&self, keys: &Keys, cx: &mut Context<Self>) -> Div {
        let (title, what) = keys.words(cx);
        let people = matches!(keys.to, To::People(_));
        let act = |id: &'static str, key: &str, kind: Kind, as_files: bool, cx: &mut Context<Self>| {
            button(id, t(cx, key), kind, cx).on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("sure") {
                    this.paste_keys(as_files, window, cx);
                }
            }))
        };
        let file = (!people).then(|| act("keys-file", "keys.as_file", Kind::Main, true, cx));
        let plain = act("keys-plain", "keys.plain", Kind::Plain, false, cx);
        let no = button("cancel", t(cx, "button.cancel"), Kind::Plain, cx).track_focus(&self.panel).on_click(cx.listener(
            |this, _, window, cx| {
                if this.steady("sure") {
                    this.leave_overlay(window, cx);
                }
            },
        ));
        let more = (!people).then(|| small(cx).mt(u(8.)).child(wrap(t(cx, "keys.file_hint")).line_height(u(18.))));
        body(480.)
            .child(self.draw_title(title, cx))
            .child(wrap(what).line_height(u(19.)))
            .children(more)
            .child(buttons().children(file).child(plain).child(no))
    }

    // ---- pictures ----

    /// The newest picture that a terminal got, small, in its head; a click shows all of them.
    pub fn draw_picture_sign(&self, id: &str, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.is_chat(id) {
            return None;
        }
        let pictures = self.pictures.get(id).filter(|all| !all.is_empty())?;
        let name = match pictures.len() {
            1 => t(cx, "picture.one"),
            count => tf(cx, "picture.many", &[("count", &count.to_string())]),
        };
        let of = id.to_owned();
        let sign = small(cx)
            .id("pictures")
            .debug_selector(|| format!("pictures {id}"))
            .role(Role::Button)
            .aria_label(name.clone())
            .tooltip(tip(name))
            .flex_none()
            .flex()
            .items_center()
            .gap(u(5.))
            .cursor_pointer()
            .child(thumb(pictures.last()?, 20., cx))
            .children((pictures.len() > 1).then(|| cut(SharedString::from(pictures.len().to_string()))));
        Some(sign.on_click(cx.listener(move |this, _, window, cx| {
            let all = this.pictures.get(&of).cloned().unwrap_or_default();
            this.show_pictures(all, window, cx);
        })))
    }

    fn show_pictures(&mut self, all: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::Pictures(all), window, cx);
    }

    /// The newest first.
    pub fn draw_pictures(&self, all: &[PathBuf], cx: &mut Context<Self>) -> Div {
        let shown = all.iter().rev().take(MOST).map(|file| {
            let picture = img(file.clone()).w_full().max_h(u(520.)).object_fit(ObjectFit::Contain);
            div()
                .debug_selector(|| format!("picture {}", name_of(file)))
                .mt(u(12.))
                .rounded(u(6.))
                .border_1()
                .border_color(c(theme(cx).line))
                .overflow_hidden()
                .child(picture.with_fallback(gone(cx)))
        });
        let shown: Vec<_> = shown.collect();
        body(720.).child(self.draw_title(t(cx, "picture.title"), cx)).children(shown)
    }

    /// Those that go with the next message of a chat, each with a button that takes it out.
    pub fn draw_waiting_pictures(&self, id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let pictures = self.pictures.get(id).filter(|all| !all.is_empty())?;
        let row = pictures.iter().enumerate().map(|(at, file)| {
            let of = id.to_owned();
            let out = icon_button(("picture-out", at), "close", t(cx, "picture.take_out"), cx);
            let out = out.on_click(cx.listener(move |this, _, _, cx| {
                if let Some(all) = this.pictures.get_mut(&of).filter(|all| at < all.len()) {
                    all.remove(at);
                }
                cx.notify();
            }));
            let card = div().debug_selector(|| format!("waits {at}")).flex().items_start().gap(u(2.));
            card.child(thumb(file, 56., cx)).child(out)
        });
        let row: Vec<_> = row.collect();
        Some(div().mb(u(8.)).flex().flex_wrap().gap(u(8.)).children(row))
    }

    /// What was said, with the pictures of it in the place of their files.
    pub fn draw_said_pictures(&self, number: u64, pictures: &[&Path], cx: &mut Context<Self>) -> Option<Div> {
        let row = pictures.iter().take(MOST).enumerate().map(|(at, file)| {
            let all = vec![file.to_path_buf()];
            let open = div().id((SharedString::from(format!("said-picture {number}")), at)).cursor_pointer();
            open.debug_selector(|| format!("said picture {}", name_of(file)))
                .role(Role::Button)
                .aria_label(t(cx, "picture.one"))
                .child(thumb(file, 160., cx))
                .on_click(cx.listener(move |this, _, window, cx| this.show_pictures(all.clone(), window, cx)))
        });
        let row: Vec<_> = row.collect();
        (!row.is_empty()).then(|| div().mt(u(6.)).flex().flex_wrap().gap(u(8.)).children(row))
    }

    /// The words of a message and its pictures, each in a line of its own.
    pub fn with_pictures(&mut self, id: &str, text: &str) -> String {
        let pictures = self.pictures.remove(id).unwrap_or_default();
        let files = pictures.iter().map(|file| file.display().to_string());
        let lines = Some(text.to_owned()).filter(|text| !text.is_empty()).into_iter().chain(files);
        lines.collect::<Vec<_>>().join("\n")
    }
}

fn thumb(file: &Path, high: f32, cx: &App) -> AnyElement {
    let picture = img(file.to_path_buf()).h(u(high)).max_w(u(high * 2.)).object_fit(ObjectFit::Contain);
    let frame = div().flex_none().rounded(u(4.)).border_1().border_color(c(theme(cx).line)).overflow_hidden();
    frame.child(picture.with_fallback(gone(cx))).into_any_element()
}

/// It goes by itself after some days.
fn gone(cx: &App) -> impl Fn() -> AnyElement + 'static {
    let words = t(cx, "picture.gone");
    move || div().px(u(6.)).child(words.clone()).into_any_element()
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn end_of(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Gif => Some("gif"),
        ImageFormat::Webp => Some("webp"),
        _ => None,
    }
}

/// A picture that agents can read. The system makes a PNG of any other when it is copied, so one that
/// is none is copied once more: the clipboard then has the same picture.
fn as_known(image: &Image, cx: &mut App) -> Option<Image> {
    if end_of(image.format).is_some() {
        return Some(image.clone());
    }
    cx.write_to_clipboard(ClipboardItem::new_image(image));
    let item = cx.read_from_clipboard()?;
    item.into_entries().find_map(|entry| match entry {
        ClipboardEntry::Image(image) if end_of(image.format).is_some() => Some(image),
        _ => None,
    })
}
