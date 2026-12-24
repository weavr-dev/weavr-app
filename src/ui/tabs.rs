//! The tabs in the title bar: all of one width, the one in front joined to what is below it.
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Role, Stateful,
    Window, div, prelude::*, px, relative,
};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::panes;
use weavr_app_model::places::{goes_by, tab_width, time_to_go_by};
use weavr_app_model::watch::Mark;
use weavr_types::Tab;

use super::closing::Spot;
use super::moving::Thing;
use super::overlay::MenuItem;
use super::parts::{cut, icon_button, sign, tip};
use super::shell::Shell;
use super::style::{c, t, theme, u};

/// Between two tabs.
const BETWEEN: f32 = 3.;
const BESIDE_TITLE: f32 = 12.;
/// The sign of what works in a tab, with the gap after it.
const SIGN: f32 = 19.;
/// What the button that closes a tab covers of its title.
const COVERED: f32 = 13.;

impl Shell {
    /// Many tabs are scrolled, with the one in front in sight.
    pub fn draw_tabs(&self, room: f32, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let layout = &self.open.as_ref()?.layout;
        if self.tab_in_sight.replace(Some(layout.active_tab)) != Some(layout.active_tab) {
            self.tabs.scroll_to_item(layout.active_tab);
        }
        let width = tab_width(room, layout.tabs.len());
        let tabs: Vec<_> = layout
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| self.draw_tab(i, tab, i == layout.active_tab, width, window, cx))
            .collect();
        let strip = div().id("tabs").role(Role::TabList).flex_none().h_full().max_w(u(room)).flex();
        Some(strip.overflow_x_scroll().track_scroll(&self.tabs).children(tabs))
    }

    fn draw_tab(&self, i: usize, tab: &Tab, active: bool, width: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        // The most pressing of the tab's panes.
        let mark = panes::terminals_in(tab).iter().filter_map(|id| self.terminal(id)?.mark).max();
        let name = panes::shown_name(tab, |id| self.shown_name(id));
        let said = match mark {
            Some(mark) => format!("{name}, {}", t(cx, mark.text())),
            None => name.clone(),
        };
        // The tab itself, wherever it is when it is clicked.
        let number = panes::panes(tab).first().map_or(i, |(pane, _)| pane.0 as usize);
        let Some(spot) = self.spot_of_tab(i) else { return div().id(("tab", number)) };
        let pointed = self.tab_under == Some(number);
        let (to_show, to_ask, to_take, taken_name) = (spot.clone(), spot.clone(), Thing::Tab(spot.clone()), name.clone());
        let weight = if active { FontWeight::BOLD } else { FontWeight::NORMAL };

        // How much of the title has no room, in pixels, with the button over its end.
        let scale = Self::scale(window);
        let has = width - BETWEEN - 2. * BESIDE_TITLE - 2. - if mark.is_some() { SIGN } else { 0. };
        let over = (Self::text_width(&name, weight, window) - has) * scale;
        let still = cx.reduce_motion();
        let title: AnyElement = if pointed && !still && over > 0. {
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
        // has to answer. The sign before the title tells the two apart without colours.
        let ribbon = match mark {
            Some(Mark::Waiting) => Some(("waits", t_.warning, t_.warning)),
            Some(mark) if mark.works() => Some(("works", t_.accent, t_.working)),
            _ => None,
        };
        let ribbon = ribbon.map(|(what, first, second)| {
            div()
                .debug_selector(|| format!("ribbon {i} {what}"))
                .absolute()
                .left(u(6.))
                .right(u(6.))
                .top_0()
                .h(u(3.))
                .flex()
                .child(div().w(relative(0.58)).h_full().bg(c(first)))
                .child(div().flex_1().h_full().bg(c(second)))
        });
        let face = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(u(BESIDE_TITLE))
            .flex()
            .items_center()
            .gap(u(7.))
            .bg(c(back))
            .border_1()
            .border_b_0()
            .border_color(c(if active { t_.border } else { t_.line }))
            .rounded_t(u(7.))
            .children(mark.map(|mark| sign(Some(mark), 12., cx)))
            .child(div().flex_1().min_w_0().flex().overflow_hidden().debug_selector(|| format!("tab {i}")).child(title))
            .children(ribbon)
            // A screen reader finds it in every tab, and can press it: what is hidden cannot be pressed.
            .when(pointed || window.is_a11y_active(), |d| {
                d.child(self.draw_tab_close(i, number, spot, back, cx).when(!pointed, |d| d.opacity(0.)))
            });
        div()
            .id(("tab", number))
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
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(index) = this.tab_at(&to_show) {
                    this.go_to_tab(index, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, _| this.take(to_take.clone(), taken_name.clone(), ev.position)),
            )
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
        let commands = [Command::RenameTab].into_iter().chain(moves.map(Command::MoveTab)).chain([Command::CloseTab]);
        commands.map(|command| MenuItem::ForTab(command, spot.clone())).collect()
    }
}
