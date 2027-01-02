//! The bar at the left edge of the window (`arrange-9`): quick ways to everything that is not a
//! terminal. It is always there; no agent and no panel of a mod stands in it.
use gpui::{Context, Div, FontWeight, Role, SharedString, Stateful, Window, WindowControlArea, deferred, div, prelude::*};
use weavr_app_model::asked::{Asked, State};
use weavr_app_model::design::Room;
use weavr_app_model::keymap::Command;
use weavr_app_model::mac::MAC;
use weavr_app_model::places::{SHORTCUT, SHORTCUTS, shortcuts_shown};
use weavr_app_model::{sealed, tree, used};
use weavr_client::{LinkState, ToolUsage};
use weavr_types::UsageLimit;

use super::mac;
use super::overlay::{Overlay, Page};
use super::parts::{cut, icon, line, logo, small, tip, wrap};
use super::peek::Peeked;
use super::rings::rings;
use super::sealed_view::asks_sign;
use super::shell::{Shell, TITLE_HEIGHT, now_ms};
use super::stops::stop;
use super::style::{c, t, tf, theme, u};
use super::usage_view::{named, percent, rail, renews, warns};

/// The state in the corner of a sign.
pub const CORNER: f32 = 11.;
/// Beside what is in the bar.
const SIDE: f32 = 3.;
/// The sign of what is used, and the room that it has.
const RINGS: f32 = 30.;
const RINGS_ROOM: f32 = 42.;
/// Around the lower group, with the line above it.
const AROUND: f32 = 13.;
/// The card beside it.
const CARD: f32 = 270.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    Find,
    Workspaces,
    Page(Page),
}

/// From above; the first two are always there.
const UPPER: [(&str, &str, &str, To); 6] = [
    ("find", "find", "palette.hint", To::Find),
    ("workspaces", "folder", "shortcut.workspaces", To::Workspaces),
    ("artifacts", "artifact", "settings.artifacts", To::Page(Page::Artifacts)),
    ("mods", "mods", "shortcut.mods", To::Page(Page::Mods)),
    ("agents", "agents", "settings.agents", To::Page(Page::Agents)),
    ("jobs", "clock", "settings.jobs", To::Page(Page::Jobs)),
];
const ALWAYS: usize = 2;

/// One ring: whose, its fullest limit and its colour.
type Ring<'a> = (&'a ToolUsage, &'a UsageLimit, u32);

impl Shell {
    /// Where the button for the list of terminals is.
    pub fn workspaces_button() -> Room {
        let place = UPPER.iter().position(|(.., to)| *to == To::Workspaces).unwrap_or_default();
        Room { x: 0., y: TITLE_HEIGHT + place as f32 * SHORTCUT, width: SHORTCUTS, height: SHORTCUT }
    }

    fn is_connected(&self) -> bool {
        !matches!(self.look.link, None | Some(LinkState::Local))
    }

    pub fn draw_shortcuts(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let rings = self.rings(cx);
        let lower = SHORTCUT * if self.is_connected() { 3. } else { 2. };
        let lower = AROUND + lower + if rings.is_empty() { 0. } else { RINGS_ROOM };
        let room = Self::height(window) - TITLE_HEIGHT - lower;
        let many = shortcuts_shown(UPPER.len(), ALWAYS, room);
        let upper: Vec<_> =
            UPPER[..many].iter().map(|(id, sign, name, to)| self.draw_way(id, sign, name, *to, window, cx)).collect();

        let top = mac::moves_window(div()).h(u(TITLE_HEIGHT)).flex_none().flex().items_center().justify_center();
        let top = top.window_control_area(WindowControlArea::Drag);
        // On a Mac the window's own buttons are there.
        let top = top.when(!MAC || window.is_fullscreen(), |d| d.child(logo(24., cx)));
        let used = self.draw_rings(&rings, cx);
        let card = self.usage.pointed.then(|| self.draw_card_of_rings(&rings, window, cx)).flatten();
        div()
            .id("shortcuts")
            .debug_selector(|| "shortcuts".into())
            .role(Role::Group)
            .aria_label(t(cx, "shortcut.bar"))
            .absolute()
            .left_0()
            .top_0()
            .w(u(SHORTCUTS))
            .h_full()
            .flex()
            .flex_col()
            .bg(c(t_.base))
            .border_r_1()
            .border_color(c(t_.line))
            .child(top)
            .child(div().flex_1().min_h_0().px(u(SIDE)).children(upper))
            .child(line(cx))
            .child(div().flex_none().py(u(6.)).px(u(SIDE)).children(used).child(self.draw_lower(cx)))
            .children(card)
    }

    fn draw_way(
        &self,
        id: &'static str,
        sign: &'static str,
        name: &str,
        to: To,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_open = match to {
            To::Find => false,
            To::Workspaces => self.column_beside(window) || self.column_covers(window),
            To::Page(page) => matches!(self.over_the_terminals(), Some(Overlay::Settings(now)) if *now == page),
        };
        // That somebody waits is said also while the list is closed (R-5).
        let waiting = if to == To::Workspaces { tree::counts(&self.terminals).waiting } else { 0 };
        let name = t(cx, name);
        let said = match waiting {
            0 => name,
            n => format!("{name}, {}", tf(cx, "tree.waiting", &[("n", &n.to_string())])).into(),
        };
        let t_ = theme(cx);
        let way = self.shortcut(id, sign, said, 0, false, cx);
        let way = way.when(is_open, |d| d.bg(c(t_.select)).aria_selected(true));
        let number = (waiting > 0).then(|| {
            let number = div().debug_selector(|| format!("waiting {waiting}")).absolute().top(u(3.)).right(u(3.)).px(u(3.));
            let number = number.rounded(u(6.)).bg(c(t_.warning)).text_color(c(t_.on_fill)).text_size(u(10.));
            number.line_height(u(13.)).font_weight(FontWeight::SEMIBOLD).child(waiting.to_string())
        });
        // The list has its menu there, also while it is closed.
        let way = if to == To::Workspaces { self.opens_part_menu(way, &Peeked::Column, cx) } else { way };
        way.children(number).on_click(cx.listener(move |this, _, window, cx| match to {
            To::Find => this.run(Command::Commands, window, cx),
            To::Workspaces => this.run(Command::ToggleColumn, window, cx),
            To::Page(page) => this.open_settings_page(page, window, cx),
        }))
    }

    /// One button. `asks`: something behind it needs its person, which takes no room from the others.
    fn shortcut(
        &self,
        id: &'static str,
        sign: &'static str,
        said: SharedString,
        count: usize,
        asks: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let corner = || asks_sign("the team", CORNER, cx).absolute().top(u(-4.)).right(u(-4.)).rounded(u(3.)).bg(c(t_.base));
        let picture = div().debug_selector(|| format!("foot picture {id}")).relative().flex_none();
        let picture = picture.child(icon(sign, 16., c(t_.muted))).children(asks.then(corner));
        let button = div()
            .id(id)
            .debug_selector(|| format!("foot {id}"))
            .role(Role::Button)
            .aria_label(said.clone())
            .tooltip(tip(said))
            .relative()
            .flex_none()
            .h(u(SHORTCUT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(picture)
            .when(count > 0, |d| {
                // In the corner that the sign of what asks leaves free.
                let number = div().debug_selector(|| format!("foot count {id}")).absolute().bottom(u(2.)).right(u(2.));
                let number = number.px(u(2.)).rounded(u(5.)).bg(c(t_.base)).text_size(u(10.)).line_height(u(12.));
                d.child(number.child(if count > 99 { "99+".to_owned() } else { count.to_string() }))
            });
        stop(button, id.into(), cx)
    }

    /// Questions, the team and the settings.
    fn draw_lower(&self, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let waiting = self.questions.iter().filter(|q| q.needs_owner()).count();
        let team = match &self.look.link {
            None | Some(LinkState::Local) => "team.connect",
            Some(LinkState::Connected { .. }) => "team.online",
            Some(LinkState::Connecting) => "team.connecting",
            Some(LinkState::Disconnected { .. }) => "team.offline",
            Some(LinkState::Removed | LinkState::CredentialMissing) => "team.login_again",
        };
        let fine = matches!(self.look.link, Some(LinkState::Connected { .. } | LinkState::Connecting));
        let trouble = self.is_connected() && !fine;
        let questions = self.is_connected().then(|| {
            // A no is not an answer to read.
            let answered = |a: &&Asked| matches!(a.state, State::Answered { .. }) && self.unread.contains(&a.id);
            let answers = self.asked.iter().filter(answered).count();
            let (q, n) = (waiting.to_string(), answers.to_string());
            let label = match (waiting, answers) {
                (0, 0) if self.unread.is_empty() => t(cx, "questions.title"),
                (0, 0) => tf(cx, "asked.ended", &[("n", &self.unread.len().to_string())]),
                (0, _) => tf(cx, "asked.unread", &[("n", &n)]),
                (_, 0) => tf(cx, "questions.count", &[("n", &q)]),
                _ => tf(cx, "asked.both", &[("q", &q), ("n", &n)]),
            };
            self.shortcut("questions", "question", label, waiting + answers, false, cx)
                .when(waiting == 0 && answers > 0, |d| d.text_color(c(t_.accent)).font_weight(FontWeight::SEMIBOLD))
                .when(waiting > 0, |d| d.text_color(c(t_.warning)).font_weight(FontWeight::SEMIBOLD))
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::Questions, window, cx)))
        });
        // Something in the messages needs its person: whoever never opens them can notice it here.
        let asks = sealed::asks(&self.talks.lines);
        let label = self.team_label(t(cx, team), cx);
        let label = if asks { format!("{label}, {}", t(cx, "sealed.asks")).into() } else { label };
        let unread = self.unread_messages();
        let team = self
            .shortcut("team", "people", label, unread, asks, cx)
            .when(unread > 0, |d| d.text_color(c(t_.accent)).font_weight(FontWeight::SEMIBOLD))
            .when(trouble, |d| d.text_color(c(t_.warning)))
            .on_click(cx.listener(|this, _, window, cx| this.open_team(None, window, cx)));
        let settings = self.shortcut("settings", "settings", t(cx, "cmd.settings"), 0, false, cx);
        let settings = settings.on_click(cx.listener(|this, _, window, cx| this.run(Command::Settings, window, cx)));
        div().children(questions).child(team).child(settings)
    }

    // ---- what is used ----

    /// R-8. None where its person turned it off.
    fn rings(&self, cx: &gpui::App) -> Vec<Ring<'_>> {
        if !self.settings.usage_bars {
            return Vec::new();
        }
        let here = self.agents_here();
        let t_ = theme(cx);
        // Three that are told apart beside each other, and none that says a warning.
        let colours = [t_.accent, t_.ansi[5], t_.ansi[4]];
        let shown = used::shown(&self.usage.tools, |tool| here.contains(&tool.tool), now_ms());
        shown.into_iter().zip(colours).map(|((tool, limit), colour)| (tool, limit, colour)).collect()
    }

    fn words_of_ring((tool, limit, _): &Ring<'_>, cx: &gpui::App) -> String {
        let when = renews(limit, now_ms(), cx).unwrap_or_default();
        let (limit, used) = (named(limit, cx), percent(limit, cx));
        let words = [("name", &*tool.name), ("limit", &*limit), ("percent", &*used), ("renews", &*when)];
        tf(cx, "usage.bar", &words).trim_end_matches([',', ' ']).to_owned()
    }

    fn draw_rings(&self, all: &[Ring<'_>], cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if all.is_empty() {
            return None;
        }
        let t_ = theme(cx);
        let parts: Vec<_> = all.iter().map(|(_, limit, colour)| (limit.used_percent, *colour)).collect();
        let said = all.iter().map(|ring| Self::words_of_ring(ring, cx)).collect::<Vec<_>>().join("; ");
        let full = all.iter().any(|(_, limit, _)| warns(limit));
        let state = all.iter().map(|(tool, limit, _)| format!(" {} {}", tool.name, limit.used_percent)).collect::<String>();
        let dot = full.then(|| {
            let dot = div().absolute().top(u(2.)).right(u(1.)).size(u(9.)).rounded(u(5.)).bg(c(t_.warning));
            dot.border_1().border_color(c(t_.base))
        });
        let sign = div()
            .id("rings")
            .debug_selector(|| format!("rings{state}{}", if full { " warns" } else { "" }))
            .role(Role::Button)
            .aria_label(SharedString::from(said))
            .relative()
            .h(u(RINGS_ROOM))
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(rings(RINGS, &parts, cx))
            .children(dot);
        let sign = sign.on_hover(cx.listener(|this, over: &bool, _, cx| {
            this.usage.pointed = *over;
            cx.notify();
        }));
        Some(stop(sign, "rings".into(), cx).on_click(cx.listener(|this, _, window, cx| {
            this.usage.pointed = false;
            this.open_settings_page(Page::Usage, window, cx);
        })))
    }

    /// R-9: each ring in words, from the outer one to the inner one.
    fn draw_card_of_rings(&self, all: &[Ring<'_>], window: &Window, cx: &gpui::App) -> Option<gpui::Deferred> {
        if all.is_empty() {
            return None;
        }
        let (t_, now) = (theme(cx), now_ms());
        let rows = all.iter().map(|(tool, _, colour)| {
            let dot = div().size(u(10.)).flex_none().rounded(u(5.)).bg(c(*colour));
            let name = div().flex().items_center().gap(u(8.)).child(dot);
            let name = name.child(cut(tool.name.clone()).flex_1().font_weight(FontWeight::SEMIBOLD));
            let limits = tool.limits.iter().filter(|limit| used::counts(limit, now)).map(|limit| {
                let number = wrap(percent(limit, cx)).flex_none().font_weight(FontWeight::SEMIBOLD);
                let number = number.when(warns(limit), |d| d.text_color(c(t_.warning)));
                let words = div().flex().items_center().gap(u(8.)).child(small(cx).flex_1().child(wrap(named(limit, cx))));
                let words = words.child(number);
                let when = renews(limit, now, cx).map(|when| small(cx).text_size(u(11.)).child(wrap(when)));
                div().mt(u(5.)).pl(u(18.)).child(words).child(rail(limit, 4., *colour, cx).mt(u(3.))).children(when)
            });
            div().debug_selector(|| format!("ring of {}", tool.name)).child(name).children(limits)
        });
        let rows: Vec<_> = rows.collect();
        let card = div()
            .debug_selector(|| "card of rings".into())
            .absolute()
            .left(u(SHORTCUTS + 6.))
            .bottom(u(8.))
            .w(u(CARD.min(Self::width(window) - SHORTCUTS - 14.)))
            .p(u(14.))
            .flex()
            .flex_col()
            .gap(u(12.))
            .bg(c(t_.raised))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(8.))
            .shadow_lg()
            .child(wrap(t(cx, "shortcut.used")).font_weight(FontWeight::SEMIBOLD))
            .children(rows)
            .child(small(cx).child(wrap(t(cx, "shortcut.used_hint"))));
        Some(deferred(card).with_priority(2))
    }
}
