//! Pasting into a terminal (`session-7`, P-3 to P-10). A program that asked for it gets the text as
//! one paste. Any other would run each line at once, so the person is asked first when there is a
//! line break.
use std::rc::Rc;

use gpui::{Context, Div, Image, SharedString, Window, div, prelude::*};
use weavr_types::is_shown;

use super::clips::{Clip, To};
use super::dialogs::{body, buttons};
use super::overlay::Overlay;
use super::parts::{Kind, button, cut, wrap};
use super::shell::Shell;
use super::style::{c, mono_font, t, tf, theme, u};

/// Bytes of a paste; more is not sent.
pub const MOST: usize = 4 << 20;
/// Lines that the question shows, and the signs of each.
const LINES: usize = 5;
const SIGNS: usize = 64;

/// What a paste comes to where it is not sent at once.
pub enum Paste {
    /// It has several lines, or one that would run.
    Asks(Rc<str>),
    TooLong,
    /// No program runs there.
    Nowhere,
    /// For an agent: something in it looks like a key.
    Keys(Rc<str>),
    Picture(Rc<Image>),
    /// A picture, where no agent is.
    NoAgent,
}

/// Lines that wait for a yes, and the one terminal they are meant for.
pub struct Lines {
    pub id: String,
    text: Rc<str>,
}

impl Lines {
    pub fn new(id: String, text: Rc<str>) -> Lines {
        Lines { id, text }
    }

    fn shown(&self) -> (usize, Vec<SharedString>) {
        let text = self.text.replace("\r\n", "\n").replace('\r', "\n");
        let count = text.lines().count();
        let mut lines: Vec<SharedString> = text.lines().take(LINES).map(|line| visible(line).into()).collect();
        if count > LINES {
            lines.push("…".into());
        }
        (count, lines)
    }

    /// The title, what a yes does, and the first lines.
    pub fn words(&self, cx: &gpui::App) -> (SharedString, SharedString, Vec<SharedString>) {
        let (count, lines) = self.shown();
        if count == 1 {
            return (t(cx, "paste.title_one"), t(cx, "paste.runs_one"), lines);
        }
        (tf(cx, "paste.title", &[("count", &count.to_string())]), t(cx, "paste.runs"), lines)
    }
}

/// A line as a person sees it: what would hide or turn letters has a sign in its place.
fn visible(line: &str) -> String {
    let sign = |c: char| match c {
        '\t' => ' ',
        '\0'..='\u{1f}' => char::from_u32(0x2400 + u32::from(c)).unwrap_or('\u{fffd}'),
        c if is_shown(c) => c,
        _ => '\u{fffd}',
    };
    let more = if line.chars().nth(SIGNS).is_some() { "…" } else { "" };
    line.chars().take(SIGNS).map(sign).chain(more.chars()).collect()
}

impl Shell {
    pub fn on_paste(&mut self, id: &str, paste: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        match paste {
            Paste::Asks(text) => {
                self.open_overlay(Overlay::Paste(Lines::new(id.to_owned(), text.clone())), window, cx);
            }
            Paste::Keys(text) => self.ask_about_keys(To::Terminal(id.to_owned()), text.clone(), window, cx),
            Paste::Picture(image) => self.on_clip(To::Terminal(id.to_owned()), &Clip::Picture(image.clone()), window, cx),
            Paste::NoAgent => self.say(t(cx, "picture.no_agent"), None, true, cx),
            Paste::TooLong => self.say(t(cx, "paste.too_long"), None, true, cx),
            Paste::Nowhere => self.say(t(cx, "paste.nowhere"), None, true, cx),
        }
    }

    /// The person said yes. Only the terminal they were asked about gets it, and only in a pane:
    /// it may run on in the background, where nobody would see what the lines do.
    fn paste_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Paste(lines)) = self.overlay.take() else { return };
        self.close_overlay(window, cx);
        let view = self.views.get(&lines.id).filter(|_| self.has_a_tab(&lines.id)).map(|(view, _)| view.clone());
        if !view.is_some_and(|view| view.update(cx, |view, cx| view.put_in(&lines.text, cx))) {
            self.say(t(cx, "paste.nowhere"), None, true, cx);
        }
    }

    /// Cancel has the keyboard. Neither button acts at once: whoever pastes and presses Enter in one
    /// go did not mean them.
    pub fn draw_paste(&self, lines: &Lines, cx: &mut Context<Self>) -> Div {
        let (title, runs, first) = lines.words(cx);
        let yes = button("paste", t(cx, "paste.yes"), Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
            if this.steady("sure") {
                this.paste_lines(window, cx);
            }
        }));
        let no = button("cancel", t(cx, "button.cancel"), Kind::Plain, cx).track_focus(&self.panel).on_click(cx.listener(
            |this, _, window, cx| {
                if this.steady("sure") {
                    this.leave_overlay(window, cx);
                }
            },
        ));
        let text = div().mt(u(10.)).pl(u(10.)).border_l_2().border_color(c(theme(cx).muted)).font(mono_font(false, false, cx));
        let text = text.text_size(u(12.)).children(first.into_iter().map(|line| cut(line).h(u(18.))));
        body(480.)
            .child(self.draw_title(title, cx))
            .child(wrap(runs).line_height(u(19.)))
            .child(text)
            .child(buttons().child(yes).child(no))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn shown(text: &str) -> (usize, Vec<String>) {
        let (count, lines) = Lines::new("s".into(), text.into()).shown();
        (count, lines.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn lines_are_counted_as_a_shell_would_run_them() {
        for (text, count) in [("a\n", 1), ("\r\n", 1), ("a\r\nb", 2), ("a\rb\r", 2), ("a\n\nb\n", 3)] {
            assert_eq!(shown(text).0, count, "{text:?}");
        }
    }

    #[test]
    fn nothing_in_the_text_hides_or_turns_what_is_read() {
        assert_eq!(visible("rm\t-r \u{202e}x\u{7}\u{200b}\u{7f}"), "rm -r \u{fffd}x\u{2407}\u{fffd}\u{fffd}");
        assert_eq!(visible(&"a".repeat(SIGNS)), "a".repeat(SIGNS));
        assert_eq!(visible(&"a".repeat(SIGNS + 1)), format!("{}…", "a".repeat(SIGNS)));
        assert_eq!(shown("1\n2\n3\n4\n5\n6"), (6, ["1", "2", "3", "4", "5", "…"].map(String::from).to_vec()));
    }
}
