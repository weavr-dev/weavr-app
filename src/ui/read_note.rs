//! "Tell that I read" (`conversation-12` 4.4): the switch, which is the service's.
use gpui::{Context, Div, Window, prelude::*};
use weavr_client::{Request, Response};

use super::settings_view::{setting, switch};
use super::shell::Shell;
use super::style::t;

/// The contract of a service that knows the switch.
const KNOWS: u32 = 26;

impl Shell {
    pub fn load_tells_read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.look.contract < KNOWS {
            self.tells_read = None;
            return;
        }
        // One that locks no messages refuses it. That is no trouble, only no switch.
        self.try_ask(Request::ReadNotes, window, cx, |this, reply, _, cx| {
            // While a press is on its way its answer counts.
            if !this.tells_read_moves {
                this.tells_read = match reply {
                    Ok(Response::ReadNotes { on }) => Some(on),
                    _ => None,
                };
                cx.notify();
            }
        });
    }

    fn set_tells_read(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tells_read_moves || !self.steady("team") {
            return;
        }
        self.tells_read_moves = true;
        self.try_ask(Request::ReadNotesSet { on }, window, cx, |this, reply, _, cx| {
            this.tells_read_moves = false;
            match reply {
                Ok(Response::ReadNotes { on }) => this.tells_read = Some(on),
                Ok(_) => {}
                Err(code) => this.say_refusal(&code, cx),
            }
            cx.notify();
        });
    }

    /// Nothing where the service does not lock messages: then nobody tells it.
    pub fn draw_tells_read(&self, cx: &mut Context<Self>) -> Option<Div> {
        let on = self.tells_read?;
        let switch = switch("tells-read", on, t(cx, "team.tells_read"), cx);
        let switch = switch.on_click(cx.listener(move |this, _, window, cx| this.set_tells_read(!on, window, cx)));
        Some(setting("team.tells_read", "team.tells_read_hint", switch, cx))
    }
}
