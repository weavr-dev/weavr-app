//! One kind request for a star at GitHub (`arrange-7`): a line over the terminals, once in the life of
//! an installation. It comes when somebody has looked at what an agent finished without them, for then
//! Weavr was just of use. Nothing depends on the star, and nobody is asked or told whether it was given.
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, Context, Div, Stateful, Window, div, prelude::*};
use weavr_app_model::star::Star as Kept;
use weavr_app_model::watch::Mark;

use super::parts::{Kind, button, icon, icon_button, wrap};
use super::shell::{Service, Shell, in_front, now_ms};
use super::style::{c, t, theme, u};
use super::unsent::write_whole;

const PAGE: &str = "https://github.com/weavr-dev/weavr";
/// So long it may still come after Weavr was of use; then it waits for the next time.
const MOMENT: Duration = Duration::from_secs(60);
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub struct Star {
    file: PathBuf,
    pub kept: Kept,
    of_use: Option<Instant>,
    on_screen: bool,
}

/// The file about it, beside that of the settings.
pub fn file_beside(settings: &Path) -> PathBuf {
    let name = settings.file_stem().unwrap_or_default().to_string_lossy();
    settings.with_file_name(format!("{name}-star.json"))
}

/// The day on the clock of this computer, from 1970 on.
pub fn today() -> i64 {
    crate::clock::local(now_ms()).div_euclid(DAY_MS)
}

impl Star {
    pub fn new(settings: &Path) -> Star {
        let file = file_beside(settings);
        let kept = match std::fs::read_to_string(&file) {
            Ok(text) => Kept::read(Some(&text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Kept::read(None),
            // It is there, and what it says is not known.
            Err(_) => Kept::read(Some("")),
        };
        Star { file, kept, of_use: None, on_screen: false }
    }

    pub fn was_of_use(&mut self, now: Instant) {
        self.of_use = Some(now);
    }

    fn write(&self) -> bool {
        write_whole(&self.file, &self.kept.write()).is_ok()
    }
}

impl Shell {
    /// With every look. A window that nobody has in front of them is not used.
    pub fn note_the_day(&mut self, window: &Window) {
        if in_front(window) && self.star.kept.used_on(today()) {
            // If it was not kept, this day counts again in the next window.
            self.star.write();
        }
    }

    /// An agent, a teammate or a mod waits for the person, or another line has something to say.
    fn star_would_disturb(&self) -> bool {
        let waits = self.terminals.iter().any(|terminal| terminal.mark == Some(Mark::Waiting));
        waits || self.is_asked_something() || self.has_other_band()
    }

    pub fn has_star_band(&self) -> bool {
        self.star.on_screen && self.open.is_some() && !self.star_would_disturb()
    }

    /// Looked at together with the question about the daily count, which comes first.
    pub fn mind_the_star(&mut self, window: &Window, cx: &mut Context<Self>) {
        let lately = |at| self.shown.now().saturating_duration_since(at) < MOMENT;
        if !self.star.kept.may_come() || !self.star.of_use.is_some_and(lately) || !matches!(self.service, Service::Up) {
            return;
        }
        if self.star_would_disturb() || self.has_band() || !self.nobody_is_busy(window) {
            return;
        }
        // Before it is seen: it never comes twice, also if the computer goes off now.
        self.star.kept.shown = true;
        self.star.on_screen = self.star.write();
        cx.notify();
    }

    /// With every frame. What it makes room for does not bring it back.
    pub fn star_stands_back(&mut self) {
        self.star.on_screen &= !self.star_would_disturb();
    }

    fn answer_star(&mut self, gives: bool, cx: &mut Context<Self>) {
        // The line comes by itself, over what somebody was about to click.
        if !self.steady("band") {
            return;
        }
        self.star.on_screen = false;
        if gives {
            cx.open_url(PAGE);
        }
        cx.notify();
    }

    pub fn draw_star_band(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let accent = c(theme(cx).accent);
        let words = t(cx, "star.ask");
        let give = button("star-give", t(cx, "star.give"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, _, cx| this.answer_star(true, cx)));
        let never = button("star-never", t(cx, "teach.never"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, _, cx| this.answer_star(false, cx)));
        let close = icon_button("star-close", "close", t(cx, "button.close"), cx)
            .debug_selector(|| "close star".into())
            .on_click(cx.listener(|this, _, _, cx| this.answer_star(false, cx)));
        let buttons = [give, never, close].map(IntoElement::into_any_element).into();
        let said = div().child(wrap(words.clone()));
        self.band(theme(cx).accent, icon("star", 18., accent), words, said, buttons, window, cx)
    }
}

/// On the page About it is always there.
pub fn star_line(cx: &App) -> Div {
    let line = button("star-about", t(cx, "star.about"), Kind::Plain, cx)
        .border_color(gpui::transparent_black())
        .text_color(c(theme(cx).muted))
        // Its words begin where those above it do.
        .px_0()
        .on_click(|_, _, cx| cx.open_url(PAGE));
    div().mt(u(4.)).flex().child(line)
}
