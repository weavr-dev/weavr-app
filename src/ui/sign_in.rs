//! The two switches for what starts when the owner of the computer signs in (`session-13`). They
//! show what the system has, also when somebody changed it elsewhere.
use std::sync::Arc;

use gpui::{Context, Div, SharedString, Stateful, div, prelude::*};
use weavr_app_model::at_sign_in::{Found, Starts};
use weavr_app_model::mac::MAC;

use super::count_view::fixed;
use super::parts::{Kind, button};
use super::settings_view::{note, setting, switch};
use super::shell::Shell;
use super::style::t;
use crate::at_sign_in::{Here, System};

/// Where a person allows a program again that they turned off.
const SETTINGS: &str =
    if MAC { "x-apple.systempreferences:com.apple.LoginItems-Settings.extension" } else { "ms-settings:startupapps" };

#[derive(Default)]
pub struct SignIn {
    pub here: Here,
    /// What the system had last; `None`: nobody could read it, or not yet.
    known: Option<Found>,
    /// What it was told and has not confirmed yet.
    wanted: Option<Starts>,
    trouble: Option<&'static str>,
    /// Counts what it was asked and told: only the last answer is still about now.
    asked: u64,
    /// Counts how often a switch moved by itself.
    pub moved: u64,
}

impl SignIn {
    /// What the switches say.
    pub fn shown(&self) -> Starts {
        let known = self.known.filter(|found| !found.off).map(|found| found.starts);
        self.wanted.or(known.filter(|starts| *starts != Starts::Other)).unwrap_or_default()
    }

    /// Turned off in the settings of the system: only there it can be turned on.
    fn is_off(&self) -> bool {
        self.known.is_some_and(|found| found.off && matches!(found.starts, Starts::Service | Starts::Window))
    }

    fn system(&self) -> Option<Arc<dyn System>> {
        if let Here::Yes(system) = &self.here { Some(system.clone()) } else { None }
    }
}

impl Shell {
    pub fn look_at_sign_in(&mut self, cx: &mut Context<Self>) {
        // What is on its way tells at its end how it is.
        if self.sign_in.wanted.is_none() {
            self.ask_the_system(None, cx);
        }
    }

    fn set_sign_in(&mut self, to: Starts, cx: &mut Context<Self>) {
        if self.sign_in.wanted.is_some() || !self.steady("sign-in") {
            return;
        }
        self.sign_in.wanted = Some(to);
        self.sign_in.trouble = None;
        self.ask_the_system(Some(to), cx);
        cx.notify();
    }

    /// Tells it what is wanted, if anything, and looks what it has then.
    fn ask_the_system(&mut self, wanted: Option<Starts>, cx: &mut Context<Self>) {
        let Some(system) = self.sign_in.system() else { return };
        self.sign_in.asked += 1;
        let asked = self.sign_in.asked;
        let found = cx.background_executor().spawn(async move {
            if let Some(wanted) = wanted {
                system.write(wanted);
            }
            system.read()
        });
        cx.spawn(async move |this, cx| {
            let found = found.await.ok();
            let _ = this.update(cx, |this, cx| {
                let sign_in = &mut this.sign_in;
                if sign_in.asked != asked {
                    return;
                }
                let before = (sign_in.shown(), sign_in.is_off(), sign_in.trouble);
                sign_in.known = found;
                sign_in.wanted = None;
                sign_in.trouble = match (found, wanted) {
                    (None, _) => Some("sign_in.unreadable"),
                    (Some(found), Some(wanted)) if found.starts != wanted => Some("sign_in.failed"),
                    _ => None,
                };
                if before != (sign_in.shown(), sign_in.is_off(), sign_in.trouble) {
                    sign_in.moved += 1;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn draw_sign_in(&self, cx: &mut Context<Self>) -> Option<Div> {
        let sign_in = &self.sign_in;
        let (shown, off) = (sign_in.shown(), sign_in.is_off());
        let says = match sign_in.here {
            Here::Nowhere => return None,
            Here::NotInstalled => Some("sign_in.not_installed"),
            Here::Yes(_) if off => Some("sign_in.off"),
            Here::Yes(_) if sign_in.trouble.is_some() => sign_in.trouble,
            Here::Yes(_) => sign_in.known.filter(|found| found.starts == Starts::Other).map(|_| "sign_in.other"),
        };
        let can = sign_in.known.is_some() && !off;
        let service = match shown {
            Starts::Nothing | Starts::Other => (false, Starts::Service),
            Starts::Service | Starts::Window => (true, Starts::Nothing),
        };
        let window = if shown == Starts::Window { (true, Starts::Service) } else { (false, Starts::Window) };
        let service = self.sign_in_switch("sign-in-service", "sign_in.service", can.then_some(service), cx);
        let window =
            self.sign_in_switch("sign-in-window", "sign_in.window", (can && shown != Starts::Nothing).then_some(window), cx);
        let there = off.then(|| {
            let open = button("sign-in-settings", t(cx, "sign_in.open_settings"), Kind::Plain, cx);
            div().pb(super::style::u(8.)).flex().child(open.on_click(|_, _, cx| cx.open_url(SETTINGS)))
        });
        Some(
            div()
                .child(setting("sign_in.service", "sign_in.service_hint", service, cx))
                .children(says.map(|says| note(t(cx, says), cx)))
                .children(there)
                .child(setting("sign_in.window", "sign_in.window_hint", window, cx)),
        )
    }

    /// `way`: whether it is on, and what a press on it wants; `None`: it cannot be moved.
    fn sign_in_switch(&self, id: &'static str, key: &str, way: Option<(bool, Starts)>, cx: &mut Context<Self>) -> Stateful<Div> {
        let name: SharedString = t(cx, key);
        match way {
            Some((on, to)) => switch(id, on, name, cx).on_click(cx.listener(move |this, _, _, cx| this.set_sign_in(to, cx))),
            None => fixed(id, name, cx),
        }
    }
}
