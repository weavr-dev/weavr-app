//! "Find in this terminal": the field over a pane, and opening web addresses.
use gpui::{AppContext, Context, Div, Entity, Stateful, Window, div, prelude::*};

use super::field::{Field, FieldEvent};
use super::parts::{icon_button, small, wrap};
use super::shell::Shell;
use super::style::{c, t, tf, theme, u};
use super::terminal::TerminalView;

impl Shell {
    /// Opens the field over a terminal, or goes back to it.
    pub fn open_find(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.views.get(id).map(|(view, _)| view.clone()) else {
            self.say(t(cx, "find.no_terminal"), None, false, cx);
            return self.focus_terminal(window, cx);
        };
        if let Some((_, field)) = self.find.clone().filter(|(of, _)| of == id && view.read(cx).find.is_some()) {
            field.update(cx, |field, cx| field.select_all(cx));
            return window.focus(&field.read(cx).focus.clone(), cx);
        }
        self.leave_find(cx);
        view.update(cx, |view, cx| view.open_find(cx));
        let field = cx.new(|cx| Field::new(t(cx, "cmd.find"), t(cx, "find.hint"), "", false, cx));
        cx.subscribe(&field, move |this, field, _: &FieldEvent, cx| {
            this.note_typed();
            let text = field.read(cx).text().to_owned();
            view.update(cx, |view, cx| view.find_text(&text, cx));
            cx.notify();
        })
        .detach();
        window.focus(&field.read(cx).focus.clone(), cx);
        self.find = Some((id.to_owned(), field));
        cx.notify();
    }

    fn leave_find(&mut self, cx: &mut Context<Self>) {
        let was = self.find.take().and_then(|(id, _)| self.views.get(&id).map(|(view, _)| view.clone()));
        if let Some(view) = was {
            view.update(cx, |view, cx| view.close_find(cx));
        }
        cx.notify();
    }

    /// Whether the field has the keyboard.
    pub fn finding(&self, window: &Window, cx: &gpui::App) -> bool {
        self.overlay.is_none() && self.find.as_ref().is_some_and(|(_, field)| field.read(cx).focus.is_focused(window))
    }

    pub fn find_key(&mut self, key: &str, shift: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "escape" => {
                self.leave_find(cx);
                self.focus_terminal(window, cx);
            }
            "enter" => self.find_next(!shift, cx),
            "up" => self.find_next(true, cx),
            "down" => self.find_next(false, cx),
            _ => return false,
        }
        true
    }

    fn find_next(&mut self, older: bool, cx: &mut Context<Self>) {
        let view = self.find.as_ref().and_then(|(id, _)| self.views.get(id)).map(|(view, _)| view.clone());
        if let Some(view) = view {
            view.update(cx, |view, cx| view.find_next(older, cx));
            cx.notify();
        }
    }

    /// The field at the top right of the pane that is searched. The program keeps its size.
    pub fn draw_find_bar(&self, id: &str, view: &Entity<TerminalView>, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (_, field) = self.find.as_ref().filter(|(of, _)| of == id)?;
        let t_ = theme(cx);
        let find = view.read(cx).find.as_ref()?;
        let count = match find.number() {
            _ if find.is_empty() => None,
            Some((at, all)) => Some(tf(cx, "find.count", &[("at", &at.to_string()), ("all", &all.to_string())])),
            None => Some(t(cx, "find.none")),
        };
        let frame = div().flex_1().min_w(u(80.)).h(u(26.)).px(u(8.)).flex().items_center().bg(c(t_.screen));
        let frame = frame.border_1().border_color(c(t_.accent)).rounded(u(4.)).child(field.clone());
        let older = icon_button("find-older", "up", t(cx, "find.older"), cx)
            .on_click(cx.listener(|this, _, _, cx| this.find_next(true, cx)));
        let newer = icon_button("find-newer", "down", t(cx, "find.newer"), cx)
            .on_click(cx.listener(|this, _, _, cx| this.find_next(false, cx)));
        let close = icon_button("find-close", "close", t(cx, "button.close"), cx).on_click(cx.listener(|this, _, window, cx| {
            this.leave_find(cx);
            this.focus_terminal(window, cx);
        }));
        let bar = div()
            .id("find")
            .debug_selector(|| "find bar".into())
            .occlude()
            .w(u(340.))
            .max_w_full()
            .p(u(6.))
            .flex()
            .items_center()
            .gap(u(6.));
        let bar = bar.bg(c(t_.raised)).border_1().border_color(c(t_.border)).rounded(u(6.));
        Some(
            bar.child(frame).children(count.map(|n| small(cx).flex_none().child(wrap(n)))).child(older).child(newer).child(close),
        )
    }

    /// Opens a web address that stood whole on the screen, and says which.
    pub fn open_link(&mut self, address: &str, cx: &mut Context<Self>) {
        self.say(tf(cx, "link.opening", &[("address", address)]), None, false, cx);
        cx.open_url(address);
    }
}
