//! The tabs in the title bar: all of one width, the one in front joined to what is below it.
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Role, SharedString,
    Stateful, Svg, TimedTransformation, Transformation, Window, div, linear_color_stop, linear_gradient, point, prelude::*, px,
    relative, svg,
};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::panes;
use weavr_app_model::pinned;
use weavr_app_model::places::{BETWEEN, BEYOND, LEAST_BETWEEN, Piece, Ribbon, TabRow, goes_by, ribbon, time_to_go_by};
use weavr_app_model::watch::Mark;
use weavr_types::{Layout, Panes, Tab};

use super::agents::badge;
use super::closing::Spot;
use super::eye::{state_of, still as still_eye};
use super::moving::Thing;
use super::overlay::{About, MenuItem};
use super::parts::{cut, icon, icon_button, sign, small, tip};
use super::shell::Shell;
use super::stops::stop;
use super::style::{c, t, tf, theme, u};

const BESIDE_TITLE: f32 = 12.;
/// In a tab with hardly any room its name needs it more.
const BESIDE_SHORT: f32 = 8.;
/// The icon of the program in a tab, with the gap after it.
const ICON: f32 = 25.;
/// The sign of a shared terminal in it.
const EYE: f32 = 13.;
/// The gap after either.
const AFTER: f32 = 7.;
/// What the button that closes a tab covers of its title.
const COVERED: f32 = 13.;
/// Beside the button for hidden tabs the row fades out over this length.
const FADE: f32 = 16.;
/// A tab is this round at its top.
const ROUND: f32 = 7.;
/// The ribbon at the top of a tab: its height, and the gap between its pieces.
const RIBBON: f32 = 3.;
const APART: f32 = 4.;
/// Its pieces take so long until they are where they were, and move so many times a second.
const PASSES: Duration = Duration::from_millis(3600);
const STEPS: f32 = 30.;

impl Shell {
    /// Many tabs are scrolled, with the one in front in sight.
    pub fn draw_tabs(&self, room: f32, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let layout = &self.open.as_ref()?.layout;
        let mut row = self.tab_row(room, layout, window);
        let sought = self.tab_beside_gap().unwrap_or(layout.active_tab);
        if self.tab_in_sight.replace(Some(sought)) != Some(sought) {
            row.at = row.with_in_sight(sought);
            self.scroll_tabs(row.at, window);
        }
        let front = self.tab_in_view().unwrap_or(layout.active_tab);
        let tabs: Vec<_> = layout
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| self.draw_tab(i, tab, i == front, row.width_of(i), window, cx))
            .collect();
        let strip = div().id("tabs").role(Role::TabList).h_full().max_w(u(room)).flex();
        let strip = strip.overflow_x_scroll().track_scroll(&self.tabs).children(tabs);
        let ends = [Side::Left, Side::Right].map(|side| self.draw_hidden_tabs(side, row, cx));
        Some(div().relative().flex_none().h_full().child(strip).children(ends.into_iter().flatten()))
    }

    /// As it is drawn next. Of what is scrolled only the offset is known before.
    fn tab_row(&self, room: f32, layout: &Layout, window: &Window) -> TabRow {
        let (scale, at) = (Self::scale(window), -f32::from(self.tabs.offset().x));
        TabRow::new(room, pinned::count(layout), layout.tabs.len(), at / scale, scale * window.scale_factor())
    }

    fn scroll_tabs(&self, at: f32, window: &Window) {
        self.tabs.set_offset(point(px(-at * Self::scale(window)), px(0.)));
    }

    /// At an end of the row, over it: how many tabs are hidden there, and whether one of them waits.
    fn draw_hidden_tabs(&self, side: Side, row: TabRow, cx: &mut Context<Self>) -> Option<Div> {
        let t_ = theme(cx);
        let (left, right) = row.hidden();
        let is_left = side == Side::Left;
        let n = if is_left { left } else { right };
        if n == 0 || !row.has_buttons() {
            return None;
        }
        let tabs = &self.open.as_ref()?.layout.tabs;
        let beyond = if is_left { &tabs[..n] } else { &tabs[tabs.len() - n..] };
        let waits = beyond.iter().any(|tab| self.tab_mark(tab) == Some(Mark::Waiting));
        let (name, words) = if is_left { ("left", "tab.hidden_left") } else { ("right", "tab.hidden_right") };
        let words = tf(cx, words, &[("n", &n.to_string())]);
        let words = if waits { format!("{words}, {}", t(cx, Mark::Waiting.text())).into() } else { words };
        let arrow = icon(if is_left { "back" } else { "right" }, 12., c(t_.muted));
        let number = small(cx).child(n.to_string()).when(waits, |d| d.text_color(c(t_.warning)).font_weight(FontWeight::BOLD));
        let says = div()
            .flex()
            .items_center()
            .map(|d| if is_left { d.child(arrow).child(number) } else { d.child(number).child(arrow) });
        let id = SharedString::from(format!("hidden tabs {name}"));
        let button = div()
            .id(id.clone())
            .debug_selector(|| format!("hidden {name} {n}"))
            .role(Role::Button)
            .aria_label(words.clone())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .hover(|d| d.bg(c(t_.select)))
            .cursor_pointer()
            .tooltip(tip(words))
            .children(waits.then(|| div().debug_selector(|| format!("waits {name}")).child(sign(Some(Mark::Waiting), 12., cx))))
            .child(says)
            .on_click(cx.listener(move |this, _, window, cx| {
                // Where the button goes away a tab comes: this was no first click on it.
                this.clicked = None;
                this.scroll_tabs(row.turned(side), window);
                cx.notify();
            }));
        let place =
            div().absolute().top_0().bottom_0().w(u(BEYOND)).occlude().bg(c(t_.base)).border_b_1().border_color(c(t_.border));
        let (first, last) = (linear_color_stop(c(t_.base), 0.), linear_color_stop(c(t_.base).opacity(0.), 1.));
        let fade =
            div().absolute().top_0().bottom_0().w(u(FADE)).bg(linear_gradient(if is_left { 90. } else { 270. }, first, last));
        let place = if is_left { place.left_0() } else { place.right_0() };
        let fade = if is_left { fade.left(u(BEYOND)) } else { fade.right(u(BEYOND)) };
        Some(place.child(fade).child(stop(button, id.into(), cx)))
    }

    /// The most pressing of the tab's panes.
    fn tab_mark(&self, tab: &Tab) -> Option<Mark> {
        panes::terminals_in(tab).iter().filter_map(|id| self.terminal(id)?.mark).max()
    }

    fn draw_tab(&self, i: usize, tab: &Tab, active: bool, width: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let mark = self.tab_mark(tab);
        let name = panes::shown_name(tab, |id| self.shown_name(id));
        let mut said = match mark {
            Some(mark) => format!("{name}, {}", t(cx, mark.text())),
            None => name.clone(),
        };
        // Always on the screen while teammates may reach something in it.
        let eye = self.eye_of_tab(tab);
        if let Some(eye) = &eye {
            said = format!("{said}, {}", self.eye_words(eye, cx));
        }
        // The tab itself, wherever it is when it is clicked.
        let number = panes::panes(tab).first().map_or(i, |(pane, _)| pane.0 as usize);
        let Some(spot) = self.spot_of_tab(i) else { return div().id(("tab", number)) };
        let pointed = self.tab_under == Some(number);
        let (to_show, to_ask, to_take, taken_name) = (spot.clone(), spot.clone(), Thing::Tab(spot.clone()), name.clone());
        let (clicked, to_close) = (to_take.clone(), spot.clone());
        let weight = if active { FontWeight::BOLD } else { FontWeight::NORMAL };

        // How much of the title has no room, in pixels, with the button over its end.
        let scale = Self::scale(window);
        let beside = if width < LEAST_BETWEEN { BESIDE_SHORT } else { BESIDE_TITLE };
        let has = width - BETWEEN - 2. * beside - 2. - ICON - if eye.is_some() { EYE + AFTER } else { 0. };
        let over = (Self::text_width(&name, weight, window) - has) * scale;
        let still = cx.reduce_motion();
        let field = self.draw_in_place(|about| matches!(about, About::RenameTab(spot) if self.tab_at(spot) == Some(i)), cx);
        let renames = field.is_some();
        let title: AnyElement = if let Some(field) = field {
            field.into_any_element()
        } else if pointed && !still && over > 0. {
            let over = over + COVERED * scale;
            let time = Duration::from_secs_f32(time_to_go_by(over / scale));
            div()
                .debug_selector(|| format!("goes by {i}"))
                .flex_none()
                .whitespace_nowrap()
                .child(name.clone())
                .with_animation(("goes-by", number), Animation::new(time).repeat(), move |title, at| {
                    title.ml(px(-over * goes_by(at)))
                })
                .into_any_element()
        } else {
            cut(name.clone()).flex_1().into_any_element()
        };

        let back = if active { t_.screen } else { t_.tab };
        // In the colours of the logo while something works in it, in one that warns when somebody
        // has to answer. Without colours: in two parts, and in one.
        let ribbon = match mark {
            Some(Mark::Waiting) => Some(("waits", t_.warning, t_.warning, 0.)),
            Some(mark) if mark.works() => Some(("works", t_.accent, t_.working, APART)),
            _ => None,
        };
        let ribbon = ribbon.map(|(what, first, second, apart)| {
            let place = div().debug_selector(|| format!("ribbon {i} {what}")).absolute().top_0().h(u(RIBBON));
            let place = place.left_0().right_0();
            if what == "works" && !still {
                let moves = div().debug_selector(|| format!("ribbon {i} moves")).size_full().overflow_hidden();
                // Without the edges of the tab.
                let wide = (width - BETWEEN) * scale - 2.;
                return place.child(moves.children(moving_ribbon(wide, [first, second], window)));
            }
            place
                .flex()
                .gap(u(apart))
                .child(div().w(relative(0.58)).h_full().bg(c(first)))
                .child(div().flex_1().h_full().bg(c(second)))
        });
        let corners = ribbon.is_some().then(|| {
            let (left, right) = (corner(Side::Left, window, cx), corner(Side::Right, window, cx));
            let place = |name: &str| div().debug_selector(|| format!("corner {i} {name}")).absolute().top(px(-1.));
            [place("left").left(px(-1.)).child(left), place("right").right(px(-1.)).child(right)]
        });
        // As in the list on the left: of several panes the one with the focus.
        let terminal = panes::focused(tab).unwrap_or_default();
        let agent = self.terminal(terminal).and_then(|terminal| terminal.agent.as_deref());
        let program = div().flex_none().debug_selector(|| format!("icon {i} {}", agent.unwrap_or("terminal")));
        let face = div()
            .debug_selector(|| format!("face {i}"))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(u(beside))
            .flex()
            .items_center()
            .gap(u(AFTER))
            .bg(c(back))
            .border_1()
            .border_b_0()
            .border_color(c(if active { t_.border } else { t_.line }))
            .rounded_t(u(ROUND))
            .child(program.child(badge(terminal, agent, cx)))
            .children(eye.map(|eye| {
                let place = div().flex_none().debug_selector(|| format!("tab eye {i} {}", state_of(&eye)));
                place.child(still_eye(&eye, EYE, cx))
            }))
            .child(div().flex_1().min_w_0().flex().overflow_hidden().debug_selector(|| format!("tab {i}")).child(title))
            .children(ribbon)
            .children(corners.into_iter().flatten())
            // A screen reader finds it in every tab, and can press it: what is hidden cannot be pressed.
            .when((pointed || window.is_a11y_active()) && !renames, |d| {
                d.child(self.draw_tab_close(i, number, spot, back, cx).when(!pointed, |d| d.opacity(0.)))
            });
        div()
            .id(("tab", number))
            .debug_selector(|| format!("whole tab {i}"))
            .role(Role::Tab)
            .aria_selected(active)
            .aria_label(said)
            .flex_none()
            .w(u(width))
            .h_full()
            .pt(u(7.))
            .pr(u(BETWEEN))
            .flex()
            // The line below the title bar goes on under those that are not in front.
            .when(!active, |d| d.pb(px(1.)))
            .cursor_pointer()
            .text_color(c(if active || pointed { t_.text } else { t_.muted }))
            .font_weight(weight)
            .when(self.is_carried(&to_take), |d| d.opacity(0.4))
            .when(still && over > 0., |d| d.tooltip(tip(name)))
            .child(face)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.tab_under = Some(number);
                } else if this.tab_under == Some(number) {
                    this.tab_under = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if this.is_second_click(&clicked, ev) {
                    this.rename_tab_here(to_show.clone(), window, cx);
                } else if let Some(index) = this.tab_at(&to_show) {
                    this.go_to_tab(index, window, cx);
                }
            }))
            // As in a browser, also one that is not in front.
            .on_aux_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.is_middle_click() {
                    this.close_tab_of(to_close.clone(), window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev, _, _| this.press_name(&to_take, &taken_name, true, ev)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let Some(index) = this.tab_at(&to_ask) else { return };
                    this.go_to_tab(index, window, cx);
                    let items = this.tab_menu(index, &to_ask);
                    this.open_menu(items, ev.position, window, cx);
                }),
            )
    }

    /// Lies over the end of the title, which stays where it is.
    fn draw_tab_close(&self, i: usize, number: usize, spot: Spot, back: u32, cx: &mut Context<Self>) -> Div {
        let close = icon_button(("close-tab", number), "close", t(cx, "cmd.close_tab"), cx)
            .size(u(18.))
            .debug_selector(|| format!("close tab {i}"))
            // Held here, it is not the tab that is taken.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                cx.stop_propagation();
                // The second click of two is on the tab that came to this place.
                if ev.click_count() != 2 {
                    this.close_tab_of(spot.clone(), window, cx);
                }
            }));
        let over = div().absolute().right(u(3.)).top(u(4.)).bottom(u(1.)).pl(u(3.)).flex().items_center();
        over.bg(c(back)).child(close)
    }

    fn tab_menu(&self, index: usize, spot: &Spot) -> Vec<MenuItem> {
        let moves = [Side::Left, Side::Right].into_iter().filter(|side| self.beside_tab(index, *side).is_some());
        let carry = spot.pane().filter(|pane| self.can_carry(Panes::Tab(*pane))).map(|_| Command::CarryTab);
        let commands = [Command::RenameTab].into_iter().chain(carry).chain(moves.map(Command::MoveTab));
        let commands = commands.chain([Command::ToBackground, Command::CloseTab]);
        let mut items: Vec<_> = commands.map(|command| MenuItem::ForTab(command, spot.clone())).collect();
        let terminals = self.open.as_ref().and_then(|open| open.layout.tabs.get(index)).map(panes::terminals_in);
        items.splice(1..1, self.sharing_rows(&terminals.unwrap_or_default()));
        items
    }
}

/// What a round corner of a tab leaves free, in the colour behind the tabs: it lies over the end of
/// the ribbon, for the toolkit cuts off along straight lines only. The line around the tab is drawn
/// after what is in it, so it covers the edge.
fn corner(side: Side, window: &Window, cx: &gpui::App) -> Svg {
    let dots = window.scale_factor();
    let round = ROUND * Shell::scale(window) * dots;
    // Up to the middle of that line.
    let (long, half) = (round.ceil(), dots.round() / 2.);
    let arc = round - half;
    let turn = if side == Side::Left { String::new() } else { format!("translate({long} 0) scale(-1 1)") };
    let free = format!("M0 0H{round}V{half}A{arc} {arc} 0 0 0 {half} {round}V{long}H0z");
    let picture = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{long}" height="{long}"><path transform="{turn}" d="{free}"/></svg>"#
    );
    svg().data(picture.as_bytes()).size(px(long / dots)).text_color(c(theme(cx).base))
}

/// The pieces of a ribbon `wide` pixels wide on their way to the right, one picture for each colour.
/// Each piece is in it twice: while one leaves at the right, the other comes in at the left. Not an
/// [`Animation`], for that draws the whole window again at every step, the terminals too: the
/// window only moves these pictures in what it has drawn. They follow one clock, so nothing begins
/// again when something else changes.
fn moving_ribbon(wide: f32, colours: [u32; 2], window: &Window) -> [Svg; 2] {
    let (scale, dots) = (Shell::scale(window), window.scale_factor());
    let Ribbon { pieces, period } = ribbon((wide * dots).round(), (APART * scale * dots).round());
    // The place cuts off what is too high.
    let (long, high) = (2. * period, (RIBBON * scale * dots).ceil());
    let at = |x: f32| Transformation::translate(point(px(x / dots), px(0.)));
    let way = TimedTransformation::new(PASSES).from(at(-period)).to(at(0.)).with_max_fps(STEPS);
    std::array::from_fn(|i| {
        let Piece { from, width } = pieces[i];
        let both = [from, from + period].map(|from| format!("M{from} 0h{width}v{high}h-{width}z")).concat();
        let picture =
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{long}" height="{high}"><path d="{both}"/></svg>"#);
        let picture = svg().data(picture.as_bytes()).absolute().left_0().top_0().w(px(long / dots)).h(px(high / dots));
        picture.text_color(c(colours[i])).with_timed_transformation(way)
    })
}
