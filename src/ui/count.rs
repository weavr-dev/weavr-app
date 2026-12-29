//! The daily count (`count-1`): when this window asks its one question, what it answers, and what
//! the app says about itself. The local service keeps the answer, decides and sends; how it all
//! looks is in `count_view.rs`.
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Context, SharedString, Window};
use weavr_client::{COUNT_QUESTION, CountView, Request, Response};

use super::overlay::{Overlay, Page};
use super::shell::{Service, Shell, in_front, notify_if_seen};
use super::style::t;

/// From here on the service takes an answer.
pub const COUNTS: u32 = 19;
/// How often it is looked whether something is to be asked or said.
const STEP: Duration = Duration::from_secs(3);
/// So long nobody may have typed or clicked before the question comes.
pub const QUIET: Duration = Duration::from_secs(2);
/// The app says that often that it is open: a new day may have begun.
const AGAIN: Duration = Duration::from_secs(3600);

/// The one question of this window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Asking {
    /// Until nobody would be disturbed.
    #[default]
    NotYet,
    /// The service is asked first whether it is open, and then whether it is this window's.
    Looking,
    /// It is this window's. Something came between, so it is not on the screen yet.
    Waits,
    Shown,
    /// Answered, or it was never this window's. It does not come back.
    Over,
}

#[derive(Default)]
pub struct Count {
    /// What the service said last.
    pub view: Option<CountView>,
    asking: Asking,
    /// An answer is on its way.
    answering: bool,
    /// Another number for each answer that left and each that came back: what was asked before says
    /// nothing any more.
    turn: u64,
    /// The messages stand open in the settings.
    pub opened: bool,
    /// So many frames more the page goes to where they are.
    pub leads: Rc<Cell<u8>>,
    /// The band led there, and the parts above it may still come.
    leading: bool,
    /// When somebody typed or clicked here last.
    touched: Option<Instant>,
    /// What the band needs, in the lengths of `u`.
    pub needs: f32,
    /// The version of this app; `None` in one that was built by hand, which says nothing at all.
    pub app: Option<String>,
    /// The mods that the service was told last, and when.
    told: Option<(Vec<String>, Instant)>,
}

/// Whether the question can be asked and answered here (Q-7).
fn is_open(view: &CountView) -> bool {
    view.off_because.as_deref() == Some("not_answered") && view.question == COUNT_QUESTION
}

impl Count {
    /// Whether a press can turn it on or off here.
    pub fn may_change(&self) -> bool {
        self.view.as_ref().is_some_and(|view| {
            let open = matches!(view.off_because.as_deref(), Some("not_answered" | "said_no"));
            view.on || open && view.question == COUNT_QUESTION
        })
    }

    fn learn(&mut self, view: CountView) {
        // Answered somewhere else.
        if matches!(self.asking, Asking::Waits | Asking::Shown) && !is_open(&view) {
            self.asking = Asking::Over;
        }
        self.view = Some(view);
    }
}

impl Shell {
    pub fn knows_the_count(&self) -> bool {
        self.look.contract >= COUNTS
    }

    pub fn has_count_band(&self) -> bool {
        self.count.asking == Asking::Shown && !self.has_other_band()
    }

    /// With every frame: behind another band the question waits, and comes back only when nobody is
    /// disturbed, as it came the first time.
    pub fn stand_back(&mut self) {
        if self.count.asking == Asking::Shown && self.has_other_band() {
            self.count.asking = Asking::Waits;
        }
    }

    /// Somebody typed or clicked: no question comes now.
    pub fn touch(&mut self) {
        self.count.touched = Some(self.shown.now());
    }

    pub fn follow_the_count(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let mind = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    this.mind_the_count(window, cx);
                    this.mind_the_star(window, cx);
                };
                if this.update_in(cx, mind).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn mind_the_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_the_count() || !matches!(self.service, Service::Up) {
            return;
        }
        self.tell_the_count(window, cx);
        let asking = self.count.asking;
        if !matches!(asking, Asking::NotYet | Asking::Waits) || !self.disturbs_nobody(window, cx) {
            return;
        }
        if asking == Asking::NotYet {
            return self.look_whether_to_ask(window, cx);
        }
        self.count.asking = Asking::Shown;
        cx.notify();
    }

    /// Whether the band could come now, all of it, and nobody is in the middle of something.
    fn disturbs_nobody(&mut self, window: &Window, cx: &Context<Self>) -> bool {
        if !self.nobody_is_busy(window) {
            return false;
        }
        self.measure_count(window, cx);
        !self.has_band() && self.count.needs * 2. <= self.dock(window).1.height
    }

    /// Somebody else waits for an answer of the person.
    pub fn is_asked_something(&self) -> bool {
        self.waiting_question().is_some() || self.is_asked_about().is_some() || self.called_card().is_some()
    }

    /// The person is here, and in the middle of nothing.
    pub fn nobody_is_busy(&self, window: &Window) -> bool {
        let still = self.count.touched.is_none_or(|at| self.shown.now().saturating_duration_since(at) >= QUIET);
        let working = self.open.is_some() && self.opening.is_none() && !self.is_restarting();
        let lies_over = self.overlay.is_some() || self.find.is_some() || self.column_over || self.mods.choosing.is_some();
        let guests = self.has_visits_open() || self.begun_sharing().is_some();
        in_front(window) && still && working && !lies_over && !self.is_asked_something() && !guests && self.drag.is_none()
    }

    fn look_whether_to_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count.asking = Asking::Looking;
        self.ask_count(Request::CountStatus, window, cx, |this, view, window, cx| {
            if this.count.asking != Asking::Looking {
                return;
            }
            match view {
                Ok(view) if !is_open(&view) => this.count.asking = Asking::Over,
                // From here on no other window asks: only if it can be shown at once.
                Ok(_) if this.disturbs_nobody(window, cx) => this.ask_the_question(window, cx),
                // An answer was given meanwhile, or the service went away.
                Ok(_) | Err(None) => this.count.asking = Asking::NotYet,
                Err(Some(_)) => this.count.asking = Asking::Over,
            }
        });
    }

    /// At most once for each window: no way leads from here back to `NotYet`.
    fn ask_the_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_count(Request::CountAsk, window, cx, |this, view, window, cx| {
            this.count.asking = match view {
                Ok(view) if view.ask && is_open(&view) => match this.disturbs_nobody(window, cx) {
                    true => Asking::Shown,
                    false => Asking::Waits,
                },
                _ => Asking::Over,
            };
            cx.notify();
        });
    }

    /// Without a word if it fails (T-6). `Err(None)`: there was no answer, or it is an old one.
    fn ask_count(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, Result<CountView, Option<String>>, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let (turn, reply) = (self.count.turn, self.link.ask(request));
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let view = match reply {
                    Ok(Ok(Response::Count(view))) if this.count.turn == turn => Ok(*view),
                    Ok(Ok(Response::Error { code })) => Err(Some(code)),
                    Ok(Ok(Response::Count(_))) | Ok(Err(_)) | Err(_) => Err(None),
                    Ok(Ok(_)) => Err(Some(String::new())),
                };
                if let Ok(view) = &view
                    && this.count.view.as_ref() != Some(view)
                {
                    this.count.learn(view.clone());
                    notify_if_seen(window, cx);
                }
                then(this, view, window, cx);
            });
        })
        .detach();
    }

    /// How it is now: for the settings, and because an answer may have been given somewhere else.
    pub fn load_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.knows_the_count() {
            self.ask_count(Request::CountStatus, window, cx, |_, _, _, _| {});
        }
    }

    /// The same, but only while something here shows it.
    pub fn look_at_the_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_page = matches!(self.overlay, Some(Overlay::Settings(Page::Updates)));
        if on_page || matches!(self.count.asking, Asking::Waits | Asking::Shown) {
            self.load_count(window, cx);
        }
    }

    // ---- the answer ----

    /// From the band or the settings.
    pub fn answer_count(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let fits = self.count.view.as_ref().is_some_and(|view| view.question == COUNT_QUESTION);
        if self.count.answering || yes && !fits {
            return;
        }
        self.count.answering = true;
        self.count.turn += 1;
        let before = self.count.asking;
        if !yes {
            self.count.asking = Asking::Over;
        }
        self.try_ask(Request::CountAnswer { question: COUNT_QUESTION, yes }, window, cx, move |this, reply, window, cx| {
            this.count.answering = false;
            this.count.turn += 1;
            match reply {
                Ok(Response::Count(view)) => {
                    let words = match (yes, view.on) {
                        (false, _) => t(cx, "count.no"),
                        (true, true) => t(cx, "count.yes"),
                        (true, false) => format!("{} {}", t(cx, "count.kept"), t(cx, state_of(&view))).into(),
                    };
                    this.count.learn(*view);
                    this.say(words, None, false, cx);
                }
                Ok(_) => {}
                Err(code) => {
                    match code.as_str() {
                        // It may not have heard the no.
                        "no_answer" => this.count.asking = before,
                        // Nothing can be answered from here.
                        "count_other_question" => this.count.asking = Asking::Over,
                        _ => {}
                    }
                    this.say_refusal(&code, cx);
                    this.load_count(window, cx);
                }
            }
        });
        cx.notify();
    }

    /// To the page of the settings that shows what goes.
    pub fn show_what_is_sent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count.opened = true;
        self.count.leading = true;
        self.count.leads.set(LEADS);
        self.open_settings_page(Page::Updates, window, cx);
    }

    /// What stands above the count on that page has come.
    pub fn lead_on(&mut self) {
        if std::mem::take(&mut self.count.leading) {
            self.count.leads.set(LEADS);
        }
    }

    // ---- what the app says ----

    /// The service asks for the day of the app and its mods again.
    pub fn tell_the_count_anew(&mut self) {
        self.count.told = None;
    }

    /// That the app is open, in which version and with which mods of the gallery: also without a yes,
    /// for only so can the service show what would go. It stays on this computer until then.
    fn tell_the_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.count.app.clone() else { return };
        let is_there = |id: &str| self.mods.get(id).is_some_and(|m| m.manifest().is_some());
        let mods = self.mods.decided.counted(is_there);
        let now = self.shown.now();
        let is_known = |(told, at): &(Vec<String>, Instant)| *told == mods && now.saturating_duration_since(*at) < AGAIN;
        if self.count.told.as_ref().is_some_and(is_known) {
            return;
        }
        self.count.told = Some((mods.clone(), now));
        self.ask_count(Request::CountApp { version, mods }, window, cx, |_, _, _, _| {});
    }
}

/// The page is drawn twice before it knows how far it can be scrolled.
const LEADS: u8 = 2;

/// How it is, in a sentence. A reason of a later service is never shown as its code.
pub fn state_of(view: &CountView) -> &'static str {
    match view.off_because.as_deref() {
        _ if view.on => "count.on",
        Some("not_answered" | "said_no") if view.question != COUNT_QUESTION => "count.other_version",
        Some("not_answered") => "count.off.not_answered",
        Some("said_no") => "count.off.said_no",
        Some("environment") => "count.off.environment",
        Some("not_a_release") => "count.off.not_a_release",
        Some("other_folder") => "count.off.other_folder",
        _ => "count.other_version",
    }
}

/// The day of the service, as people here write it.
pub fn day_words(day: &str, turkish: bool) -> SharedString {
    let mut parts: Vec<_> = day.split('-').collect();
    if turkish {
        parts.reverse();
    }
    parts.join(if turkish { "." } else { "-" }).into()
}
