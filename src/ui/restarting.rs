//! The restart that puts new versions into use (`update-2`). It ends the local service, and with
//! it every terminal, so what goes on is named first. The service that is installed starts then,
//! and what stopped goes on (`adapter-13`). A person asks for it; nothing else does.
use std::time::{Duration, Instant};

use gpui::{Context, Div, SharedString, Window, div, prelude::*};
use weavr_client::{GoingOnView, Request, Response};

use super::dialogs::{body, buttons};
use super::going_on::GOES_ON;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, wrap};
use super::shell::Shell;
use super::style::{t, u};

/// So long a service that does not answer is taken for one that is starting again.
const TAKES: Duration = Duration::from_secs(30);
/// Before it is tried once more: the one before may still be letting go.
const BETWEEN: Duration = Duration::from_millis(500);

/// A restart the person asked for.
#[derive(Default)]
pub struct Restarting {
    since: Option<Instant>,
    /// The service before it has gone.
    gone: bool,
}

impl Shell {
    pub fn is_restarting(&self) -> bool {
        self.restarting.since.is_some_and(|since| since.elapsed() < TAKES)
    }

    /// Asks what goes on, and the person if anything does.
    pub fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (sessions, opened) = (Vec::new(), self.opened);
        self.try_ask(Request::GoingOn { sessions }, window, cx, move |this, reply, window, cx| {
            // The page was closed meanwhile, or something else was opened.
            if this.opened != opened || this.overlay.is_none() || this.is_restarting() {
                return;
            }
            let going = match reply {
                Ok(Response::GoingOn { sessions }) => Some(sessions),
                // Nothing runs that it could not tell of.
                _ if this.terminals.is_empty() => Some(Vec::new()),
                _ => None,
            };
            match going {
                Some(going) if going.is_empty() => this.restart_now(window, cx),
                going => {
                    let lines = this.before_restart(&going.unwrap_or_default(), cx);
                    this.open_overlay(Overlay::Restart(lines), window, cx);
                }
            }
        });
    }

    pub fn before_restart(&self, going: &[GoingOnView], cx: &gpui::App) -> Vec<SharedString> {
        let after = if self.look.contract < GOES_ON { "restart.about_older" } else { "restart.about" };
        going.iter().map(|one| self.going_line(one, cx)).chain([t(cx, after)]).collect()
    }

    pub fn restart_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_unsent(cx);
        self.restarting = Restarting { since: Some(Instant::now()), gone: false };
        self.try_ask(Request::StopDaemon, window, cx, |this, reply, _, cx| {
            // Without an answer it may have gone already.
            if let Some(code) = reply.err().filter(|code| code != "no_answer") {
                this.restarting = Restarting::default();
                this.say_refusal(&code, cx);
            }
        });
        cx.notify();
    }

    /// The service has gone, or the new one did not answer yet. A new app starts it itself.
    pub fn on_down_while_restarting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.restarting.gone, true) && self.updates.has_app() && self.reopen(window, cx) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BETWEEN).await;
            let _ = this.update(cx, |this, cx| this.try_again(cx));
        })
        .detach();
    }

    /// The service answers. The one before may do so until it has gone.
    pub fn on_up_while_restarting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.restarting.gone {
            self.restarting = Restarting::default();
            self.updates.known = None;
            self.load_updates(window, cx);
        }
    }

    /// What goes on, and that it ends; "Later" is where the keyboard is.
    pub fn draw_restart(&self, lines: &[SharedString], cx: &mut Context<Self>) -> Div {
        let now = button("restart", t(cx, "restart.now"), Kind::Danger, cx).on_click(cx.listener(|this, _, window, cx| {
            if this.steady("sure") {
                this.open_settings_page(Page::Updates, window, cx);
                this.restart_now(window, cx);
            }
        }));
        let later = button("cancel", t(cx, "questions.later"), Kind::Plain, cx)
            .track_focus(&self.panel)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        let lines = lines.iter().map(|line| wrap(line.clone()).line_height(u(19.)));
        body(440.)
            .child(self.draw_title(t(cx, "restart.title"), cx))
            .child(div().flex().flex_col().gap(u(4.)).children(lines))
            .child(buttons().child(now).child(later))
    }
}
