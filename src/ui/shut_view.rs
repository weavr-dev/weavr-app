//! The small window that says why Weavr does not open, and what to do. There is no other window
//! then, and without it nobody would see more than nothing.
use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, Pixels, SharedString, Size, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use weavr_app_model::settings::Settings;

use super::mac;
use super::parts::{Kind, button, logo, telling, wrap};
use super::shell::style_for;
use super::stops::Stops;
use super::style::{Assets, REM, c, t, tf, theme, u, ui_font};
use crate::door::Shut;
use crate::program::NAME;
use crate::text_scale::text_scale;

pub struct ShutView {
    focus: FocusHandle,
    /// What is the matter.
    what: SharedString,
    /// What the person can do about it.
    help: SharedString,
    /// On a line of its own: it is long and has no places to break.
    folder: Option<SharedString>,
}

/// Shows it and comes back when it was read.
pub fn tell(shut: &Shut, settings: &Settings, app_id: &str) {
    let words = Words::of(shut);
    let (settings, app_id) = (settings.clone(), app_id.to_owned());
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        cx.set_app_identity(&app_id, "Weavr");
        let scale = text_scale();
        let mut style = style_for(&settings, cx.window_appearance());
        style.scale = scale;
        cx.set_global(style);
        mac::menu(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, ShutView::size(scale), cx))),
            titlebar: Some(TitlebarOptions { title: Some("Weavr".into()), ..Default::default() }),
            is_resizable: false,
            is_minimizable: false,
            app_id: Some(app_id.clone()),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| cx.new(|cx| ShutView::new(&words, scale, window, cx)));
        cx.spawn(async move |cx| {
            if opened.await.is_err() {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Keys of the catalog for one reason.
pub struct Words {
    what: &'static str,
    help: &'static str,
    folder: Option<String>,
}

impl Words {
    pub fn of(shut: &Shut) -> Words {
        let (what, help, folder) = match shut {
            Shut::NoAnswer => ("shut.no_answer", "shut.no_answer_help", None),
            Shut::NotAllowed => ("shut.not_allowed", "shut.not_allowed_help", None),
            Shut::Folder(folder, _) => ("shut.folder", "shut.folder_help", Some(folder.display().to_string())),
        };
        Words { what, help, folder }
    }
}

impl ShutView {
    /// Room for the longest of the texts, in both languages (`tests/fit.rs`).
    pub fn size(scale: f32) -> Size<Pixels> {
        size(px(480. * scale), px(230. * scale))
    }

    pub fn new(words: &Words, scale: f32, window: &mut Window, cx: &mut Context<Self>) -> ShutView {
        if !cx.has_global::<Stops>() {
            cx.set_global(Stops::default());
        }
        window.set_rem_size(px(REM * scale));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let file = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let (app, service) = (file(NAME), file("weavr-core"));
        let values = [("app", app.as_str()), ("service", service.as_str())];
        let folder = words.folder.clone().map(SharedString::from);
        ShutView { focus, what: t(cx, words.what), help: tf(cx, words.help, &values), folder }
    }

    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The Enter that started this program may still be held.
        if !ev.is_held && matches!(ev.keystroke.key.as_str(), "enter" | "escape") {
            cx.stop_propagation();
            window.remove_window();
        }
    }
}

impl Render for ShutView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t_ = theme(cx);
        let close = button("close", t(cx, "button.close"), Kind::Main, cx).on_click(|_, window, _| window.remove_window());
        let words = div()
            .debug_selector(|| "shut words".into())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(wrap(self.what.clone()).font_weight(FontWeight::SEMIBOLD))
            .children(self.folder.clone().map(wrap))
            .child(wrap(self.help.clone()));
        let spoken = [Some(self.what.clone()), self.folder.clone(), Some(self.help.clone())];
        telling(div().id("shut"), spoken.into_iter().flatten().collect::<Vec<_>>().join(" "))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(12.))
            .font(ui_font(FontWeight::NORMAL))
            .text_size(u(13.))
            .line_height(u(19.))
            .text_color(c(t_.text))
            .bg(c(t_.raised))
            .child(
                // A long folder can be scrolled; the button is always there.
                div()
                    .id("words")
                    .debug_selector(|| "shut seen".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().flex().gap(u(16.)).child(logo(40., cx)).child(words)),
            )
            .child(div().flex_none().flex().justify_end().child(close))
    }
}
