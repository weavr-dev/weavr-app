//! Whether the computer stays awake while an agent works (`session-17`): the switch, which is the
//! service's, and what the system says to it.
use gpui::{Context, Div, Window, div, prelude::*};
use weavr_client::{Request, Response};

use super::count_view::fixed;
use super::settings_view::{note, setting, switch};
use super::shell::Shell;
use super::style::t;

/// The contract of a service that knows the switch.
const KNOWS: u32 = 32;

/// The switch as the service said it last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Awake {
    pub on: bool,
    /// It is being kept awake.
    pub now: bool,
    pub possible: bool,
}

impl Shell {
    fn knows_awake(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn load_awake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_awake() {
            self.awake = None;
            return;
        }
        self.try_ask(Request::Awake, window, cx, |this, reply, _, cx| {
            // While a press is on its way its answer counts.
            if let Ok(Response::Awake { on, now, possible }) = reply
                && !this.awake_moves
            {
                this.awake = Some(Awake { on, now, possible });
                cx.notify();
            }
        });
    }

    fn set_awake(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.awake_moves || !self.steady("awake") {
            return;
        }
        self.awake_moves = true;
        self.try_ask(Request::AwakeSet { on }, window, cx, |this, reply, _, cx| {
            this.awake_moves = false;
            match reply {
                Ok(Response::Awake { on, now, possible }) => this.awake = Some(Awake { on, now, possible }),
                Ok(_) => {}
                Err(code) => this.say_refusal(&code, cx),
            }
            cx.notify();
        });
    }

    pub fn draw_awake_switch(&self, cx: &mut Context<Self>) -> Div {
        let name = t(cx, "terminals.awake");
        let row = |control: gpui::AnyElement| setting("terminals.awake", "terminals.awake_hint", control, cx);
        let first = match self.awake {
            _ if !self.knows_awake() => row(div().into_any_element()),
            Some(Awake { on, .. }) => {
                let switch = switch("awake", on, name, cx);
                row(switch.on_click(cx.listener(move |this, _, window, cx| this.set_awake(!on, window, cx))).into_any_element())
            }
            None => row(fixed("awake", name, cx).into_any_element()),
        };
        let says = match self.awake {
            _ if !self.knows_awake() => Some("terminals.awake_old"),
            Some(Awake { on: true, possible: false, .. }) => Some("terminals.awake_not_possible"),
            Some(Awake { on: true, now: true, .. }) => Some("terminals.awake_now"),
            _ => None,
        };
        div().child(first).children(says.map(|says| note(t(cx, says), cx)))
    }
}
