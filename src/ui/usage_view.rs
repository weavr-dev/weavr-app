//! How much of the accounts of the agents is used (`adapter-16`): the page of the settings, and its
//! numbers for the sign in the bar of shortcuts. The service asks the tools; the values are only in
//! its memory and in this window, and no mod is told them (U-7).
use std::collections::BTreeSet;

use gpui::{Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*, relative};
use weavr_app_model::used::counts;
use weavr_client::{Request, Response, ToolUsage, ToolVersion, UsageLook};
use weavr_types::UsageLimit;

use super::agents::badge_alone;
use super::column::ago;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, small, wrap};
use super::settings_view::{note, setting, switch};
use super::shell::{Place, Shell, in_front, now_ms};
use super::style::{c, t, tf, theme, u};

/// The contract of a service that can be asked.
const KNOWS: u32 = 27;
/// The contract of a service that tells versions.
const KNOWS_VERSIONS: u32 = 31;
/// U-5.
const AGAIN_AFTER: i64 = 15 * 60_000;
/// What a tool told by itself is fetched so often. No program is started for it.
const KNOWN_AFTER: i64 = 60_000;
/// U-6: from here on a limit has the colour of a warning.
const WARNS_FROM: u8 = 80;

#[derive(Default)]
pub struct Usage {
    pub tools: Vec<ToolUsage>,
    /// When it was asked last.
    pub asked_ms: i64,
    /// When it was asked for what it knows already, or for more.
    pub known_ms: i64,
    /// The agents that ran then.
    asked_for: BTreeSet<String>,
    /// How many answers are on their way.
    asking: usize,
    /// The pointer is on the sign of it in the bar of shortcuts.
    pub pointed: bool,
    /// The versions of the installed agents (`adapter-19`); `None` until they were told.
    pub versions: Option<Vec<ToolVersion>>,
    versions_asking: bool,
}

impl Usage {
    /// What is on the page above its switches.
    pub fn state(&self) -> String {
        format!("{} {:?} {:?}", self.asking, self.tools, self.versions)
    }
}

pub fn named(limit: &UsageLimit, cx: &gpui::App) -> SharedString {
    const DAY: u32 = 24 * 60;
    let long = limit.window_mins.map(|mins| match mins {
        10_080 => t(cx, "usage.weekly"),
        DAY => t(cx, "usage.daily"),
        mins if mins % DAY == 0 => tf(cx, "usage.days", &[("n", &(mins / DAY).to_string())]),
        mins => tf(cx, "usage.hours", &[("n", &mins.div_ceil(60).to_string())]),
    });
    match (long, &limit.about) {
        (Some(long), Some(what)) => tf(cx, "usage.of", &[("limit", &long), ("what", what)]),
        (Some(long), None) => long,
        (None, Some(what)) => what.clone().into(),
        (None, None) => t(cx, "usage.limit"),
    }
}

pub fn renews(limit: &UsageLimit, now: i64, cx: &gpui::App) -> Option<SharedString> {
    let minutes = (limit.renews_at_ms? - now).div_euclid(60_000);
    let (n, h, d) = ((minutes % 60).to_string(), minutes / 60, minutes / 1440);
    Some(match minutes {
        ..0 => t(cx, "usage.began"),
        0..60 => tf(cx, "usage.in_minutes", &[("n", &n)]),
        60..1440 => tf(cx, "usage.in_hours", &[("h", &h.to_string()), ("n", &n)]),
        _ => tf(cx, "usage.in_days", &[("d", &d.to_string()), ("h", &(h % 24).to_string())]),
    })
}

pub fn percent(limit: &UsageLimit, cx: &gpui::App) -> SharedString {
    tf(cx, "usage.percent", &[("n", &limit.used_percent.to_string())])
}

/// U-6.
pub fn warns(limit: &UsageLimit) -> bool {
    limit.used_percent >= WARNS_FROM
}

/// The way a limit has gone.
pub fn rail(limit: &UsageLimit, high: f32, colour: u32, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let done = div().h_full().w(relative(f32::from(limit.used_percent) / 100.)).rounded(u(high / 2.)).bg(c(colour));
    div().h(u(high)).rounded(u(high / 2.)).bg(c(t_.line)).child(done)
}

impl Shell {
    fn knows_usage(&self) -> bool {
        self.look.contract >= KNOWS
    }

    pub fn agents_here(&self) -> BTreeSet<String> {
        self.look.agents.iter().flatten().map(|agent| agent.agent.clone()).collect()
    }

    fn ask_usage(&mut self, look: UsageLook, window: &mut Window, cx: &mut Context<Self>) {
        self.usage.known_ms = now_ms();
        if look != UsageLook::Known {
            self.usage.asked_ms = now_ms();
            self.usage.asked_for = self.agents_here();
        }
        self.usage.asking += 1;
        self.try_ask(Request::Usage { look }, window, cx, move |this, reply, _, cx| {
            this.usage.asking = this.usage.asking.saturating_sub(1);
            match reply {
                Ok(Response::Usage { tools }) => this.usage.tools = tools,
                Ok(_) => {}
                // Nobody asked for the other one.
                Err(code) if look == UsageLook::Installed => this.say_refusal(&code, cx),
                Err(_) => {}
            }
            cx.notify();
        });
    }

    /// Whenever the page is opened, also with the switch off (U-5).
    pub fn load_usage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.knows_usage() {
            self.ask_usage(UsageLook::Installed, window, cx);
        }
        self.load_versions(window, cx);
        self.load_tokens(window, cx);
    }

    pub fn load_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.look.contract < KNOWS_VERSIONS || self.usage.versions_asking {
            return;
        }
        self.usage.versions_asking = true;
        self.try_ask(Request::ToolVersions, window, cx, |this, reply, _, cx| {
            this.usage.versions_asking = false;
            if let Ok(Response::ToolVersions { tools }) = reply {
                this.usage.versions = Some(tools);
            }
            cx.notify();
        });
    }

    /// V-3: the tool's own command, in a terminal where its person sees it.
    pub fn update_tool(&mut self, tool: &ToolVersion, window: &mut Window, cx: &mut Context<Self>) {
        let Some((program, args)) = tool.update.split_first() else { return };
        if self.open.is_none() {
            return self.say(t(cx, "versions.no_workspace"), None, true, cx);
        }
        self.close_overlay(window, cx);
        let name = Some(format!("update-{}", tool.tool));
        self.start_named(name, Some(program.clone()), args.to_vec(), Place::Tab, window, cx);
    }

    fn draw_versions(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.look.contract < KNOWS_VERSIONS {
            return None;
        }
        let title = wrap(t(cx, "versions.title")).mt(u(22.)).font_weight(FontWeight::SEMIBOLD);
        let page = div().child(title).child(note(t(cx, "versions.about"), cx));
        let Some(tools) = &self.usage.versions else {
            return Some(page.child(note(t(cx, "versions.asking"), cx)));
        };
        let rows = tools.iter().map(|tool| {
            let version = tool.version.clone().map_or_else(|| t(cx, "versions.unknown"), SharedString::from);
            let of = tool.clone();
            let update = (!tool.update.is_empty()).then(|| {
                let words = t(cx, "versions.update");
                let press = button(SharedString::from(format!("update {}", tool.name)), words, Kind::Plain, cx);
                press.on_click(cx.listener(move |this, _, window, cx| {
                    if this.steady("usage") {
                        this.update_tool(&of, window, cx);
                    }
                }))
            });
            let row = div().debug_selector(|| format!("version {}", tool.name)).min_h(u(38.)).flex().items_center().gap(u(8.));
            let row = row.border_b_1().border_color(c(theme(cx).line));
            row.child(badge_alone(&format!("version {}", tool.tool), Some(&tool.name), cx))
                .child(cut(tool.name.clone()).flex_1())
                .child(small(cx).child(cut(version)))
                .children(update)
        });
        let rows: Vec<_> = rows.collect();
        Some(page.children(rows))
    }

    /// With every look at the service.
    pub fn look_at_usage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = matches!(self.overlay, Some(Overlay::Settings(Page::Usage)));
        if open && in_front(window) {
            self.look_at_tokens(window, cx);
        }
        let shown = self.settings.usage_bars || open;
        let here = self.agents_here();
        if !shown || !self.knows_usage() || self.usage.asking > 0 || !in_front(window) || here.is_empty() {
            return;
        }
        let asks = self.settings.usage_bars && self.settings.usage_asks;
        let new = !here.is_subset(&self.usage.asked_for);
        if asks && (new || now_ms() - self.usage.asked_ms >= AGAIN_AFTER) {
            self.ask_usage(UsageLook::Running, window, cx);
        } else if now_ms() - self.usage.known_ms >= KNOWN_AFTER {
            self.ask_usage(UsageLook::Known, window, cx);
        }
    }

    /// The page of the settings.
    pub fn draw_usage(&self, cx: &mut Context<Self>) -> Div {
        if !self.knows_usage() {
            return div().child(note(t(cx, "usage.old_service"), cx));
        }
        let usage = &self.usage;
        let cards: Vec<_> = usage.tools.iter().map(|tool| self.draw_card_of(tool, cx)).collect();
        let nothing = cards.is_empty().then(|| note(t(cx, if usage.asking > 0 { "usage.asking" } else { "usage.nobody" }), cx));
        let again = if usage.asking > 0 { "usage.asking" } else { "usage.refresh" };
        let again = button("refresh-usage", t(cx, again), Kind::Plain, cx).when(usage.asking > 0, |d| d.opacity(0.5));
        let again = again.on_click(cx.listener(|this, _, window, cx| {
            if this.usage.asking == 0 {
                this.load_usage(window, cx);
            }
        }));
        let s = &self.settings;
        let mut page = div()
            .child(note(t(cx, "usage.about"), cx))
            .children(nothing)
            .child(div().mt(u(6.)).flex().flex_wrap().gap(u(14.)).children(cards))
            .child(div().mt(u(14.)).mb(u(10.)).flex().child(again))
            .children(self.draw_tokens(cx))
            .child(self.usage_flag("usage-bars", "usage.bars", "usage.bars_hint", s.usage_bars, |s| &mut s.usage_bars, cx));
        if s.usage_bars {
            page = page.child(self.usage_flag(
                "usage-asks",
                "usage.asks",
                "usage.asks_hint",
                s.usage_asks,
                |s| &mut s.usage_asks,
                cx,
            ));
        }
        // A later service has them on the page of the agents (`adapter-20`, E-3).
        page.children((!self.knows_entries()).then(|| self.draw_versions(cx)).flatten())
    }

    /// As the others, but not by a press that was meant for what stood there a moment ago.
    fn usage_flag(
        &self,
        id: &'static str,
        label: &str,
        hint: &str,
        on: bool,
        flag: fn(&mut weavr_app_model::settings::Settings) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let switch = switch(id, on, t(cx, label), cx).on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("usage") {
                this.set(window, cx, |s| *flag(s) = !on);
            }
        }));
        setting(label, hint, switch, cx)
    }

    fn draw_card_of(&self, tool: &ToolUsage, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t_, now) = (theme(cx), now_ms());
        let name = div().flex().items_center().gap(u(8.));
        let name = name.child(match self.tool_of_account(&tool.tool) {
            Some(of) => self.badge_of_account(&tool.tool, of, &tool.name, cx),
            None => div().child(badge_alone(&format!("usage {}", tool.tool), Some(&tool.name), cx)),
        });
        let name = name.child(cut(tool.name.clone()).font_weight(FontWeight::SEMIBOLD));
        // The names of the reasons are the service's; a later one may know more of them.
        let trouble = tool.trouble.as_deref().map(|why| match why {
            "not_installed" => "usage.not_installed",
            "too_old" => "usage.too_old",
            "timed_out" => "usage.timed_out",
            "refused" => "usage.refused",
            "not_yet" => "usage.not_yet",
            _ => "usage.unreadable",
        });
        let trouble = if tool.says { trouble } else { Some("usage.silent") };
        let when = tool.read_at_ms.map(|at| match (now - at) / 60_000 {
            n @ 1..60 => tf(cx, "live.ago_minutes", &[("count", &n.to_string())]),
            _ => ago(at, now, cx),
        });
        let limits = tool.limits.iter().map(|limit| {
            let holds = counts(limit, now);
            let shown = UsageLimit { used_percent: if holds { limit.used_percent } else { 0 }, ..limit.clone() };
            let number = wrap(percent(&shown, cx)).flex_none().font_weight(FontWeight::SEMIBOLD);
            // Without room for both, when it is renewed goes below the name.
            let words = div().flex_1().min_w_0().flex().flex_wrap().items_center().justify_between().gap_x(u(10.));
            let words = words.child(wrap(named(limit, cx)).max_w_full());
            let words = words.children(renews(limit, now, cx).map(|r| small(cx).max_w_full().child(wrap(r))));
            let words = div().flex().items_center().gap(u(10.)).child(words);
            div()
                .mt(u(10.))
                .child(words.children(holds.then_some(number)))
                .child(rail(&shown, 7., if warns(limit) { t_.warning } else { t_.accent }, cx).mt(u(5.)))
        });
        div()
            .id(SharedString::from(format!("card {}", tool.tool)))
            .debug_selector(|| format!("card {}", tool.name))
            .role(Role::Group)
            .aria_label(SharedString::from(tool.name.clone()))
            .flex_1()
            .min_w(u(240.))
            .px(u(16.))
            .py(u(13.))
            .rounded(u(6.))
            .border_1()
            .border_color(c(t_.line))
            .bg(c(t_.base))
            .child(name)
            .children(when.map(|when| small(cx).mt(u(3.)).child(wrap(when))))
            .children(trouble.map(|why| small(cx).mt(u(3.)).child(wrap(t(cx, why)))))
            .children(limits)
    }
}
