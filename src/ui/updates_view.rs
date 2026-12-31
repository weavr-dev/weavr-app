//! New versions of Weavr: a page of the settings, and the bands that say that a new app is
//! installed, or that a new version was held back. The local service looks, checks and installs, also
//! the app itself; this only asks and shows.
use std::time::Duration;

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*};
use weavr_client::{Request, Response, UpdateView};

use super::column::ago;
use super::overlay::Page;
use super::parts::{Kind, button, cut, icon, small, wrap};
use super::settings_view::{note, setting, switch};
use super::shell::{Service, Shell, notify_if_seen, now_ms, refusal};
use super::style::{c, t, tf, theme, u};
use crate::program::BUILD;

/// How often the service is asked what it knows. Nobody outside this computer is asked for that.
const GLANCE_EVERY: Duration = Duration::from_secs(60);
/// weavr.dev and GitHub name different files for a newer version (`update-3`).
const DIFFER: &str = "update_sources_differ";
/// Where it stands whether that is known.
const ISSUES: &str = "https://github.com/weavr-dev/weavr/issues";

/// What the service is doing for this page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Looking,
    Installing,
}

/// The one step that comes next (`update-2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Look,
    Install,
    /// The service ends for it.
    Restart,
    /// Only the app is new: nothing ends.
    Reopen,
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
    /// The same for the band about a version that was held back.
    differ_aside: bool,
}

impl Updates {
    /// Whether a newer app is there, beside this program or where another copy of it is.
    pub fn has_app(&self) -> bool {
        self.app.is_some() || self.installed.is_some()
    }

    fn problem(&self) -> Option<&str> {
        self.known.as_ref()?.problem.as_deref()
    }

    /// This copy is renewed by whoever made it.
    fn by_others(&self) -> bool {
        self.problem().is_some_and(|problem| BY_OTHERS.contains(&problem))
    }

    /// The one problem that is said without being asked for. The service says when it is over.
    pub fn differ(&self) -> bool {
        self.problem() == Some(DIFFER)
    }

    /// `looked`: this is the answer to a look or an installation.
    fn learn(&mut self, mut view: UpdateView, looked: bool) {
        // Only the answer to a look names what could be installed. It counts until the service
        // looked again or installed something.
        if !looked
            && let Some(old) = &self.known
            && old.checked_at_ms == view.checked_at_ms
            && view.installed.is_none()
        {
            view.available = old.available.clone();
            view.app_available = old.app_available.clone();
        }
        let app = view.app.clone().filter(|app| app != BUILD);
        self.installed = app.or(self.installed.take());
        self.known = Some(view);
        self.differ_aside &= self.differ();
    }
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

    /// Whether this window goes and the installed app comes.
    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(start) = self.start_again.clone() else { return false };
        self.save_settings(cx);
        self.save_unsent(cx);
        let started = start();
        if started {
            // The terminals are the service's: only this window goes.
            window.remove_window();
        } else {
            self.say(t(cx, "updates.not_reopened"), None, true, cx);
        }
        started
    }

    /// `None` while something is being done, and where there is nothing to do.
    pub fn next_step(&self) -> Option<Step> {
        if self.updates.doing.is_some() || self.is_restarting() {
            return None;
        }
        let known = self.updates.known.as_ref()?;
        if known.installed.is_some() {
            return Some(Step::Restart);
        }
        if self.updates.app.is_some() && self.start_again.is_some() {
            return Some(Step::Reopen);
        }
        if self.updates.by_others() {
            return None;
        }
        let found = known.available.is_some() || known.app_available.is_some();
        Some(if found { Step::Install } else { Step::Look })
    }

    fn take_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        // It stands where the step before it stood.
        if self.next_step() != Some(step) || !self.steady("step") {
            return;
        }
        let automatic = self.updates.known.as_ref().is_some_and(|known| known.automatic);
        match step {
            // With automatic updates on, a look installs what it finds.
            Step::Look if automatic => self.ask_updates(Request::UpdateNow, Some(Doing::Looking), window, cx),
            Step::Look => self.ask_updates(Request::UpdateStatus { look: true }, Some(Doing::Looking), window, cx),
            Step::Install => self.ask_updates(Request::UpdateNow, Some(Doing::Installing), window, cx),
            // A version that waits may be a day old: the newest first, so that one restart does.
            Step::Restart | Step::Reopen if automatic && !self.updates.by_others() => self.fetch_and_start(window, cx),
            Step::Restart | Step::Reopen => self.start_newer(window, cx),
        }
    }

    fn fetch_and_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.opened;
        self.ask_updates_then(Request::UpdateNow, Some(Doing::Installing), window, cx, move |this, window, cx| {
            // The page was closed meanwhile, or something else was opened.
            if this.opened == opened && this.overlay.is_some() {
                this.start_newer(window, cx);
            }
        });
    }

    /// Puts what is installed into use: the service and the app, or the app alone.
    fn start_newer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.next_step() {
            Some(Step::Restart) => self.restart(window, cx),
            Some(Step::Reopen) => {
                self.reopen(window, cx);
            }
            _ => {}
        }
    }

    /// Closes the window as its own button does; what runs is the service's and goes on.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_settings(cx);
        self.save_unsent(cx);
        window.remove_window();
    }

    pub fn load_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_count(window, cx);
        if self.updates.doing.is_none() {
            self.ask_updates(Request::UpdateStatus { look: false }, None, window, cx);
        }
    }

    /// Asks now and then for as long as the window is there: the service looks for new versions by
    /// itself, and nobody opens the page every day.
    pub fn follow_updates(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(GLANCE_EVERY).await;
                let glance = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    this.glance_at_updates(window, cx);
                    this.look_at_the_count(window, cx);
                };
                if this.update_in(cx, glance).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// A service that does not know the question changes nothing: the page says it to whoever asks.
    fn glance_at_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.updates.doing.is_some() || self.is_restarting();
        if busy || !window.is_visible() || !matches!(self.service, Service::Up) {
            return;
        }
        let reply = self.link.ask(Request::UpdateStatus { look: false });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Response::Update(view))) = reply.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    let before = this.updates.known.clone();
                    this.updates.learn(*view, false);
                    if this.updates.known != before {
                        notify_if_seen(window, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn ask_updates(&mut self, request: Request, doing: Option<Doing>, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_updates_then(request, doing, window, cx, |_, _, _| {});
    }

    /// `then` follows the answer, also one that says why there is none.
    fn ask_updates_then(
        &mut self,
        request: Request,
        doing: Option<Doing>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        self.updates.doing = doing;
        self.updates.trouble = None;
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            if this.updates.doing == doing {
                this.updates.doing = None;
            }
            this.lead_on();
            match reply {
                Ok(Response::Update(view)) => this.updates.learn(*view, doing.is_some()),
                Ok(_) => {}
                Err(code) => this.updates.trouble = Some(refusal(&code, cx)),
            }
            then(this, window, cx);
        });
        cx.notify();
    }

    pub fn draw_updates(&self, cx: &mut Context<Self>) -> Div {
        let known = self.updates.known.clone().unwrap_or_default();
        let by_others = self.updates.by_others();
        let mut page = div().children(self.updates.differ().then(|| draw_differ(cx)));
        if self.updates.known.is_some() && !by_others {
            let on = known.automatic;
            let flip =
                switch("automatic", on, t(cx, "updates.automatic"), cx).on_click(cx.listener(move |this, _, window, cx| {
                    if this.updates.doing.is_none() && this.steady("step") {
                        this.ask_updates(Request::UpdateAutomatic { on: !on }, None, window, cx);
                    }
                }));
            page = page.child(setting("updates.automatic", "updates.automatic_hint", flip, cx));
        }
        page = page.children(self.draw_count(cx));
        page = page.child(version("updates.app", weavr_client::number(BUILD), cx));
        if !known.running.is_empty() {
            page = page.child(version("updates.service", weavr_client::number(&known.running), cx));
        }
        if self.look.older {
            page = page.child(note(t(cx, "updates.older"), cx));
        }
        page.child(self.draw_step(&known, by_others, cx)).children(self.draw_again(cx))
    }

    /// The same restart for another reason than a new version. With one that waits, it is the next
    /// step already.
    fn draw_again(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.updates.doing.is_some() || self.is_restarting() || self.next_step() == Some(Step::Restart) {
            return None;
        }
        let again = button("again", t(cx, "restart.again"), Kind::Plain, cx).on_click(cx.listener(|this, _, window, cx| {
            if this.steady("step") {
                this.restart(window, cx);
            }
        }));
        Some(setting("restart.service", "restart.service_what", again, cx).mt(u(12.)).border_b_0().border_t_1())
    }

    /// How things are, and the button for what comes next.
    fn draw_step(&self, known: &UpdateView, by_others: bool, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        // That one has its own place, above everything else.
        let differ = self.updates.differ();
        let problem = known.problem.as_deref().filter(|_| !differ);
        let wrong = self.updates.trouble.clone().or_else(|| problem.map(|code| refusal(code, cx)));
        let with = |key: &str, build: &str| tf(cx, key, &[("build", weavr_client::number(build))]);
        let strong = |words: SharedString| wrap(words).font_weight(FontWeight::SEMIBOLD);
        let app = self.updates.app.as_ref().or(self.updates.installed.as_ref());
        let step = self.next_step();
        let (words, about) = match (self.updates.doing, &known.installed) {
            _ if self.is_restarting() => (wrap(t(cx, "updates.restarting")), None),
            // With automatic updates on, the answer comes after what was found is installed.
            (Some(Doing::Looking), _) if known.automatic => (wrap(t(cx, "updates.looking_installs")), None),
            (Some(Doing::Looking), _) => (wrap(t(cx, "updates.looking")), None),
            (Some(Doing::Installing), _) => (wrap(t(cx, "updates.installing")), None),
            (None, Some(build)) => (strong(with("updates.ready", build)), Some("updates.ready_what")),
            (None, None) if app.is_some() => {
                let what = if step == Some(Step::Reopen) { "updates.app_ready_what" } else { "updates.app_installed_what" };
                (strong(with("updates.app_ready", app.map(String::as_str).unwrap_or_default())), Some(what))
            }
            (None, None) => match (wrong, &known.available, &known.app_available) {
                (Some(why), ..) => {
                    let sign = icon("sign-waiting", 14., c(if by_others { t_.muted } else { t_.warning }));
                    (div().flex().gap(u(8.)).child(div().pt(u(1.)).child(sign)).child(wrap(why).flex_1()), None)
                }
                (None, Some(build), _) => (strong(with("updates.available", build)), Some("updates.available_what")),
                (None, None, Some(build)) => (strong(with("updates.app_available", build)), Some("updates.available_what")),
                (None, None, None) if known.checked_at_ms > 0 && !differ => (wrap(t(cx, "updates.current")), None),
                _ => (div(), None),
            },
        };
        let seen = (known.checked_at_ms > 0)
            .then(|| small(cx).child(wrap(tf(cx, "team.seen", &[("when", &ago(known.checked_at_ms, now_ms(), cx))]))));
        let next = step.map(|step| {
            let (key, kind) = match step {
                Step::Look => ("updates.look", Kind::Plain),
                Step::Install => ("updates.install", Kind::Main),
                Step::Restart | Step::Reopen => ("updates.restart", Kind::Main),
            };
            button("step", t(cx, key), kind, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.take_step(step, window, cx)))
        });
        div()
            .mt(u(12.))
            .line_height(u(18.))
            .child(words)
            .children(about.map(|key| small(cx).mt(u(4.)).child(wrap(t(cx, key)))))
            .children(seen)
            .child(div().mt(u(10.)).flex().children(next))
    }

    fn reopen_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.start_again.as_ref()?;
        let again = button("reopen", t(cx, "updates.reopen"), Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
            // The line comes by itself, over what somebody was about to click.
            if this.steady("band") {
                this.reopen(window, cx);
            }
        }));
        Some(again.into_any_element())
    }

    pub fn has_differ_band(&self) -> bool {
        self.updates.differ() && !self.updates.differ_aside
    }

    /// Not in the way of the work either, but before every other line.
    pub fn draw_differ_band(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        // The line comes by itself, over what somebody was about to click.
        let later = button("differ-later", t(cx, "questions.later"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            if this.steady("band") {
                this.updates.differ_aside = true;
                cx.notify();
            }
        }));
        let what =
            button("differ-what", t(cx, "updates.differ_what"), Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
                if this.steady("band") {
                    this.open_settings_page(Page::Updates, window, cx);
                }
            }));
        let title = t(cx, "updates.differ");
        let words = div()
            .child(cut(title.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(cut(t(cx, "updates.differ_band")).text_color(c(t_.muted)));
        let buttons = vec![later.into_any_element(), what.into_any_element()];
        self.band(t_.danger, icon("sign-failed", 18., c(t_.danger)), title, words, buttons, window, cx)
    }

    pub fn has_new_app(&self) -> bool {
        self.updates.app.is_some() && !self.updates.aside && self.start_again.is_some()
    }

    /// A calm line over the terminals; it takes no keyboard and hides nothing.
    pub fn draw_new_app(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let again = self.reopen_button(cx)?;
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

/// What happened, what not to do now, and where to look.
fn draw_differ(cx: &gpui::App) -> Div {
    let danger = c(theme(cx).danger);
    let title = wrap(t(cx, "updates.differ")).font_weight(FontWeight::SEMIBOLD);
    let look = button("differ-look", t(cx, "updates.differ_look"), Kind::Plain, cx).on_click(|_, _, cx| cx.open_url(ISSUES));
    let words = div().flex_1().min_w_0().child(title).child(wrap(t(cx, "updates.sources_differ")).mt(u(4.)));
    div()
        .mb(u(8.))
        .p(u(12.))
        .flex()
        .gap(u(10.))
        .line_height(u(18.))
        .rounded(u(5.))
        .border_1()
        .border_color(danger)
        .child(div().pt(u(1.)).child(icon("sign-failed", 14., danger)))
        .child(words.child(div().mt(u(10.)).flex().child(look)))
}

fn version(label: &str, build: &str, cx: &gpui::App) -> Div {
    let row = div().py(u(6.)).flex().items_center().gap(u(16.));
    row.child(wrap(t(cx, label)).flex_1()).child(small(cx).flex_none().child(build.to_owned()))
}
