//! New versions of Weavr: a page of the settings, and the band that says that a new app is
//! installed. The local service looks, checks and installs, also the app itself; this only asks and shows.
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use weavr_client::{Request, Response, UpdateView};

use super::column::ago;
use super::parts::{Kind, button, cut, icon, small, wrap};
use super::settings_view::{note, setting, switch};
use super::shell::{Shell, now_ms, refusal};
use super::style::{c, t, tf, theme, u};
use crate::program::BUILD;

/// What the service is doing for this page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Looking,
    Installing,
}

#[derive(Default)]
pub struct Updates {
    /// What the service said last.
    pub known: Option<UpdateView>,
    pub doing: Option<Doing>,
    /// Why the service said nothing.
    trouble: Option<SharedString>,
    /// The build of the app that the service installed; only its answer to that says so.
    installed: Option<String>,
    /// The build of the app that lies where this one was started from, if it is another one.
    pub app: Option<String>,
    /// The band was put aside; the page still says it.
    pub aside: bool,
}

/// These copies are renewed by whoever made them, not by Weavr.
const BY_OTHERS: [&str; 2] = ["update_not_a_release", "update_managed"];

impl Shell {
    /// Another build of the app was found in place of this one's file.
    pub fn app_replaced(&mut self, build: String, cx: &mut Context<Self>) {
        self.updates.app = (build != BUILD).then_some(build);
        self.updates.aside = false;
        cx.notify();
    }

    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(start) = self.start_again.clone() else { return };
        self.save_settings(cx);
        self.save_unsent(cx);
        if start() {
            // The terminals are the service's: only this window goes.
            window.remove_window();
        } else {
            self.say(t(cx, "updates.not_reopened"), None, true, cx);
        }
    }

    /// Closes the window as its own button does; what runs is the service's and goes on.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_settings(cx);
        self.save_unsent(cx);
        window.remove_window();
    }

    pub fn load_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.updates.doing.is_none() {
            self.ask_updates(Request::UpdateStatus { look: false }, None, window, cx);
        }
    }

    fn ask_updates(&mut self, request: Request, doing: Option<Doing>, window: &mut Window, cx: &mut Context<Self>) {
        self.updates.doing = doing;
        self.updates.trouble = None;
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            if this.updates.doing == doing {
                this.updates.doing = None;
            }
            match reply {
                Ok(Response::Update(mut view)) => {
                    // Only the answer to a look names what could be installed. It counts until the
                    // service looked again or installed something.
                    if doing.is_none()
                        && let Some(old) = &this.updates.known
                        && old.checked_at_ms == view.checked_at_ms
                        && view.installed.is_none()
                    {
                        view.available = old.available.clone();
                    }
                    let app = view.app.clone().filter(|app| app != BUILD);
                    this.updates.installed = app.or(this.updates.installed.take());
                    this.updates.known = Some(*view);
                }
                Ok(_) => {}
                Err(code) => this.updates.trouble = Some(refusal(&code, cx)),
            }
        });
        cx.notify();
    }

    pub fn draw_updates(&self, cx: &mut Context<Self>) -> Div {
        let known = self.updates.known.clone().unwrap_or_default();
        let problem = known.problem.as_deref();
        let by_others = problem.is_some_and(|p| BY_OTHERS.contains(&p));
        let mut page = div();
        if self.updates.known.is_some() && !by_others {
            let on = known.automatic;
            let flip =
                switch("automatic", on, t(cx, "updates.automatic"), cx).on_click(cx.listener(move |this, _, window, cx| {
                    if this.updates.doing.is_none() {
                        this.ask_updates(Request::UpdateAutomatic { on: !on }, None, window, cx);
                    }
                }));
            page = page.child(setting("updates.automatic", "updates.automatic_hint", flip, cx));
        }
        page = page.child(version("updates.app", BUILD, cx));
        if let Some(app) = &self.updates.app {
            let again = self.reopen_button("updates", cx);
            let words = wrap(tf(cx, "updates.app_ready", &[("build", app)])).flex_1();
            page = page.child(div().py(u(8.)).flex().items_center().gap(u(12.)).child(words).children(again));
        }
        // Beside this program, or where another copy of the app is.
        if let Some(app) = self.updates.installed.as_ref().filter(|app| self.updates.app.as_ref() != Some(app)) {
            page = page.child(note(tf(cx, "updates.app_installed", &[("build", app)]), cx));
        }
        if !known.running.is_empty() {
            page = page.child(version("updates.service", &known.running, cx));
        }
        if self.look.older {
            page = page.child(note(t(cx, "updates.older"), cx));
        }
        if let Some(build) = &known.installed {
            page = page.child(note(tf(cx, "updates.service_ready", &[("build", build)]), cx));
        }
        page.child(self.draw_found(&known, by_others, cx))
    }

    /// What came of the last look, and the buttons for another one.
    fn draw_found(&self, known: &UpdateView, by_others: bool, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let doing = self.updates.doing;
        let wrong = self.updates.trouble.clone().or_else(|| known.problem.as_deref().map(|code| refusal(code, cx)));
        let words = match (doing, wrong, &known.available) {
            (Some(Doing::Looking), ..) => wrap(t(cx, "updates.looking")),
            (Some(Doing::Installing), ..) => wrap(t(cx, "updates.installing")),
            (None, Some(why), _) => {
                let sign = div().pt(u(1.)).child(icon("sign-waiting", 14., c(if by_others { t_.muted } else { t_.warning })));
                div().flex().gap(u(8.)).child(sign).child(wrap(why).flex_1())
            }
            (None, None, Some(build)) => wrap(tf(cx, "updates.available", &[("build", build)])).font_weight(FontWeight::SEMIBOLD),
            (None, None, None) if known.checked_at_ms > 0 => wrap(t(cx, "updates.current")),
            _ => div(),
        };
        let seen = (known.checked_at_ms > 0)
            .then(|| small(cx).child(wrap(tf(cx, "team.seen", &[("when", &ago(known.checked_at_ms, now_ms(), cx))]))));
        let mut buttons: Vec<AnyElement> = Vec::new();
        if doing.is_none() && !by_others {
            // The service tells only about itself, and renews the app too when it installs:
            // so this can be asked for although nothing newer is known.
            let kind = if known.available.is_some() { Kind::Main } else { Kind::Plain };
            let install = button("install", t(cx, "updates.install"), kind, cx).on_click(
                cx.listener(|this, _, window, cx| this.ask_updates(Request::UpdateNow, Some(Doing::Installing), window, cx)),
            );
            buttons.push(install.into_any_element());
            let look = button("look", t(cx, "updates.look"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
                this.ask_updates(Request::UpdateStatus { look: true }, Some(Doing::Looking), window, cx);
            }));
            buttons.push(look.into_any_element());
        }
        div()
            .mt(u(12.))
            .line_height(u(18.))
            .child(words)
            .children(seen)
            .children((!buttons.is_empty()).then(|| small(cx).mt(u(6.)).child(wrap(t(cx, "updates.with_app")))))
            .child(div().mt(u(10.)).flex().flex_wrap().gap(u(8.)).children(buttons))
    }

    fn reopen_button(&self, place: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.start_again.as_ref()?;
        let again =
            button("reopen", t(cx, "updates.reopen"), Kind::Main, cx).on_click(cx.listener(move |this, _, window, cx| {
                // The line comes by itself, over what somebody was about to click.
                if place != "band" || this.steady(place) {
                    this.reopen(window, cx);
                }
            }));
        Some(again.into_any_element())
    }

    pub fn has_new_app(&self) -> bool {
        self.updates.app.is_some() && !self.updates.aside && self.start_again.is_some()
    }

    /// A calm line over the terminals; it takes no keyboard and hides nothing.
    pub fn draw_new_app(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let again = self.reopen_button("band", cx)?;
        let later = button("reopen-later", t(cx, "questions.later"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.updates.aside = true;
            cx.notify();
        }));
        let words = div()
            .child(cut(t(cx, "updates.band")).font_weight(FontWeight::SEMIBOLD))
            .child(cut(t(cx, "updates.band_what")).text_color(c(t_.muted)));
        let sign = icon("sign-done", 18., c(t_.accent));
        Some(self.band(t_.accent, sign, t(cx, "updates.band"), words, vec![later.into_any_element(), again], window, cx))
    }
}

fn version(label: &str, build: &str, cx: &gpui::App) -> Div {
    let row = div().py(u(6.)).flex().items_center().gap(u(16.));
    row.child(wrap(t(cx, label)).flex_1()).child(small(cx).flex_none().child(build.to_owned()))
}
