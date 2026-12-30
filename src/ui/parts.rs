//! The few parts all screens are built from.
use gpui::accesskit::Live;
use gpui::{
    AnyView, App, Context, Div, ElementId, FontWeight, Hsla, Pixels, Role, SharedString, Stateful, Svg, Window, div, prelude::*,
    svg,
};
use weavr_app_model::watch::Mark;

use super::stops::stop;
use super::style::{c, theme, u};

pub fn icon(name: &'static str, size: f32, colour: Hsla) -> Svg {
    // One that is not part of the program would be drawn as nothing.
    debug_assert!(super::style::has_icon(name), "no icon {name}");
    svg().path(name).size(u(size)).flex_none().text_color(colour)
}

/// The sign of what an agent does. Always beside its words, or in a row that says them.
pub fn sign(mark: Option<Mark>, size: f32, cx: &App) -> Svg {
    let t = theme(cx);
    let (name, colour) = match mark {
        Some(Mark::Waiting) => ("sign-waiting", t.warning),
        Some(Mark::Done) => ("sign-done", t.accent),
        Some(Mark::Background) => ("sign-background", t.working),
        Some(_) => ("sign-working", t.working),
        None => ("sign-quiet", t.muted),
    };
    icon(name, size, c(colour))
}

/// One bar of the weave.
pub fn bar(mark: Option<Mark>, cx: &App) -> Svg {
    let t = theme(cx);
    let (name, colour) = match mark {
        Some(Mark::Waiting) => ("bar-waiting", t.warning),
        Some(Mark::Done) => ("bar-done", t.accent),
        Some(_) => ("bar-working", t.working),
        None => ("bar-quiet", t.border),
    };
    svg().path(name).w(u(13.)).h(u(22.)).flex_none().text_color(c(colour))
}

/// The logo, `width` pixels wide.
pub fn logo(width: f32, cx: &App) -> Div {
    let (a, b) = theme(cx).ribbon;
    let layer = |name, colour| svg().path(name).absolute().top_0().left_0().w(u(width)).h(u(width * 0.558)).text_color(c(colour));
    div().relative().flex_none().w(u(width)).h(u(width * 0.558)).child(layer("mark-a", a)).child(layer("mark-b", b))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// The one thing the screen is for; at most one at a time.
    Main,
    Danger,
}

/// A button with words. It can be reached with Tab and pressed with Enter or Space.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: Kind, cx: &App) -> Stateful<Div> {
    let t = theme(cx);
    let (id, label) = (id.into(), label.into());
    let (back, edge, word) = match kind {
        Kind::Plain => (gpui::transparent_black(), c(t.border), c(t.text)),
        Kind::Main => (c(t.accent), c(t.accent), c(t.on_fill)),
        Kind::Danger => (gpui::transparent_black(), c(t.danger), c(t.danger)),
    };
    let button = div()
        .id(id.clone())
        // For the tests of the window; nothing in a release.
        .debug_selector(|| format!("button {label}"))
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .h(u(30.))
        .px(u(14.))
        .flex()
        .items_center()
        .rounded(u(5.))
        .border_1()
        .border_color(edge)
        .bg(back)
        .text_color(word)
        .when(kind == Kind::Main, |d| d.font_weight(FontWeight::SEMIBOLD))
        .when(kind != Kind::Main, |d| d.hover(|d| d.bg(c(t.select))))
        .when(kind == Kind::Main, |d| d.hover(|d| d.opacity(0.9)))
        .focus_visible(|d| d.border_color(c(t.text)).border_2())
        .cursor_pointer()
        .child(label);
    stop(button, id, cx)
}

/// A small button that is only an icon; `name` is what a screen reader says.
pub fn icon_button(id: impl Into<ElementId>, picture: &'static str, name: SharedString, cx: &App) -> Stateful<Div> {
    let t = theme(cx);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .flex_none()
        .w(u(26.))
        .h(u(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(u(4.))
        .hover(|d| d.bg(c(t.select)))
        .cursor_pointer()
        .child(icon(picture, 16., c(t.muted)))
}

/// Text that is cut with an ellipsis when it does not fit.
pub fn cut(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    tagged("cut", &text).overflow_hidden().text_ellipsis().whitespace_nowrap().child(text)
}

/// Text that takes as many lines as it needs, and never more width than there is.
pub fn wrap(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    tagged("words", &text).child(text)
}

/// `tests/fit.rs` finds texts by this and looks whether they have the room they need.
fn tagged(how: &str, text: &str) -> Div {
    div().min_w_0().debug_selector(|| format!("{how} {text}"))
}

/// A screen reader says `words` when this part comes, and again when they change: for what appears
/// while the keyboard is somewhere else.
pub fn said(part: Stateful<Div>, words: impl Into<SharedString>) -> Stateful<Div> {
    let part = part.role(Role::Status).aria_label(words);
    part.a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
}

/// The same for a part with buttons in it: told are the words, not each button too.
pub fn telling(part: Stateful<Div>, words: impl Into<SharedString>) -> Stateful<Div> {
    telling_with(part, words, "")
}

/// With what is read after the words, and does not make them be said again when it changes.
pub fn telling_with(part: Stateful<Div>, words: impl Into<SharedString>, about: impl Into<SharedString>) -> Stateful<Div> {
    let about = about.into();
    let words = said(div().id("said").absolute().size_0(), words);
    part.child(words.when(!about.is_empty(), |d| d.aria_description(about)))
}

/// Plain text that a screen reader finds when it goes over the page.
pub fn read(part: Div, words: SharedString) -> Stateful<Div> {
    part.id(words.clone()).role(Role::Label).aria_label(words)
}

/// What is chosen in a list, for a screen reader, while the keyboard is in the field above it.
pub fn said_chosen(words: impl Into<SharedString>) -> Stateful<Div> {
    said(div().id("chosen").absolute().size_0(), words)
}

pub fn small(cx: &App) -> Div {
    div().text_size(u(12.)).line_height(u(16.)).text_color(c(theme(cx).muted))
}

pub fn line(cx: &App) -> Div {
    div().h(u(1.)).flex_none().bg(c(theme(cx).line))
}

struct Tip {
    words: SharedString,
    /// So far below the pointer they begin.
    below: Pixels,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let words = div().px(u(8.)).py(u(4.)).bg(c(t.raised)).border_1().border_color(c(t.border)).rounded(u(4.));
        let words = words.text_color(c(t.text)).text_size(u(12.)).child(wrap(self.words.clone()));
        div().pt(self.below).child(words)
    }
}

/// A few words beside the pointer when it rests on a part.
pub fn tip(words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let words = words.into();
    move |_, cx| cx.new(|_| Tip { words: words.clone(), below: Pixels::ZERO }).into()
}

/// The same words, so far below the pointer that a part of this `height` stays in sight.
pub fn tip_under(height: f32, words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let words = words.into();
    move |window, cx| {
        let below = u(height).to_pixels(window.rem_size());
        cx.new(|_| Tip { words: words.clone(), below }).into()
    }
}

/// The same words, but none of them above `top`: they do not cover the part that they are about.
pub fn tip_from(top: Pixels, words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let words = words.into();
    move |window, cx| {
        let below = (top - window.mouse_position().y).max(Pixels::ZERO);
        cx.new(|_| Tip { words: words.clone(), below }).into()
    }
}
