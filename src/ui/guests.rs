//! The teammates who watch a terminal here or type in it (`remote-2` R-7, WR-UI-10): the sign in
//! the title bar as long as one is there, its menu, the gesture that cuts everybody off, and the
//! note that a terminal is shared live without this window's doing. Nothing covers the sign.
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent, Role, ScrollHandle,
    SharedString, Stateful, Window, deferred, div, prelude::*,
};
use weavr_app_model::guests::{BETWEEN, Guest, Sharings, guests, standing, that_fit};
use weavr_app_model::text::printable;
use weavr_app_model::time::from_iso;
use weavr_client::{PairState, RemoteShared, Request};

use super::overlay::Page;
use super::parts::{Kind, button, cut, icon, icon_button, small, telling, tip, wrap};
use super::shell::{Service, Shell, TITLE_HEIGHT, in_front, now_ms};
use super::stops::{Stops, page, stop};
use super::style::{c, t, tf, theme, u};
use crate::clock::time_of_day;

/// How long the window says what may go on after a sharing.
const GOES_ON_SHOWN: Duration = Duration::from_secs(20);
const ICON: f32 = 14.;
/// The widest menu and the widest note.
const MENU: f32 = 380.;
const NOTE: f32 = 460.;

#[derive(Default)]
pub struct Visits {
    pub sharings: Sharings,
    menu: Option<Menu>,
}

/// The menu of the sign, open over whatever else is.
struct Menu {
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    /// All of the menu: Tab stays in it.
    within: FocusHandle,
    /// Its first part.
    first: FocusHandle,
    scroll: ScrollHandle,
}

/// How the sign is laid out: what is between its parts, its inside and the room beside it, on both
/// sides. In a narrow title bar its words get most of that, and the icon of the people goes.
#[derive(Clone, Copy)]
struct Fit {
    tight: bool,
    gap: f32,
    inside: f32,
    beside: f32,
}

const WIDE: Fit = Fit { tight: false, gap: 8., inside: 10., beside: 8. };
const TIGHT: Fit = Fit { tight: true, gap: 6., inside: 6., beside: 4. };

/// The sign, measured: the tabs get what it leaves.
pub struct Sign {
    words: SharedString,
    /// So many more people than its words name.
    more: usize,
    /// All of it, for the pointer and a screen reader.
    whole: SharedString,
    own: bool,
    fit: Fit,
    pub width: f32,
}

pub fn until(end: &str, cx: &gpui::App) -> SharedString {
    let time = from_iso(end).map_or_else(|| printable(end), time_of_day);
    tf(cx, "guests.until", &[("time", &time)])
}

pub fn does(guest: &Guest, cx: &gpui::App) -> String {
    tf(cx, guest.does(), &[("login", &guest.login), ("terminal", &guest.terminal)]).to_string()
}

/// How long they are there, in words that need no clock.
fn lasted(ms: i64, cx: &gpui::App) -> SharedString {
    let minutes = ms.max(0) / 60_000;
    let (hours, days) = (minutes / 60, minutes / (24 * 60));
    let text = |key, count: i64| tf(cx, key, &[("count", &count.to_string()), ("rest", &(minutes % 60).to_string())]);
    match (days, hours, minutes) {
        (0, 0, 0) => t(cx, "guests.lasted_moment"),
        (0, 0, n) => text("guests.lasted_minutes", n),
        (0, n, _) if minutes % 60 == 0 => text("guests.lasted_hours", n),
        (0, n, _) => text("guests.lasted_hours_minutes", n),
        (n, ..) => text("guests.lasted_days", n),
    }
}

/// How long ago it was, in minutes.
pub fn ago(at: i64, cx: &gpui::App) -> SharedString {
    match (now_ms() - at).max(0) / 60_000 {
        0 => t(cx, "live.ago_moment"),
        n => tf(cx, "live.ago_minutes", &[("count", &n.to_string())]),
    }
}

/// What came of a sharing so far: whether and when its code was used, and what was done since.
fn came_of(one: &RemoteShared, cx: &gpui::App) -> String {
    let since = |key, at: i64| tf(cx, key, &[("ago", &ago(at, cx))]);
    let code = match (one.used_at_ms, &one.code) {
        (Some(at), _) => since("live.used", at),
        (None, PairState::UsedUp) => t(cx, "live.mistyped"),
        (None, PairState::Expired) => t(cx, "live.too_old"),
        (None, _) => t(cx, "live.unused"),
    };
    let there = match one.last_here_ms {
        _ if one.here => Some(t(cx, "live.here")),
        last => last.map(|at| since("live.last", at)),
    };
    let typed = one.typed.then(|| t(cx, "live.typed"));
    let over = one.ended.then(|| t(cx, "guests.over"));
    let parts: Vec<_> = [Some(code), there, typed, over].into_iter().flatten().collect();
    parts.join(BETWEEN)
}

impl Shell {
    /// Whom the sign names. Nobody is there through a service that is gone.
    pub fn guests(&self) -> Vec<Guest> {
        let up = matches!(self.service, Service::Up);
        self.remote().filter(|_| up).map(guests).unwrap_or_default()
    }

    /// The sharing that the note on the screen is about.
    pub fn begun_sharing(&self) -> Option<&Guest> {
        self.visits.sharings.begun().filter(|_| matches!(self.service, Service::Up))
    }

    pub fn has_visits_open(&self) -> bool {
        self.visits.menu.is_some()
    }

    /// What came of the live sharing by this grant; nothing from a service that does not count.
    pub fn came_of(&self, grant: &str, cx: &gpui::App) -> Option<String> {
        let one = self.remote()?.shared.iter().find(|one| one.grant_id == grant)?;
        Some(came_of(one, cx))
    }

    /// With every word of the service: who came, what began, and what may go on.
    pub fn on_visits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = &self.look.remote else { return };
        self.live_code.iter_mut().for_each(|code| code.look(status));
        let news = self.visits.sharings.look(status);
        if !news.came.is_empty() || !news.begun.is_empty() {
            // A warning: it comes with the notifications turned off too.
            window.play_system_bell();
        }
        if !in_front(window) {
            // Only names (WR-UI-09), and one for each sharing.
            for one in &news.begun {
                self.notify_windows(&one.session, self.begun_words(one, cx), window, cx);
            }
            for one in news.came.iter().filter(|came| news.begun.iter().all(|begun| begun.grant != came.grant)) {
                self.notify_windows(&one.session, does(one, cx).into(), window, cx);
            }
        }
        // With the terminal itself went what ran in it.
        for one in news.goes_on.iter().filter(|one| !self.has_ended(&one.session)).cloned().collect::<Vec<_>>() {
            let named = [("login", one.login.as_str()), ("terminal", &one.terminal)];
            self.say_for(tf(cx, "guests.goes_on", &named), GOES_ON_SHOWN, cx);
        }
    }

    /// The menu has nothing to say once nobody is there.
    pub fn leave_empty_visits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.guests().is_empty() {
            self.close_visits(window, cx);
        }
    }

    // ---- ending ----

    fn end_sharing(&mut self, grant: &str, about: String, window: &mut Window, cx: &mut Context<Self>) {
        let request = Request::Revoke { grant_id: grant.to_owned(), capability: None };
        self.end_one(grant, request, window, cx, move |this, _, cx| {
            this.say(tf(cx, "guests.stopped", &[("about", &about)]), None, false, cx);
        });
    }

    /// What the key ends of teammates: every sharing that stands, whether somebody is there, was
    /// there, or has not used the code yet. Each of them could come in a moment later.
    fn to_end(&self) -> Vec<(String, String)> {
        let up = matches!(self.service, Service::Up);
        let known = self.remote().filter(|_| up).map(standing).unwrap_or_default();
        let mut all: Vec<_> = known.iter().map(|one| (one.grant.clone(), one.about())).collect();
        // The service may not have told of the one that has just begun.
        if let Some(code) = self.live_code.as_ref().filter(|code| up && code.stands())
            && all.iter().all(|(grant, _)| *grant != code.grant)
        {
            all.push((code.grant.clone(), code.about()));
        }
        all
    }

    /// Whether the gesture below has something to do, or its owner may think so.
    pub fn may_cut(&self) -> bool {
        self.remote().is_some_and(|remote| remote.on) || !self.guests().is_empty() || !self.to_end().is_empty()
    }

    /// The one gesture that cuts everybody off (WR-UI-10): it ends every sharing with a teammate,
    /// and turns remote access off where one's own browser is, or that would be back within seconds.
    /// Whatever is open stays as it is.
    pub fn cut_everybody(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = self.remote().is_some_and(|remote| !remote.connected.is_empty());
        if own {
            self.cut_browsers(window, cx);
        }
        let all = self.to_end();
        self.visits.sharings.close_all();
        if !own && all.is_empty() {
            self.say(t(cx, "guests.nobody"), None, false, cx);
        }
        for (grant, about) in all {
            self.end_sharing(&grant, about, window, cx);
        }
        cx.notify();
    }

    // ---- the sign ----

    /// The sign in a title bar that has `room` for it, or `most` where the tabs give way. It says
    /// who is there also where that hides what else the bar has; those left out are counted.
    pub fn sign_of_guests(&self, room: f32, most: f32, window: &Window, cx: &gpui::App) -> Option<Sign> {
        let people: Vec<String> = self.guests().iter().map(|guest| does(guest, cx)).collect();
        if people.is_empty() {
            return None;
        }
        let browser = self.remote().and_then(|remote| remote.connected.first()).map(|first| printable(&first.label));
        let own = browser.is_some();
        let browser = browser.map(|name| tf(cx, "remote.marker", &[("name", &name)]).to_string());
        let whole = browser.into_iter().chain(people.iter().cloned()).collect::<Vec<_>>().join(BETWEEN).into();
        let wide = |text: &str| Self::text_width(text, FontWeight::SEMIBOLD, window).ceil() + 1.;
        // The icons, the words, how many more, and the inside, the edges and the room of the button.
        let width = |words: &str, more: usize, fit: Fit| {
            let more = if more > 0 { wide(&format!("+{more}")) + fit.gap } else { 0. };
            let icons = [own, !fit.tight].into_iter().filter(|there| *there).count() as f32;
            icons * (ICON + fit.gap) + wide(words) + more + 2. * (fit.inside + 1. + fit.beside)
        };
        let (words, more) = that_fit(&people, |words, more| width(words, more, WIDE) <= room);
        let fit = if width(&words, more, WIDE) <= room { WIDE } else { TIGHT };
        let width = width(&words, more, fit).min(most.max(0.));
        Some(Sign { words: words.into(), more, whole, own, fit, width })
    }

    pub fn draw_sign(&self, sign: Sign, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let danger = c(t_.danger);
        let Sign { words, more, whole, own, fit, width } = sign;
        let more = (more > 0).then(|| {
            let more = format!("+{more}");
            div().debug_selector(|| format!("guests more {more}")).flex_none().child(more)
        });
        let sign = div()
            .id("guests-sign")
            .debug_selector(|| "guests sign".into())
            .h(u(26.))
            .w_full()
            .px(u(fit.inside))
            .flex()
            .items_center()
            .gap(u(fit.gap))
            .rounded(u(5.))
            .border_1()
            .border_color(danger)
            .bg(c(t_.base))
            .text_color(danger)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .focus_visible(|d| d.border_color(c(t_.text)).border_2())
            .tooltip(tip(whole.clone()))
            .children(own.then(|| icon("browser", ICON, danger)))
            .children((!fit.tight).then(|| icon("people", ICON, danger)))
            .child(cut(words).flex_1())
            .children(more);
        let sign = telling(sign, whole.clone()).role(Role::Button).aria_label(whole).aria_expanded(self.has_visits_open());
        let sign = stop(sign, "guests-sign".into(), cx)
            // The keyboard stays where it is until the menu takes it.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                // The second of a double click was meant for the first.
                if ev.click_count() < 2 {
                    this.turn_visits(window, cx);
                }
            }));
        let place = div().flex_none().h_full().w(u(width)).px(u(fit.beside)).flex().items_center().occlude().child(sign);
        // Not covered by the column over a narrow window, nor by anything that is opened.
        deferred(place).with_priority(3).into_any_element()
    }

    // ---- its menu ----

    fn turn_visits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_visits_open() {
            return self.close_visits(window, cx);
        }
        let first = cx.focus_handle().tab_index(0).tab_stop(true);
        let menu =
            Menu { before: window.focused(cx), within: cx.focus_handle(), first: first.clone(), scroll: ScrollHandle::new() };
        cx.global::<Stops>().lies_over(Some(menu.scroll.clone()));
        self.visits.menu = Some(menu);
        window.focus(&first, cx);
        cx.notify();
    }

    /// Closes the menu; the keyboard goes back to where it was, unless it is somewhere else by now.
    pub fn close_visits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.visits.menu.take() else { return };
        cx.global::<Stops>().lies_over(None);
        let has_it = menu.first.is_focused(window) || menu.within.contains_focused(window, cx);
        if has_it || window.focused(cx).is_none() {
            match menu.before {
                Some(before) => window.focus(&before, cx),
                None => self.focus_terminal(window, cx),
            }
        }
        cx.notify();
    }

    /// What had the keyboard in the menu is gone, a button for example. `false`: no menu is open.
    pub fn keep_keyboard_in_visits(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = &self.visits.menu else { return false };
        window.focus(&menu.first.clone(), cx);
        true
    }

    /// Where the menu is on the screen, once it was laid out.
    pub fn visits_place(&self) -> Option<ScrollHandle> {
        self.visits.menu.as_ref().map(|menu| menu.scroll.clone())
    }

    /// The part in which Tab stays, if the menu is open.
    pub fn within_visits(&self) -> Option<&FocusHandle> {
        self.visits.menu.as_ref().map(|menu| &menu.within)
    }

    /// A key while the menu is open: nothing that lies under it gets one. `false`: not for the menu,
    /// but for the button with the keyboard or a command.
    pub fn visits_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = &self.visits.menu else { return false };
        match ev.keystroke.key.as_str() {
            "enter" | "space" => return ev.is_held,
            "escape" => self.close_visits(window, cx),
            "tab" => self.move_on(ev.keystroke.modifiers.shift, window, cx),
            key @ ("pageup" | "pagedown") => page(&menu.scroll, key == "pagedown"),
            _ => {}
        }
        cx.notify();
        true
    }

    /// Under the title bar, below the sign.
    pub fn draw_visits(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.visits.menu.as_ref()?;
        let t_ = theme(cx);
        let guests = self.guests();
        let mut can_end = false;
        let title =
            div().flex().items_center().gap(u(12.)).child(
                wrap(t(cx, "guests.title")).flex_1().text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::SEMIBOLD),
            );
        let mut list = div().px(u(16.)).py(u(12.)).child(title);
        let row = || div().mt(u(10.)).pt(u(10.)).border_t_1().border_color(c(t_.line));
        let foot = || div().mt(u(8.)).flex().flex_wrap().gap(u(8.));
        for guest in &guests {
            let when = match guest.ended {
                true => t(cx, "guests.over").to_string(),
                false => {
                    let since = guest.since.map(|ms| lasted(now_ms() - ms, cx));
                    let parts: Vec<_> = since.into_iter().chain([until(&guest.until, cx)]).collect();
                    parts.join(BETWEEN)
                }
            };
            let says = row().child(wrap(does(guest, cx)).font_weight(FontWeight::SEMIBOLD)).child(small(cx).child(wrap(when)));
            can_end |= !guest.ended;
            list = list.child(says.children((!guest.ended).then(|| foot().child(self.end_button("guests", guest, cx)))));
        }
        let browsers = self.remote().map(|remote| remote.connected.clone()).unwrap_or_default();
        if !browsers.is_empty() {
            let cut_off = button("guests-cut-off", t(cx, "guests.disconnect_own"), Kind::Danger, cx).h(u(26.)).on_click(
                cx.listener(|this, _, window, cx| {
                    if this.steady("guests") {
                        this.cut_browsers(window, cx);
                    }
                }),
            );
            let settings = button("guests-settings", t(cx, "guests.settings"), Kind::Plain, cx).h(u(26.)).on_click(cx.listener(
                |this, _, window, cx| {
                    if this.steady("guests") {
                        this.close_visits(window, cx);
                        this.open_settings_page(Page::Remote, window, cx);
                    }
                },
            ));
            let mut own = row();
            for browser in &browsers {
                let name = wrap(printable(&browser.label)).font_weight(FontWeight::SEMIBOLD);
                own = own.child(name).child(small(cx).child(wrap(lasted(now_ms() - browser.since_ms, cx))));
            }
            let own = own.child(foot().child(cut_off).child(settings));
            list = list.child(own.child(small(cx).mt(u(6.)).child(wrap(t(cx, "guests.also_off")))));
            can_end = true;
        }
        if !can_end {
            let close = button("guests-close", t(cx, "button.close"), Kind::Plain, cx).h(u(26.));
            let close = close.on_click(cx.listener(|this, _, window, cx| this.close_visits(window, cx)));
            list = list.child(foot().justify_end().child(close));
        }
        let words = guests.iter().map(|guest| does(guest, cx)).collect::<Vec<_>>().join(". ");
        let (wide, high) = (Self::width(window), Self::height(window));
        let width = MENU.min(wide - 16.);
        let right = self.beside_controls().min(wide - width - 8.).max(8.);
        let sheet = div()
            .id("guests")
            .debug_selector(|| "guests menu".into())
            .role(Role::Dialog)
            .aria_label(t(cx, "guests.title"))
            .aria_description(words)
            .absolute()
            .top(u(TITLE_HEIGHT + 2.))
            .right(u(right))
            .w(u(width))
            .max_h(u(high - TITLE_HEIGHT - 10.))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll)
            .track_focus(&menu.first)
            .occlude()
            .bg(c(t_.raised))
            .border_1()
            .border_color(c(t_.danger))
            .rounded(u(8.))
            .child(list)
            .on_mouse_down_out(cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                // The sign itself turns it.
                if !this.is_on_sign(ev, window, cx) {
                    this.close_visits(window, cx);
                }
            }));
        // A press beside it is not one on what lies there.
        let under = div().absolute().inset_0().child(div().absolute().inset_0().top(u(TITLE_HEIGHT)).occlude());
        let menu = under.track_focus(&menu.within).child(sheet);
        Some(deferred(menu).with_priority(3).into_any_element())
    }

    fn is_on_sign(&self, ev: &MouseDownEvent, window: &Window, cx: &gpui::App) -> bool {
        let Some(sign) = self.sign_in_bar(window, cx) else { return false };
        let scale = Self::scale(window);
        let right = Self::width(window) - self.beside_controls();
        let (x, y) = (f32::from(ev.position.x) / scale, f32::from(ev.position.y) / scale);
        y < TITLE_HEIGHT && (right - sign.width..right).contains(&x)
    }

    /// "End sharing", for one of them; `place`: where the button stands.
    fn end_button(&self, place: &'static str, guest: &Guest, cx: &mut Context<Self>) -> AnyElement {
        let of = guest.clone();
        let end = button(format!("{place} {}", guest.grant), t(cx, "guests.end"), Kind::Danger, cx)
            .aria_label(tf(cx, "guests.end_one", &[("about", &guest.about())]))
            .h(u(26.))
            .when(self.ending.contains(&guest.grant), |d| d.opacity(0.5))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if !this.steady(place) {
                    return;
                }
                if place == "begun" {
                    this.visits.sharings.close_first();
                }
                this.end_sharing(&of.grant, of.about(), window, cx);
            }));
        let id = if place == "begun" { place } else { &guest.grant };
        div().debug_selector(|| format!("end {id}")).flex_none().child(end).into_any_element()
    }

    // ---- the note ----

    fn begun_words(&self, one: &Guest, cx: &gpui::App) -> SharedString {
        let key = if one.types { "guests.began_typing" } else { "guests.began_watching" };
        let until = until(&one.until, cx);
        tf(cx, key, &[("login", &one.login), ("terminal", &one.terminal), ("until", &until)])
    }

    /// A terminal is shared live, and this window did not begin it (R-16). It stays until it is
    /// closed or the sharing is over, and it takes no key.
    pub fn draw_begun(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let one = self.begun_sharing()?.clone();
        let t_ = theme(cx);
        let words = self.begun_words(&one, cx);
        let away = icon_button("begun-close", "close", t(cx, "button.close"), cx).on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.close_begun(cx);
        }));
        let top = div().flex().items_start().gap(u(9.));
        let top = top.child(div().pt(u(2.)).child(icon("sign-waiting", 14., c(t_.warning))));
        let top = top.child(wrap(words.clone()).flex_1()).child(away);
        let foot = div().mt(u(8.)).flex().justify_end().child(self.end_button("begun", &one, cx));
        let note = telling(div().id("begun"), words).debug_selector(|| "begun".into()).occlude().flex_none();
        let note = note.w(u(NOTE.min(Self::width(window) - 24.))).pl(u(12.)).pr(u(8.)).py(u(8.));
        let note = note.bg(c(t_.raised)).border_1().border_color(c(t_.warning)).rounded(u(8.)).child(top).child(foot);
        let note = note.child(self.note_cover());
        Some(note.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.close_begun(cx);
        })))
    }

    fn close_begun(&mut self, cx: &mut Context<Self>) {
        if self.steady("begun") {
            self.visits.sharings.close_first();
            cx.notify();
        }
    }

    /// The key for what needs you: closes the note and goes to the terminal it is about. It ends
    /// nothing.
    pub fn go_to_begun(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.begun_sharing().is_none() {
            return false;
        }
        let Some(one) = self.visits.sharings.close_first() else { return false };
        if self.terminal(&one.session).is_some() {
            self.go_to(&one.session, window, cx);
        }
        cx.notify();
        true
    }

    /// What a click in the menu and on the note is about, and what moves them.
    pub fn visits_shown(&self) -> [Option<(&'static str, String)>; 2] {
        let menu = self.visits.menu.as_ref().map(|_| {
            let guests: Vec<_> = self.guests().into_iter().map(|guest| (guest.grant, guest.ended)).collect();
            let own = self.remote().map_or(0, |remote| remote.connected.len());
            ("guests", format!("{guests:?} {own}"))
        });
        let begun = self.begun_sharing().map(|one| {
            let cards = (self.waiting_question().map(|q| &q.id), self.asked_line().is_some(), self.called_card().is_some());
            let above = (cards, self.over_the_terminals().is_some(), self.has_band(), self.find.is_some());
            ("begun", format!("{} {above:?}", one.grant))
        });
        [menu, begun]
    }
}
