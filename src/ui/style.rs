//! Colours, texts and sizes for everything that is drawn, from one place.
use std::borrow::Cow;
use std::rc::Rc;

use gpui::{
    App, AssetSource, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, Global, Hsla, Pixels, Rems, SharedString, px, rgb,
};
use weavr_app_model::mac::MAC;
use weavr_app_model::text::{Lang, Texts};
use weavr_app_model::theme::{self, Theme};

/// Words of the interface; Windows 10 has only the second. The toolkit knows a Mac's own font by
/// this name.
pub const UI_FONT: &str = if MAC { ".SystemUIFont" } else { "Segoe UI Variable Text" };
pub const UI_FALLBACK: &str = if MAC { "Helvetica Neue" } else { "Segoe UI" };
pub const TITLE_FONT: &str = if MAC { ".SystemUIFont" } else { "Segoe UI Variable Display" };
/// Words in terminals. Every Mac has Menlo; without the first one the toolkit takes Helvetica.
pub const MONO: &str = if MAC { "Menlo" } else { "Cascadia Mono" };
pub const MONO_FALLBACK: &str = if MAC { "Monaco" } else { "Consolas" };
const SYMBOLS: &str = if MAC { "Apple Symbols" } else { "Segoe UI Symbol" };

/// The length `u(1.)` stands for this many parts of what the window calls a rem.
pub const REM: f32 = 16.;

/// A length in pixels as drawn; it grows with the text size a person set in Windows.
pub fn u(length: f32) -> Rems {
    gpui::rems(length / REM)
}

pub struct Style {
    pub theme: Theme,
    pub texts: Rc<Texts>,
    pub text_size: u8,
    /// Windows' text size, 1 as drawn.
    pub scale: f32,
    /// The font of terminals and the panes' corners, as the chosen design says.
    pub font: SharedString,
    pub radius: f32,
}

impl Global for Style {}

impl Style {
    pub fn new(dark: bool, lang: Lang, text_size: u8) -> Style {
        let theme = if dark { theme::DARK } else { theme::LIGHT };
        Style { theme, texts: Rc::new(Texts::new(lang)), text_size, scale: 1., font: MONO.into(), radius: 0. }
    }
}

/// The size of the text in terminals.
pub fn mono_size(cx: &App) -> Pixels {
    let style = cx.global::<Style>();
    px(f32::from(style.text_size) * style.scale)
}

pub fn theme(cx: &App) -> Theme {
    cx.global::<Style>().theme
}

pub fn c(rgb_value: u32) -> Hsla {
    rgb(rgb_value).into()
}

/// The text called `key` in the chosen language.
pub fn t(cx: &App, key: &str) -> SharedString {
    cx.global::<Style>().texts.get(key).into()
}

pub fn tf(cx: &App, key: &str, values: &[(&str, &str)]) -> SharedString {
    cx.global::<Style>().texts.with(key, values).into()
}

pub fn ui_font(weight: FontWeight) -> Font {
    Font {
        family: UI_FONT.into(),
        features: FontFeatures::default(),
        fallbacks: Some(FontFallbacks::from_fonts(vec![UI_FALLBACK.into()])),
        weight,
        style: FontStyle::Normal,
    }
}

pub fn mono_font(bold: bool, italic: bool, cx: &App) -> Font {
    Font {
        family: cx.global::<Style>().font.clone(),
        // Joined signs would break the grid.
        features: FontFeatures::disable_ligatures(),
        // Named before the system's own choice, which draws a check mark as a colour picture.
        fallbacks: Some(FontFallbacks::from_fonts(vec![MONO.into(), MONO_FALLBACK.into(), SYMBOLS.into()])),
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
    }
}

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[$(($name, include_bytes!(concat!("../../assets/icons/", $name, ".svg")))),*];
    };
}

icons!(
    "sign-waiting",
    "sign-working",
    "sign-done",
    "sign-failed",
    "sign-quiet",
    "sign-background",
    "bar-waiting",
    "bar-working",
    "bar-done",
    "bar-quiet",
    "close",
    "split",
    "plus",
    "find",
    "settings",
    "right",
    "down",
    "up",
    "column",
    "folder",
    "people",
    "question",
    "info",
    "star",
    "shared",
    "eye",
    "eye-reads",
    "pupil",
    "pin",
    "browser",
    "back",
    "terminal",
    "menu",
    "win-min",
    "win-max",
    "win-restore",
    "win-close",
    "mark-a",
    "mark-b",
    "switch-on",
    "switch-off",
    "at",
    "slash",
    "hash",
    "smile",
    "pull-request",
    "draft",
    "issue",
    "merged",
    "branch",
    "check",
    "cross",
    "clock",
    "sent-one",
    "sent-all",
    "sent-read",
    "sent-late",
    "comment",
    "tag",
    "bolt",
    "filter",
    "play",
    "pause",
    "bell",
    "bin",
    "grip",
    "artifact",
    "mods",
    "agents",
);

pub fn has_icon(name: &str) -> bool {
    ICONS.iter().any(|(known, _)| *known == name)
}

/// The icon a mod names, if it may use it.
pub fn known_icon(name: &str) -> Option<&'static str> {
    let may = weavr_app_model::parts::ICONS.contains(&name);
    ICONS.iter().map(|(known, _)| *known).find(|known| may && *known == name)
}

/// The icons, which are part of the program.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(name, _)| *name == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| SharedString::from(*name)).collect())
    }
}
