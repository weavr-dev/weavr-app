//! The panels of mods: where they stand, and their parts drawn with those of the app. A mod says
//! what is there and never draws itself.
use std::cell::Cell;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, SharedString, Stateful, Window, deferred, div,
    prelude::*, px,
};
use serde_json::Value;
use weavr_app_model::design::{Room, dock, strips};
use weavr_app_model::mods::Side;
use weavr_app_model::parts::{Align, Colour, Group, Part, Spread, Text};
use weavr_app_model::places::LEAST_BESIDE;
use weavr_app_model::theme::Theme;
use weavr_app_model::watch::Mark;
use weavr_app_mods::Why;

use super::mods::Mod;
use super::mods_list::sign_of;
use super::mods_pictures::{draw_bars, draw_ring};
use super::moving::Grip;
use super::overlay::Page;
use super::parts::{Kind, button, cut, icon, icon_button, line, sign, small, tip, wrap};
use super::peek::Peeked;
use super::settings_view::switch;
use super::shell::{Shell, TITLE_HEIGHT};
use super::style::{Style, c, known_icon, mono_font, t, theme, u};

const HEADER: f32 = 32.;
/// The place of the letters of a small panel, below each other.
const LETTERS: f32 = 42.;

/// Where a panel can be small.
const BESIDE: [Side; 2] = [Side::Left, Side::Right];

/// A panel beside the terminals, in the lengths of `u` from below the line over the terminals.
pub struct Docked {
    pub id: String,
    pub side: Side,
    pub room: Room,
}

pub fn colour(theme: &Theme, colour: Colour) -> u32 {
    match colour {
        Colour::Text => theme.text,
        Colour::Muted => theme.muted,
        Colour::Accent => theme.accent,
        Colour::Working => theme.working,
        Colour::Warning => theme.warning,
        Colour::Danger => theme.danger,
        Colour::Border => theme.border,
        Colour::Line => theme.line,
        Colour::Screen => theme.screen,
        Colour::Base => theme.base,
        Colour::Raised => theme.raised,
        Colour::Select => theme.select,
        Colour::Chosen => theme.chosen,
        Colour::OnFill => theme.on_fill,
        Colour::Written(written) => written,
    }
}

fn mark_of(state: &str) -> Option<Mark> {
    match state {
        "waiting" => Some(Mark::Waiting),
        "done" => Some(Mark::Done),
        "background" => Some(Mark::Background),
        "working" => Some(Mark::Working),
        _ => None,
    }
}

/// Gives every part that can be pressed a name of its own, in the order in which they are drawn.
struct Drawing<'a> {
    of: &'a Mod,
    count: Cell<usize>,
}

impl Drawing<'_> {
    fn next(&self) -> SharedString {
        self.count.set(self.count.get() + 1);
        format!("mod {} {}", self.of.id(), self.count.get()).into()
    }
}

impl Shell {
    /// Where the panels stand and what is left for the terminals.
    pub fn dock(&self, window: &Window) -> (Vec<Docked>, Room) {
        let height = Self::height(window) - TITLE_HEIGHT - self.band_height(window);
        let panels: Vec<_> = self.mods.docked().into_iter().map(|(m, panel)| (m.id().to_owned(), panel)).collect();
        let sizes: Vec<_> = panels.iter().map(|(_, panel)| (panel.side, f32::from(panel.size))).collect();
        let between = self.panel_strips(window).1;
        let (rooms, mut left) = dock(&sizes, between.width, height);
        left.x += between.x;
        let one = |((id, panel), room): ((String, _), Option<Room>)| {
            let panel: weavr_app_model::mods::Panel = panel;
            let room = room?;
            Some(Docked { id, side: panel.side, room: Room { x: room.x + between.x, ..room } })
        };
        (panels.into_iter().zip(rooms).filter_map(one).collect(), left)
    }

    /// The strips with the letters of small panels, at the left and the right, and what is between.
    fn panel_strips(&self, window: &Window) -> ([Option<Room>; 2], Room) {
        let height = Self::height(window) - TITLE_HEIGHT - self.band_height(window);
        strips(BESIDE.map(|side| self.mods.small_at(side).next().is_some()), self.main_width(window), height)
    }

    fn small_panels(&self, window: &Window) -> Vec<(Side, Room, Vec<String>)> {
        let ids = |side| self.mods.small_at(side).map(|m| m.id().to_owned()).collect();
        let strips = BESIDE.into_iter().zip(self.panel_strips(window).0);
        strips.filter_map(|(side, room)| Some((side, room?, ids(side)))).collect()
    }

    pub fn is_small_panel(&self, id: &str, window: &Window) -> bool {
        self.small_panels(window).iter().any(|(.., ids)| ids.iter().any(|one| one == id))
    }

    /// Whether it has a place beside the terminals, small or not.
    pub fn stands_beside(&self, id: &str, window: &Window) -> bool {
        self.is_small_panel(id, window) || self.dock(window).0.iter().any(|docked| docked.id == id)
    }

    /// Where a small panel lies while it is peeked at: it covers its strip.
    fn peeked_room(&self, id: &str, window: &Window) -> Option<(Side, Room)> {
        let (side, strip, _) = self.small_panels(window).into_iter().find(|(.., ids)| ids.iter().any(|one| one == id))?;
        let width = f32::from(self.mods.panel(id)?.size).min(self.main_width(window) - LEAST_BESIDE);
        let x = if side == Side::Left { strip.x } else { strip.x + strip.width - width };
        Some((side, Room { x, width, ..strip }))
    }

    /// The small panel that is meant at this place, from the corner below the title bar: the one that
    /// lies there, or the one whose letters are nearest.
    pub fn small_panel_at(&self, x: f32, y: f32, window: &Window) -> Option<String> {
        let within = |room: &Room| (room.x..room.x + room.width).contains(&x) && (0. ..room.height).contains(&y);
        if let Some(id) = self.peeked_panel()
            && self.peeked_room(id, window).is_some_and(|(_, room)| within(&room))
        {
            return Some(id.to_owned());
        }
        let (.., ids) = self.small_panels(window).into_iter().find(|(_, room, _)| within(room))?;
        ids.get(((y / LETTERS) as usize).min(ids.len() - 1)).cloned()
    }

    fn draw_small_panels(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let edge = |d: Div, side: Side| if side == Side::Left { d.border_r_1() } else { d.border_l_1() };
        let at = |room: Room| div().absolute().left(u(room.x)).top(u(room.y)).w(u(room.width)).h(u(room.height)).bg(c(t_.base));
        let mut out = Vec::new();
        for (side, room, ids) in self.small_panels(window) {
            let letters_of = ids.into_iter().map(|id| {
                let name = self.name_of_mod(&id, cx);
                let place = div().id(SharedString::from(format!("small {id}"))).debug_selector(|| format!("small {id}"));
                place
                    .role(gpui::Role::Button)
                    .aria_label(name.clone())
                    .tooltip(tip(name.clone()))
                    .h(u(LETTERS))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(c(t_.select)))
                    .child(sign_of(&name, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_peek(Peeked::Panel(id.clone()), cx)))
            });
            out.push(
                edge(at(room).border_color(c(t_.line)), side)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .children(letters_of)
                    .into_any_element(),
            );
        }
        let peeked = self.peeked_panel().and_then(|id| Some((self.mods.get(id)?, self.peeked_room(id, window)?)));
        if let Some((m, (side, room))) = peeked {
            let panel = self.draw_panel(m, false, Some(true), cx).size_full();
            let place = edge(at(room).border_color(c(t_.border)), side).occlude().shadow_lg();
            out.push(deferred(place.debug_selector(|| format!("panel {}", m.id())).child(panel)).into_any_element());
        }
        out
    }

    pub fn draw_docked(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let mut out = self.draw_small_panels(window, cx);
        for Docked { id, side, room } in self.dock(window).0 {
            let Some(m) = self.mods.get(&id) else { continue };
            let place = div().absolute().left(u(room.x)).top(u(room.y)).w(u(room.width)).h(u(room.height)).bg(c(t_.base));
            let place = place.border_color(c(t_.border)).map(|d| match side {
                Side::Left => d.border_r_1(),
                Side::Right => d.border_l_1(),
                Side::Top => d.border_b_1(),
                Side::Bottom | Side::Window => d.border_t_1(),
            });
            let held = matches!(&self.drag, Some(Grip::Panel(held, _)) if *held == id);
            let grip = div().id(SharedString::from(format!("edge of {id}"))).absolute().occlude();
            let grip = match side {
                Side::Left => grip.top_0().bottom_0().right(px(-3.)).w(px(7.)).cursor_col_resize(),
                Side::Right => grip.top_0().bottom_0().left(px(-3.)).w(px(7.)).cursor_col_resize(),
                Side::Top => grip.left_0().right_0().bottom(px(-3.)).h(px(7.)).cursor_row_resize(),
                Side::Bottom | Side::Window => grip.left_0().right_0().top(px(-3.)).h(px(7.)).cursor_row_resize(),
            };
            let of = id.clone();
            let grip = grip
                .debug_selector(|| format!("edge of {id}"))
                .hover(|d| d.bg(c(t_.accent).opacity(0.5)))
                .when(held, |d| d.bg(c(t_.accent)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        if ev.click_count == 2 {
                            this.change_kept(&of, cx, |kept| kept.size = None);
                        } else {
                            this.drag = Some(Grip::Panel(of.clone(), this.mods.kept(&of).size));
                        }
                    }),
                );
            let panel = self.draw_panel(m, !side.is_beside(), side.is_beside().then_some(false), cx).size_full();
            out.push(place.debug_selector(|| format!("panel {id}")).child(panel).child(grip).into_any_element());
        }
        out
    }

    /// The edge of a panel was pulled to here, in pixels of the window.
    pub fn pull_panel(&mut self, id: &str, at: gpui::Point<gpui::Pixels>, window: &Window) {
        let Some(docked) = self.dock(window).0.into_iter().find(|docked| docked.id == id) else { return };
        let left = self.side_width(window);
        let top = TITLE_HEIGHT + self.band_height(window);
        let (x, y) = (f32::from(at.x) / Self::scale(window) - left, f32::from(at.y) / Self::scale(window) - top);
        let Room { x: from_x, y: from_y, width, height } = docked.room;
        let size = match docked.side {
            Side::Left => x - from_x,
            Side::Right => from_x + width - x,
            Side::Top => y - from_y,
            Side::Bottom | Side::Window => from_y + height - y,
        };
        self.mods.decided.mods.entry(id.to_owned()).or_default().size = Some(docked.side.within(size.max(0.) as u32));
    }

    /// One panel with its name, for a side of the window or over the terminals. A `flat` one lies
    /// along the window: its buttons are beside what it shows, and a line for its name is saved.
    /// `shrunk`: whether it is small, where it can be.
    pub fn draw_panel(&self, m: &Mod, flat: bool, shrunk: Option<bool>, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let id = m.id().to_owned();
        let lang = cx.global::<Style>().texts.lang;
        let name = m.manifest().map_or(id.clone(), |manifest| manifest.name.get(lang).to_owned());
        let (hide, settings) = (id.clone(), id.clone());
        let menu = icon_button(SharedString::from(format!("set {id}")), "settings", t(cx, "mods.settings"), cx)
            .tooltip(tip(t(cx, "mods.settings")))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_settings_page(Page::Mods, window, cx);
                this.choose_mod(Some(&settings), cx);
            }));
        let close = icon_button(SharedString::from(format!("hide {id}")), "close", t(cx, "mods.hide_panel"), cx)
            .debug_selector(|| format!("hide {id}"))
            .tooltip(tip(t(cx, "mods.hide_panel")))
            .on_click(cx.listener(move |this, _, window, cx| this.show_panel(&hide, false, window, cx)));
        let of = id.clone();
        let shrink = shrunk.map(|is_small| {
            let (what, picture, label) =
                if is_small { ("pin", "pin", "column.pin") } else { ("shrink", "column", "column.shrink") };
            icon_button(SharedString::from(format!("{what} {id}")), picture, t(cx, label), cx)
                .debug_selector(|| format!("{what} {id}"))
                .tooltip(tip(t(cx, label)))
                .on_click(cx.listener(move |this, _, window, cx| this.shrink_panel(&of, !is_small, window, cx)))
        });
        let tools = div().h(u(HEADER)).flex_none().pr(u(6.)).flex().items_center().gap(u(4.));
        let tools = tools.children(shrink).child(menu).child(close);
        let drawing = Drawing { of: m, count: Cell::new(0) };
        let body = div().id("mod body").flex_1().min_h_0().min_w_0().overflow_y_scroll().flex().flex_col();
        let body = body.children(m.view.as_ref().map(|view| self.draw_part(&drawing, view, cx)));
        let title = cut(name.clone()).flex_1().pl(u(12.)).text_color(c(t_.muted)).font_weight(FontWeight::SEMIBOLD);
        let header = div().flex_none().flex().items_center().border_b_1().border_color(c(t_.line)).child(title);
        let trouble = m.trouble().filter(|_| m.stopped.is_none()).map(|why| {
            let words = div().flex_1().min_w_0().child(wrap(t(cx, "mods.has_error")).text_color(c(t_.danger)));
            let why = words.child(small(cx).font(mono_font(false, false, cx)).child(wrap(why)));
            note_below(t_.danger, &t_).child(icon("sign-waiting", 14., c(t_.danger))).child(why)
        });
        let stopped = m.stopped.map(|why| {
            let words = match why {
                Why::Slow => "mods.stopped_slow",
                Why::Memory => "mods.stopped_memory",
                Why::Failed => "mods.stopped_failed",
            };
            let again = id.clone();
            let again = button(SharedString::from(format!("again {id}")), t(cx, "mods.start_again"), Kind::Plain, cx)
                .h(u(26.))
                .on_click(cx.listener(move |this, _, _, cx| this.restart_mod(&again, cx)));
            let why = m.trouble().map(|why| small(cx).font(mono_font(false, false, cx)).child(wrap(why)));
            let words = div().flex_1().min_w(u(130.)).child(wrap(t(cx, words))).children(why);
            note_below(t_.warning, &t_).child(words).child(again)
        });
        div()
            .id(SharedString::from(format!("panel of {id}")))
            .role(gpui::Role::Group)
            .aria_label(name)
            .flex()
            .flex_col()
            .overflow_hidden()
            .map(|d| match flat {
                true => d.child(div().flex_1().min_h_0().flex().child(body.h_full()).child(tools)),
                false => d.child(header.child(tools)).child(body),
            })
            .children(trouble)
            .children(stopped)
    }

    fn draw_part(&self, drawing: &Drawing, part: &Part, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let of = drawing.of;
        match part {
            Part::Group(group) => self.draw_group(drawing, group, cx),
            Part::Text(text) => draw_text(text, cx).into_any_element(),
            Part::Badge(text) => {
                let edge = text.colour.map_or(t_.muted, |named| colour(&t_, named));
                let badge = div().flex_none().px(u(7.)).rounded(u(9.)).border_1().border_color(c(edge)).text_color(c(edge));
                badge.text_size(u(11.)).line_height(u(16.)).child(cut(text.text.clone())).into_any_element()
            }
            Part::Button(b) => {
                let kind = match (b.main, b.danger) {
                    (true, _) => Kind::Main,
                    (_, true) => Kind::Danger,
                    _ => Kind::Plain,
                };
                let id = drawing.next();
                let button = button(id, b.text.clone(), kind, cx).h(u(26.)).px(u(10.));
                let button = button.when(b.off, |d| d.opacity(0.5));
                let press = b.press.filter(|_| !b.off);
                button.when_some(press, |d, press| d.on_click(self.presses(of, press, Value::Null, cx))).into_any_element()
            }
            Part::Icon(i) => {
                let Some(picture) = known_icon(&i.name) else { return div().into_any_element() };
                let (id, tint) = (drawing.next(), i.colour.map_or(t_.muted, |named| colour(&t_, named)));
                match (i.press, &i.label) {
                    (Some(press), label) => {
                        let label = SharedString::from(label.clone().unwrap_or_else(|| i.name.clone()));
                        let part = icon_button(id, picture, label.clone(), cx).tooltip(tip(label));
                        part.on_click(self.presses(of, press, Value::Null, cx)).into_any_element()
                    }
                    (None, Some(label)) => {
                        let part = div().id(id).role(gpui::Role::Image).aria_label(label.clone()).flex_none();
                        part.tooltip(tip(label.clone())).child(icon(picture, i.size, c(tint))).into_any_element()
                    }
                    (None, None) => icon(picture, i.size, c(tint)).into_any_element(),
                }
            }
            Part::Sign(state) => sign(mark_of(state), 14., cx).into_any_element(),
            Part::Bar(b) => {
                let tint = b.colour.map_or(t_.accent, |named| colour(&t_, named));
                let whole = div().w_full().h(u(6.)).flex_none().rounded(u(3.)).bg(c(t_.select)).overflow_hidden();
                whole.child(div().h_full().w(gpui::relative(b.value)).rounded(u(3.)).bg(c(tint))).into_any_element()
            }
            Part::Field(field) => {
                let place = div().h(u(30.)).flex_none().min_w_0().px(u(8.)).flex().items_center().bg(c(t_.screen));
                let place = place.border_1().border_color(c(t_.border)).rounded(u(5.));
                place.children(of.field(&field.id).cloned()).into_any_element()
            }
            Part::Switch(s) => {
                let (label, on) = (SharedString::from(s.label.clone()), s.on);
                let switch = switch(drawing.next(), on, label.clone(), cx);
                let switch = switch.when_some(s.press, |d, press| d.on_click(self.presses(of, press, Value::Bool(!on), cx)));
                let row = div().flex().items_center().gap(u(10.));
                row.child(wrap(label).flex_1()).child(switch).into_any_element()
            }
            Part::Choice(choice) => self.draw_choice(of.id(), choice, cx).into_any_element(),
            Part::Ring(ring) => draw_ring(drawing.next(), ring, cx).into_any_element(),
            Part::Bars(bars) => draw_bars(drawing.next(), bars, cx).into_any_element(),
            Part::Line => line(cx).into_any_element(),
            Part::Space => div().flex_1().into_any_element(),
        }
    }

    fn presses(
        &self,
        of: &Mod,
        press: u32,
        value: Value,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let id = of.id().to_owned();
        cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.press_mod(&id, press, value.clone(), cx);
        })
    }

    fn draw_group(&self, drawing: &Drawing, group: &Group, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let id = drawing.next();
        let inner: Vec<AnyElement> = group.of.iter().map(|part| self.draw_part(drawing, part, cx)).collect();
        let d = div().id(id.clone()).flex().min_w_0().gap(u(group.gap)).p(u(group.pad));
        let d = if group.down { d.flex_col() } else { d.flex_row() };
        let d = d.when(group.wrap, |d| d.flex_wrap()).when(group.grow, |d| d.flex_1().min_h_0());
        let d = d.when(!group.grow, |d| d.flex_none()).when(!group.grow && !group.down, |d| d.max_w_full());
        let d = match group.align {
            // Beside each other things stand in the middle, unless the mod says otherwise.
            Align::Stretch if !group.down => d.items_center(),
            Align::Stretch => d,
            Align::Start => d.items_start(),
            Align::Middle => d.items_center(),
            Align::End => d.items_end(),
        };
        let d = match group.spread {
            Spread::Start => d,
            Spread::Middle => d.justify_center(),
            Spread::End => d.justify_end(),
            Spread::Between => d.justify_between(),
        };
        let d = d
            .when_some(group.width, |d, width| d.w(u(width)))
            .when_some(group.height, |d, height| d.h(u(height)))
            .when_some(group.back, |d, named| d.bg(c(colour(&t_, named))))
            .when_some(group.border, |d, named| d.border_1().border_color(c(colour(&t_, named))))
            .rounded(u(group.radius))
            .when(group.scroll, |d| d.overflow_y_scroll())
            .when_some(group.tip.clone(), |d, words| d.tooltip(tip(words)))
            .children(inner);
        let Some(press) = group.press else { return d.into_any_element() };
        // A screen reader says the first words in it.
        let label = first_words(group).or(group.tip.clone()).unwrap_or_default();
        let d = d.role(gpui::Role::Button).aria_label(label).cursor_pointer().hover(|d| d.bg(c(t_.select)));
        let d = d.focus_visible(|d| d.border_1().border_color(c(t_.accent)));
        super::stops::stop(d.on_click(self.presses(drawing.of, press, Value::Null, cx)), id.into(), cx).into_any_element()
    }
}

fn first_words(group: &Group) -> Option<String> {
    group.of.iter().find_map(|part| match part {
        Part::Text(text) if !text.text.is_empty() => Some(text.text.clone()),
        Part::Group(inner) => first_words(inner),
        _ => None,
    })
}

fn draw_text(text: &Text, cx: &gpui::App) -> Div {
    let t_ = theme(cx);
    let words = if text.cut { cut(text.text.clone()) } else { wrap(text.text.clone()) };
    words
        .when(text.grow, |d| d.flex_1())
        .when_some(text.size, |d, size| d.text_size(u(size)).line_height(u((size * 1.4).round())))
        .when_some(text.colour, |d, named| d.text_color(c(colour(&t_, named))))
        .when(text.mono, |d| d.font(mono_font(false, false, cx)))
        .when(text.bold, |d| d.font_weight(FontWeight::SEMIBOLD))
}

fn note_below(edge: u32, t_: &Theme) -> Div {
    let note = div().flex_none().px(u(12.)).py(u(8.)).flex().flex_wrap().items_center().gap(u(8.));
    note.bg(c(t_.raised)).border_t_1().border_color(c(edge))
}
