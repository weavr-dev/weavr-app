//! Whether Claude Code opens with its history in the terminal (`session-14`): the switch, which is the
//! service's, a label in the head of a terminal that has no history bar all the same, and a note that
//! says it once.
use gpui::{ClickEvent, Context, Div, MouseButton, Role, SharedString, Stateful, Window, div, prelude::*};
use weavr_client::{Request, Response};
use weavr_types::Provider;

use super::count_view::fixed;
use super::keyboard::Offer;
use super::overlay::Page;
use super::parts::{cut, icon, small, tip_from};
use super::settings_view::{note, setting, switch};
use super::shell::{FAILURE_SHOWN, Service, Shell, in_front};
use super::style::{Style, c, t, theme, u};

/// The contract of a service that knows the switch.
const KNOWS: u32 = 24;
/// In a pane that is narrower only the sign stays of the label.
const WORDS_FROM: f32 = 520.;

/// The switch as the service said it last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    pub on: bool,
    /// The person has set the variable themselves, and the switch changes nothing.
    pub own_variable: bool,
}

/// Why there is no history bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// It was open before, or somebody turned the full screen on in it.
    Before,
    /// The service cannot do anything about it.
    OldService,
}

impl Shell {
    fn knows_history(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_history() {
            self.history = None;
            return;
        }
        self.try_ask(Request::HistoryBar, window, cx, |this, reply, _, cx| {
            // While a press is on its way its answer counts.
            if let Ok(Response::HistoryBar { on, own_variable }) = reply
                && !this.history_moves
            {
                this.history = Some(Switch { on, own_variable });
                cx.notify();
            }
        });
    }

    fn set_history(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.history_moves || !self.steady("history") {
            return;
        }
        self.history_moves = true;
        self.try_ask(Request::HistoryBarSet { on }, window, cx, |this, reply, window, cx| {
            this.history_moves = false;
            match reply {
                Ok(Response::HistoryBar { on, own_variable }) => {
                    this.history = Some(Switch { on, own_variable });
                    // Whoever moved it knows of it.
                    this.set(window, cx, |s| s.history_told = true);
                }
                Ok(_) => {}
                Err(code) => this.say_refusal(&code, cx),
            }
            cx.notify();
        });
    }

    /// Whether Claude Code is in a terminal, and whether it fills the whole screen there.
    fn fills_the_screen(&self, id: &str, cx: &gpui::App) -> Option<bool> {
        self.watch.agent(id).filter(|agent| *agent == Provider::ClaudeCode.name())?;
        let (view, _) = self.views.get(id)?;
        Some(view.read(cx).has_whole_screen())
    }

    fn without_history(&self, id: &str, cx: &gpui::App) -> Option<Why> {
        if !self.settings.history_label || !self.fills_the_screen(id, cx)? {
            return None;
        }
        match self.history {
            None if !self.knows_history() => Some(Why::OldService),
            // Whoever turned it off, or set it elsewhere, wants it so.
            Some(Switch { on: true, own_variable: false }) => Some(Why::Before),
            _ => None,
        }
    }

    /// The label in the head of a pane. It leads to the switch by a click and never by itself.
    pub fn draw_no_history(&self, id: &str, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let why = match self.without_history(id, cx)? {
            Why::Before => t(cx, "pane.no_history_before"),
            Why::OldService => t(cx, "pane.no_history_old"),
        };
        let scale = cx.global::<Style>().scale;
        let (view, _) = self.views.get(id)?;
        let bounds = view.read(cx).bounds;
        // The head ends where the terminal begins.
        let (wide, head_ends) = (f32::from(bounds.size.width) >= WORDS_FROM * scale, bounds.top());
        let (name, t_) = (t(cx, "pane.no_history"), theme(cx));
        let label = small(cx)
            .id("no-history")
            .debug_selector(|| format!("no history {id}"))
            .role(Role::Button)
            .aria_label(format!("{name}. {why}"))
            .tooltip(tip_from(head_ends, why))
            .flex_none()
            .flex()
            .items_center()
            .gap(u(5.))
            .h(u(22.))
            .px(u(if wide { 8. } else { 4. }))
            .rounded(u(11.))
            .border_1()
            .border_color(c(t_.warning))
            .bg(c(t_.warning).opacity(0.14))
            .text_color(c(t_.warning))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(icon("info", 14., c(t_.warning)))
            .children(wide.then(|| cut(name)));
        // The head below it is not meant: it is carried.
        let label = label.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        Some(label.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_settings_page(Page::Terminals, window, cx))))
    }

    /// First on the page: a click on the label leads there.
    pub fn draw_history_switch(&self, cx: &mut Context<Self>) -> Div {
        let name = t(cx, "terminals.history");
        let row = |control: gpui::AnyElement| setting("terminals.history", "terminals.history_hint", control, cx);
        let first = match self.history {
            _ if !self.knows_history() => row(div().into_any_element()),
            Some(Switch { on, own_variable: false }) => {
                let switch = switch("history", on, name, cx);
                row(switch.on_click(cx.listener(move |this, _, window, cx| this.set_history(!on, window, cx))).into_any_element())
            }
            _ => row(fixed("history", name, cx).into_any_element()),
        };
        let says = match self.history {
            _ if !self.knows_history() => Some("terminals.history_old"),
            Some(Switch { own_variable: true, .. }) => Some("terminals.history_own"),
            _ => None,
        };
        let may_say = !self.knows_history() || self.history == Some(Switch { on: true, own_variable: false });
        let label = may_say.then(|| {
            self.flag("history-label", "terminals.history_label", "terminals.history_label_hint", |s| &mut s.history_label, cx)
        });
        div().child(first).children(says.map(|says| note(t(cx, says), cx))).children(label)
    }

    /// With every look: says once that Claude Code opened so, when it is before the person's eyes.
    pub fn tell_of_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new = !self.settings.history_told && self.settings.messages;
        let on = self.history == Some(Switch { on: true, own_variable: false });
        if !new || !on || self.overlay.is_some() || !in_front(window) || !matches!(self.service, Service::Up) {
            return;
        }
        let shown = self.shown_terminals();
        if !shown.iter().any(|id| self.fills_the_screen(id, cx) == Some(false)) {
            return;
        }
        // Before it is seen: it never comes twice.
        self.set(window, cx, |s| s.history_told = true);
        let text: SharedString = t(cx, "told.history");
        self.say_and_offer(text, Offer::Terminals, FAILURE_SHOWN, cx);
    }
}
