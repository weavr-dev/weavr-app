//! Settings: every change is seen at once and kept. Team and remote access live here too.
use std::rc::Rc;

use gpui::{ClickEvent, Context, Div, FontWeight, Role, SharedString, Stateful, Toggled, Window, div, prelude::*, svg};
use weavr_app_model::keymap::{Command, Side, TABLE};
use weavr_app_model::mac::MAC;
use weavr_app_model::settings::{Look, MOST_WORK, Settings, Strip, USUAL_WORK};
use weavr_app_model::text::Lang;
use weavr_client::{LinkState, PairPicture, PairState, RemoteBrowser, RemoteNear, Request, Response};

use super::column::ago;
use super::dialogs::segments;
use super::overlay::{Overlay, Page};
use super::pair_picture::{draw_pair_picture, fits_in};
use super::parts::{Kind, button, cut, read, small, wrap};
use super::shell::{Shell, now_ms};
use super::stops::{Stops, into_sight_if, stop};
use super::style::{c, mono_font, t, tf, theme, u};
use super::talk_view::date_words;
use crate::program::{BUILD, notices_file};

pub const PAGES: &[(Page, &str)] = &[
    (Page::Look, "settings.look"),
    (Page::Terminals, "settings.terminals"),
    (Page::Usage, "settings.usage"),
    (Page::Artifacts, "settings.artifacts"),
    (Page::Jobs, "settings.jobs"),
    (Page::Servers, "settings.servers"),
    (Page::Alerts, "settings.alerts"),
    (Page::Keyboard, "settings.keyboard"),
    (Page::Mods, "settings.mods"),
    (Page::Team, "settings.team"),
    (Page::Remote, "settings.remote"),
    (Page::Updates, "settings.updates"),
    (Page::Experimental, "settings.experimental"),
    (Page::About, "settings.about"),
];

/// A line stands above these in the list of pages.
const APART: [Page; 3] = [Page::Alerts, Page::Team, Page::Updates];
/// Where there is less room than this the pages stand above the chosen one.
const BESIDE: f32 = 630.;
/// Rows of settings that are wider are hard to follow from their words to their switch.
const WIDEST: f32 = 860.;

type Flag = fn(&mut Settings) -> &mut bool;

impl Shell {
    /// Up and down change the page while the list of pages has the keyboard.
    pub fn settings_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Overlay::Settings(page)) = &mut self.overlay else { return false };
        if !self.panel.is_focused(window) {
            return false;
        }
        let at = PAGES.iter().position(|(p, _)| p == page).unwrap_or(0);
        let next = match key {
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(PAGES.len() - 1),
            _ => return false,
        };
        *page = PAGES[next].0;
        let page = *page;
        cx.global::<Stops>().to_top();
        self.load_page(page, window, cx);
        cx.notify();
        true
    }

    /// In the place of the terminals, which is `room` wide.
    pub fn draw_settings(&self, page: Page, room: f32, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let beside = room >= BESIDE;
        let heading = || div().text_size(u(18.)).line_height(u(24.)).font_weight(FontWeight::SEMIBOLD);
        let mut pages = div()
            .id("pages")
            .role(Role::TabList)
            .aria_label(t(cx, "cmd.settings"))
            .track_focus(&self.panel)
            .debug_selector(|| "pages".into())
            .flex_none()
            .flex()
            .map(|d| match beside {
                true => d.flex_col().w(u(if room < 800. { 190. } else { 230. })).h_full().px(u(12.)).py(u(20.)),
                false => d.flex_wrap().w_full().px(u(8.)).py(u(6.)),
            })
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.accent)))
            .when(beside, |d| d.child(heading().px(u(10.)).mb(u(14.)).child(wrap(t(cx, "cmd.settings")))));
        let mut title = SharedString::default();
        for (i, (this_page, key)) in PAGES.iter().enumerate() {
            let (this_page, chosen, label) = (*this_page, *this_page == page, t(cx, key));
            if chosen {
                title = label.clone();
            }
            let line = beside && APART.contains(&this_page);
            pages = pages.children(line.then(|| div().h(u(1.)).flex_none().mx(u(6.)).my(u(8.)).bg(c(t_.line))));
            pages = pages.child(
                super::palette::row(("row", i), chosen, cx)
                    .role(Role::Tab)
                    .aria_label(label.clone())
                    .px(u(10.))
                    // Above the page every line of them takes room from it.
                    .when(!beside, |d| d.h(u(26.)).px(u(8.)))
                    .when(chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(cut(label))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_settings_page(this_page, window, cx))),
            );
        }
        let body = match page {
            Page::Look => self.draw_look(cx),
            Page::Terminals => self.draw_terminals(cx),
            Page::Usage => self.draw_usage(cx),
            Page::Artifacts => self.draw_artifacts(cx),
            Page::Jobs => self.draw_jobs(cx),
            Page::Servers => self.draw_servers(cx),
            Page::Mods => self.draw_mods(cx),
            Page::Alerts => self.draw_alerts(cx),
            Page::Keyboard => self.draw_keyboard(cx),
            Page::Team => self.draw_team(cx),
            Page::Remote => self.draw_remote(cx),
            Page::Updates => self.draw_updates(cx),
            Page::Experimental => self.draw_experimental(cx),
            Page::About => self.draw_about(cx),
        };
        let side = if beside { 36. } else { 18. };
        let head = heading().flex_none().pt(u(if beside { 20. } else { 10. })).pb(u(8.)).px(u(side)).child(cut(title));
        let content = div()
            .id(("page", page as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&cx.global::<Stops>().scroll)
            .debug_selector(|| "page".into())
            .px(u(side))
            .pb(u(18.))
            .child(div().w_full().max_w(u(WIDEST)).child(body));
        let line = div().flex_none().bg(c(t_.line));
        div()
            .size_full()
            .flex()
            .when(!beside, |d| d.flex_col())
            .child(pages)
            .child(if beside { line.w(u(1.)).h_full() } else { line.h(u(1.)).w_full() })
            .child(div().flex_1().min_w_0().min_h_0().flex().flex_col().child(head).child(content))
    }

    fn draw_look(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.settings;
        let look = [(Look::System, "look.system"), (Look::Dark, "look.dark"), (Look::Light, "look.light")];
        let look = look.map(|(v, key)| (t(cx, key), s.look == v, v)).to_vec();
        let lang = [(None, "look.system"), (Some(Lang::En), "look.english"), (Some(Lang::Tr), "look.turkish")];
        let lang = lang.map(|(v, key)| (t(cx, key), s.language == v, v)).to_vec();
        let sizes = vec![("−".into(), false, -1), (s.text_size.to_string().into(), true, 0), ("+".into(), false, 1)];
        let strip =
            [(Strip::Icons, "look.strip_icons"), (Strip::Names, "look.strip_names"), (Strip::Hidden, "look.strip_hidden")];
        let strip = strip.map(|(v, key)| (t(cx, key), s.strip == v, v)).to_vec();
        let strip = segments("strip", strip, cx, |this, v, window, cx| this.set(window, cx, |s| s.strip = v));
        let look = segments("look", look, cx, |this, v, window, cx| this.set(window, cx, |s| s.look = v));
        let lang = segments("lang", lang, cx, |this, v, window, cx| this.set(window, cx, |s| s.language = v));
        let sizes = segments("size", sizes, cx, |this, by, window, cx| this.set(window, cx, |s| s.grow_text(by)));
        let (most, never) = (s.group_work.unwrap_or(USUAL_WORK), s.group_work.is_none());
        let work = vec![
            ("−".into(), false, Some(most.saturating_sub(1).max(1))),
            (most.to_string().into(), !never, Some(most)),
            ("+".into(), false, Some((most + 1).min(MOST_WORK))),
            (t(cx, "look.work_never"), never, None),
        ];
        let work = segments("work", work, cx, |this, v, window, cx| this.set(window, cx, |s| s.group_work = v));
        div()
            .child(setting("look.colours", "look.colours_hint", look, cx))
            .child(setting("look.language", "", lang, cx))
            .child(setting("look.size", "look.size_hint", sizes, cx))
            .child(self.flag("column", "look.column", "look.column_hint", |s| &mut s.column, cx))
            .child(setting("look.strip", "look.strip_hint", strip, cx))
            .child(self.flag("only-agents", "look.only_agents", "look.only_agents_hint", |s| &mut s.only_agents, cx))
            .child(self.flag("only-titles", "look.only_titles", "look.only_titles_hint", |s| &mut s.only_titles, cx))
            .child(setting("look.work", "look.work_hint", work, cx))
            .child(self.flag("f1", "look.f1", "look.f1_hint", |s| &mut s.f1, cx))
    }

    fn draw_terminals(&self, cx: &mut Context<Self>) -> Div {
        let asks = self.settings.ask_before_closing;
        let ways = [(false, "terminals.close_at_once"), (true, "terminals.close_asks")];
        let ways = ways.map(|(v, key)| (t(cx, key), asks == v, v)).to_vec();
        let ways = segments("closing", ways, cx, |this, v, window, cx| this.set(window, cx, |s| s.ask_before_closing = v));
        div()
            .child(self.draw_history_switch(cx))
            .child(self.flag("goes-on", "terminals.goes_on", "terminals.goes_on_hint", |s| &mut s.goes_on, cx))
            .child(self.draw_awake_switch(cx))
            .child(setting("terminals.closing", "terminals.closing_hint", ways, cx))
            .child(self.flag("open-pastes", "terminals.open_pastes", "terminals.open_pastes_hint", |s| &mut s.open_pastes, cx))
            // Last: a line that comes with it moves no other switch.
            .children(self.draw_sign_in(cx))
    }

    fn draw_alerts(&self, cx: &mut Context<Self>) -> Div {
        div()
            .child(note(t(cx, "alerts.when"), cx))
            .child(self.flag("waiting", "alerts.waiting", "", |s| &mut s.tell_waiting, cx))
            .child(self.flag("asked", "alerts.questions", "", |s| &mut s.tell_questions, cx))
            .child(self.flag("finished", "alerts.finished", "", |s| &mut s.tell_finished, cx))
            // A Mac has a number and no strip, and elsewhere there is neither.
            .children(cfg!(windows).then(|| self.flag("icon-works", "alerts.icon_works", "", |s| &mut s.icon_works, cx)))
            .children(
                (cfg!(windows) || MAC)
                    .then(|| self.flag("icon-finished", "alerts.icon_finished", "", |s| &mut s.icon_finished, cx)),
            )
            .child(self.flag("messages", "alerts.messages", "alerts.messages_hint", |s| &mut s.messages, cx))
            .child(self.flag("skill", "alerts.skill", "alerts.skill_hint", |s| &mut s.offer_skill, cx))
            .child(note(t(cx, "alerts.never"), cx))
    }

    fn draw_keyboard(&self, cx: &mut Context<Self>) -> Div {
        let mut list = div()
            .child(note(t(cx, "keyboard.note"), cx))
            .child(note(t(cx, "keyboard.links"), cx))
            .child(note(t(cx, "keyboard.more"), cx));
        for entry in TABLE.iter().filter(|e| !e.command.keys(MAC).is_empty() && !matches!(e.command, Command::GoToTab(1..))) {
            let keys = match entry.command {
                Command::GoToTab(_) => format!("{} – 9", Command::GoToTab(0).shortcut()),
                Command::Focus(Side::Left | Side::Right | Side::Up | Side::Down) | Command::Grow(_) => entry.command.shortcut(),
                _ => entry.command.keys(MAC).join(", "),
            };
            let row = div().min_h(u(28.)).py(u(4.)).flex().items_center().gap(u(12.));
            list = list.child(row.child(wrap(t(cx, entry.text)).flex_1()).child(small(cx).flex_none().child(keys)));
        }
        list
    }

    fn draw_remote(&self, cx: &mut Context<Self>) -> Div {
        let Some(remote) = self.look.remote.clone() else { return div().child(note(t(cx, "remote.too_old"), cx)) };
        let on = remote.on;
        let logged_in = !matches!(self.look.link, None | Some(LinkState::Local));
        let switch = switch("remote", on, t(cx, "remote.title"), cx).on_click(cx.listener(move |this, _, window, cx| {
            if on {
                this.cut_browsers(window, cx);
            } else if this.steady("remote") {
                // Not by a click that was to cut the browsers off.
                this.ask(Request::RemoteSet { on: true }, window, cx, |_, _, _, _| {});
            }
        }));
        let page = div().child(setting("remote.title", "remote.what", switch, cx));
        let page = page.children((!on && !logged_in).then(|| note(t(cx, "remote.needs_account"), cx)));
        // It does not depend on the switch above. `None`: the service is from before it.
        let page = page.children(remote.notices.map(|on| self.draw_notices(on, cx)));
        if !on {
            return page;
        }
        // `None`: the service does not offer it, and nothing of it is seen (`remote-6`).
        let page = page.children(remote.near.as_ref().map(|near| self.draw_near(near, cx)));
        let mut page =
            page.child(div().mt(u(14.)).mb(u(4.)).font_weight(FontWeight::SEMIBOLD).child(wrap(t(cx, "remote.browsers"))));
        for browser in &remote.browsers {
            let connected = remote.connected.iter().find(|b| b.browser_id == browser.id).map(|b| b.near);
            page = page.child(self.draw_browser(browser, connected, cx));
        }
        if remote.browsers.is_empty() {
            page = page.child(note(t(cx, "remote.no_browser"), cx));
        }
        let pair = button("pair", t(cx, "remote.pair"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.new_browser_code(window, cx)));
        // Before the code (`remote-1` §8, question 1).
        page = page.child(note(t(cx, "remote.allows"), cx)).child(note(t(cx, "remote.page"), cx));
        page = page.child(div().mt(u(12.)).flex().child(pair));
        page.children(self.code_shown().map(|(code, picture)| {
            // Nothing in a window of the app can be selected.
            let copy = self.copy_button("copy-browser-code", "team.copy_code", code.clone(), cx);
            let shown = div().font(mono_font(true, false, cx)).text_size(u(20.)).line_height(u(28.)).child(wrap(code.clone()));
            let shown = read(shown, code.into());
            let scroll = cx.global::<Stops>().scroll.clone();
            let picture = picture.filter(|picture| fits_in(picture, scroll.bounds().size));
            let sight = into_sight_if(self.code_arrived.clone(), scroll);
            let says = t(cx, "remote.camera");
            let words = div()
                .flex_1()
                .min_w(u(230.))
                .child(div().flex().flex_wrap().items_center().gap(u(14.)).child(shown).child(copy))
                .child(note(t(cx, "remote.code_what"), cx))
                .children(picture.is_some().then(|| note(says.clone(), cx)));
            let beside = div().mt(u(12.)).p(u(14.)).bg(c(theme(cx).screen)).rounded(u(5.));
            let beside = beside.relative().flex().flex_wrap().items_center().gap(u(14.)).child(words);
            // Of a box that is higher than the window, the picture is what has to be seen whole.
            match picture {
                Some(picture) => beside.child(draw_pair_picture(picture, says).child(sight)),
                None => beside.child(sight),
            }
        }))
    }

    /// Whether this computer may tell its owner's phones that an agent has finished.
    fn draw_notices(&self, on: bool, cx: &mut Context<Self>) -> Div {
        let switch = switch("notices", on, t(cx, "remote.notices"), cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("notices") {
                this.ask(Request::RemoteNotices { on: !on }, window, cx, |_, _, _, _| {});
            }
        }));
        setting("remote.notices", "remote.notices_hint", switch, cx)
    }

    /// Whether paired devices may also come straight, and where they find this computer.
    fn draw_near(&self, near: &RemoteNear, cx: &mut Context<Self>) -> Div {
        let on = near.on;
        let switch = switch("near", on, t(cx, "remote.near"), cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("near") {
                this.ask(Request::RemoteNear { on: !on }, window, cx, |_, _, _, _| {});
            }
        }));
        let says = on.then(|| match &near.at {
            Some(at) => tf(cx, "remote.near_at", &[("address", at)]),
            None => t(cx, "remote.near_nowhere"),
        });
        div().child(setting("remote.near", "remote.near_hint", switch, cx)).children(says.map(|says| note(says, cx)))
    }

    /// `connected`: whether it came straight, in the same network.
    fn draw_browser(&self, browser: &RemoteBrowser, connected: Option<bool>, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let id = browser.id.clone();
        let when = match connected {
            Some(true) => t(cx, "remote.connected_near"),
            Some(false) => t(cx, "remote.connected_now"),
            None => tf(cx, "remote.last_used", &[("when", &ago(browser.last_used_at_ms, now_ms(), cx))]),
        };
        let forget = button(format!("forget {id}"), t(cx, "remote.forget"), Kind::Plain, cx);
        let forget = forget.when(self.ending.contains(&id), |d| d.opacity(0.5)).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                if this.steady("remote") {
                    this.end_one(&id, Request::RemoteForget { browser: id.clone() }, window, cx, |_, _, _| {});
                }
            },
        ));
        let app = browser.app.map(|app| t(cx, if app { "remote.app" } else { "remote.browser" }));
        let paired = tf(cx, "remote.paired", &[("when", &date_words(browser.paired_at_ms, cx))]);
        let about: Vec<_> = app.into_iter().chain([paired]).map(String::from).collect();
        let about = small(cx).child(wrap(about.join(" · ")));
        let (of, name) = (browser.id.clone(), browser.label.clone());
        let knows_names = browser.app.is_some();
        let rename = button(format!("rename {of}"), t(cx, "menu.rename"), Kind::Plain, cx);
        let rename = rename.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            if this.steady("remote") {
                this.open_rename_device(&of, &name, window, cx);
            }
        }));
        let when = small(cx).when(connected.is_some(), |d| d.text_color(c(t_.danger))).child(when);
        let words = div().flex_1().min_w_0().child(cut(browser.label.clone())).child(about).child(when);
        let row = div().flex().items_center().gap(u(12.)).child(words).children(knows_names.then_some(rename)).child(forget);
        let messages = self.draw_phone_messages(browser, cx).map(|d| d.mt(u(4.)));
        div().py(u(8.)).border_b_1().border_color(c(t_.line)).child(row).children(messages)
    }

    pub fn new_browser_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(Request::RemotePair, window, cx, |this, reply, _, cx| {
            if let Response::RemoteCode { code, offer, .. } = reply {
                let picture = this.look.account.as_ref().and_then(|account| PairPicture::new(account, &code));
                this.code = Some((code.0, offer, picture.map(Rc::new)));
                this.code_arrived.set(true);
                cx.notify();
            }
        });
    }

    /// The code for a new browser and its picture, while it can still be used.
    fn code_shown(&self) -> Option<(String, Option<Rc<PairPicture>>)> {
        let (code, offer, picture) = self.code.as_ref()?;
        let remote = self.look.remote.as_ref().filter(|r| r.on)?;
        // The status of a moment ago is still about the code before.
        let good = remote.offer < *offer || (remote.offer == *offer && matches!(remote.pairing, PairState::Waiting { .. }));
        good.then(|| (code.clone(), picture.clone()))
    }

    fn draw_about(&self, cx: &mut Context<Self>) -> Div {
        let licences =
            button("licences", t(cx, "about.licences"), Kind::Plain, cx).on_click(cx.listener(
                |this, _, _, cx| match notices_file() {
                    Ok(file) => cx.open_with_system(&file),
                    Err(_) => this.say(t(cx, "about.no_licences"), None, true, cx),
                },
            ));
        // The number does not say what it was made from; a report has to.
        let service = self.updates.known.as_ref().map(|known| known.running.as_str());
        let made = |build: &str| weavr_client::commit(build).unwrap_or(build).to_owned();
        let build = match service.filter(|service| !service.is_empty()) {
            Some(service) => tf(cx, "about.builds", &[("app", &made(BUILD)), ("service", &made(service))]),
            None => tf(cx, "about.build", &[("app", &made(BUILD))]),
        };
        let version = tf(cx, "about.version", &[("version", weavr_client::number(BUILD))]);
        div()
            .child(div().pt(u(6.)).child(wrap(version)))
            .child(note(build, cx))
            .child(note(t(cx, "about.keeps_running"), cx))
            .child(note(t(cx, "about.licence"), cx))
            .child(div().mt(u(4.)).flex().child(licences))
            .child(super::star::star_line(cx))
    }

    pub fn flag(&self, id: &'static str, label: &str, hint: &str, flag: Flag, cx: &mut Context<Self>) -> Div {
        let on = *flag(&mut self.settings.clone());
        let switch = switch(id, on, t(cx, label), cx)
            .on_click(cx.listener(move |this, _, window, cx| this.set(window, cx, |s| *flag(s) = !on)));
        setting(label, hint, switch, cx)
    }
}

pub fn setting(label: &str, hint: &str, control: impl IntoElement, cx: &gpui::App) -> Div {
    let hint = if hint.is_empty() { SharedString::default() } else { t(cx, hint) };
    setting_said(t(cx, label), hint, control, cx)
}

/// The same with words that are not in the catalog.
pub fn setting_said(label: SharedString, hint: SharedString, control: impl IntoElement, cx: &gpui::App) -> Div {
    // With large text in a small window the control goes below its words.
    let words = div().flex_1().min_w(u(130.)).child(wrap(label).line_height(u(18.)));
    let words = if hint.is_empty() { words } else { words.child(small(cx).child(read(wrap(hint.clone()), hint))) };
    div()
        .py(u(10.))
        .border_b_1()
        .border_color(c(theme(cx).line))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(u(16.))
        .child(words)
        .child(control)
}

pub fn note(text: SharedString, cx: &gpui::App) -> Stateful<Div> {
    read(wrap(text.clone()), text).py(u(8.)).line_height(u(18.)).text_color(c(theme(cx).muted))
}

pub fn switch(id: impl Into<gpui::ElementId>, on: bool, name: SharedString, cx: &gpui::App) -> Stateful<Div> {
    let (t_, id) = (theme(cx), id.into());
    let picture = svg().path(if on { "switch-on" } else { "switch-off" }).w(u(34.)).h(u(18.));
    let switch = div()
        .id(id.clone())
        .debug_selector(|| format!("switch {name}"))
        .role(Role::Switch)
        .aria_label(name)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .flex_none()
        .flex()
        .items_center()
        .gap(u(8.))
        .p(u(3.))
        .rounded(u(4.))
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|d| d.border_color(c(t_.text)))
        .cursor_pointer()
        .child(small(cx).flex_none().child(wrap(t(cx, if on { "switch.on" } else { "switch.off" }))))
        .child(picture.text_color(c(if on { t_.accent } else { t_.border })));
    stop(switch, id, cx)
}
