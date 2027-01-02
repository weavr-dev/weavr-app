//! The panels of mods: where they stand, and their parts drawn with those of the app. A mod says
//! what is there and never draws itself.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point,
    ScrollHandle, SharedString, Stateful, Window, WindowControlArea, canvas, deferred, div, point, prelude::*, px,
};
use serde_json::Value;
use weavr_app_model::design::{Room, dock};
use weavr_app_model::mac::{MAC, beside_strip};
use weavr_app_model::mods::Side;
use weavr_app_model::names::two_letters;
use weavr_app_model::parts::{Align, Colour, Group, Part, Row, Spread, Text};
use weavr_app_model::places::LEAST_BESIDE;
use weavr_app_model::sides::{self, Signs};
use weavr_app_model::theme::Theme;
use weavr_app_model::watch::Mark;
use weavr_app_mods::Why;

use super::mac;
use super::mods::Mod;
use super::mods_order::has_order;
use super::mods_pictures::{draw_bars, draw_ring};
use super::overlay::Overlay;
use super::parts::{Kind, button, cut, icon, icon_button, line, sign, small, tip, wrap};
use super::peek::Peeked;
use super::pulling::Line;
use super::settings_view::switch;
use super::shell::Shell;
use super::sides::{LETTERS, lined, placed, side_of};
use super::style::{Style, c, known_icon, mono_font, t, theme, u};

const HEADER: f32 = 32.;
const SIDES: [sides::Side; 3] = [sides::Side::Left, sides::Side::Right, sides::Side::Bottom];

/// An open panel beside the terminals, in the lengths of `u` from the corner of the window.
pub struct Docked {
    pub id: String,
    pub side: Side,
    pub room: Room,
}

/// The small panels at one side.
struct Small {
    side: sides::Side,
    /// What of the strip is not theirs: the list's, or beside the title bar.
    above: Room,
    letters: Room,
    below_list: bool,
    ids: Vec<String>,
}

/// How a panel stands, where a button makes it small or keeps it open.
#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    Open,
    Small,
    /// Small, and this window cannot keep it open.
    NoRoom,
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

pub fn mark_of(state: &str) -> Option<Mark> {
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
    /// The columns until now whose order can be changed.
    ordered: Cell<usize>,
    /// What scrolls around the part that is drawn now, if there is such a column in it.
    scroll: RefCell<Option<ScrollHandle>>,
}

impl Drawing<'_> {
    fn next(&self) -> SharedString {
        self.count.set(self.count.get() + 1);
        format!("mod {} {}", self.of.id(), self.count.get()).into()
    }
}

/// For what has a name and no picture.
fn letters(name: &str) -> Div {
    div().flex_none().text_size(u(10.)).line_height(u(14.)).font_weight(FontWeight::SEMIBOLD).child(two_letters(name))
}

/// What stands for a mod: it has no picture of its own.
fn sign_of(name: &str, cx: &gpui::App) -> Div {
    let sign = div().size(u(18.)).flex_none().flex().items_center().justify_center().rounded(u(4.)).border_1();
    sign.border_color(c(theme(cx).border)).child(letters(name))
}

impl Shell {
    /// Where the open panels stand and what is left for the terminals.
    pub fn dock(&self, window: &Window) -> (Vec<Docked>, Room) {
        let sides = self.sides(window);
        let open = |(part, room): (&Peeked, Room)| match part {
            Peeked::Panel(id) => Some(Docked { id: id.clone(), side: self.mods.panel(id)?.side, room }),
            Peeked::Column | Peeked::Messages => None,
        };
        let mut docked: Vec<_> = SIDES.into_iter().flat_map(|side| sides.open_at(side)).filter_map(open).collect();
        let (tops, left) = self.tops(None, window);
        docked.extend(tops);
        (docked, left)
    }

    /// Those above the terminals, between the sides, as if one of them had another size.
    pub fn tops(&self, other: Option<(&str, u16)>, window: &Window) -> (Vec<Docked>, Room) {
        let main = self.sides(window).rooms.main;
        let size_of = |id: &str, size| other.filter(|(of, _)| *of == id).map_or(size, |(_, size)| size);
        let tops = self.mods.shown().into_iter().filter(|(_, panel)| panel.side == Side::Top);
        let tops: Vec<_> = tops.map(|(m, panel)| (m.id().to_owned(), f32::from(size_of(m.id(), panel.size)))).collect();
        let sizes: Vec<_> = tops.iter().map(|(_, size)| (Side::Top, *size)).collect();
        let (rooms, left) = dock(&sizes, main.width, main.height);
        let there = |room: Room| Room { x: main.x + room.x, y: main.y + room.y, ..room };
        let one = |((id, _), room): ((String, f32), Option<Room>)| Some(Docked { id, side: Side::Top, room: there(room?) });
        (tops.into_iter().zip(rooms).filter_map(one).collect(), there(left))
    }

    /// The strips that have letters of small panels.
    fn small_panels(&self, window: &Window) -> Vec<Small> {
        let sides = self.sides(window);
        let one = |signs: &Signs| {
            let (above, letters) = sides.split(signs);
            let ids: Vec<String> = sides.letters_in(signs).map(str::to_owned).collect();
            let below_list = sides.strip_of(&Peeked::Column) == Some(signs);
            (!ids.is_empty()).then_some(Small { side: signs.side, above, letters, below_list, ids })
        };
        sides.rooms.strips.iter().filter_map(one).collect()
    }

    pub fn is_small_panel(&self, id: &str, window: &Window) -> bool {
        self.sides(window).strip_of(&Peeked::Panel(id.to_owned())).is_some()
    }

    /// Whether it stands beside the terminals as its owner left it, small or not.
    pub fn stands_beside(&self, id: &str, window: &Window) -> bool {
        let (sides, part) = (self.sides(window), Peeked::Panel(id.to_owned()));
        let small = sides.strip_of(&part).is_some() && !sides.gave_way(&part);
        small || self.dock(window).0.iter().any(|docked| docked.id == id)
    }

    /// Where a small panel lies while it is peeked at: beside its strip, or above one at the bottom.
    fn peeked_room(&self, id: &str, window: &Window) -> Option<(sides::Side, Room)> {
        let small = self.small_panels(window).into_iter().find(|small| small.ids.iter().any(|one| one == id))?;
        let (strip, size) = (small.letters, f32::from(self.mods.panel(id)?.size));
        if small.side == sides::Side::Bottom {
            let height = size.min(self.sides(window).rooms.main.height - LEAST_BESIDE);
            return Some((small.side, Room { y: strip.y - height, height, ..strip }));
        }
        Some((small.side, self.beside_its_strip(&Peeked::Panel(id.to_owned()), size, window)?))
    }

    /// The small panel that is meant at this place in the window: the one that lies there, or the one
    /// whose letters do. Where a strip has no letters nothing else is meant than what is open.
    pub fn small_panel_at(&self, x: f32, y: f32, window: &Window) -> Option<Peeked> {
        let within = |room: &Room| (room.x..room.x + room.width).contains(&x) && (room.y..room.y + room.height).contains(&y);
        if let Some(id) = self.peeked_panel()
            && self.peeked_room(id, window).is_some_and(|(_, room)| within(&room))
        {
            return Some(Peeked::Panel(id.to_owned()));
        }
        let small = self.small_panels(window).into_iter().find(|small| within(&small.letters))?;
        let along = if small.side == sides::Side::Bottom { x - small.letters.x } else { y - small.letters.y };
        let at = (along / LETTERS) as usize;
        let is_here = |part: &&Peeked| self.sides(window).strip_of(part).is_some_and(|signs| signs.side == small.side);
        let stays = self.looked_at_now().filter(|_| at >= small.ids.len()).filter(is_here).cloned();
        stays.or_else(|| small.ids.get(at).cloned().map(Peeked::Panel))
    }

    fn draw_small_panels(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let mut out = Vec::new();
        for Small { side, above, letters, below_list, ids } in self.small_panels(window) {
            let low = side == sides::Side::Bottom;
            let letters_of = ids.into_iter().map(|id| {
                let name = self.name_of_mod(&id, cx);
                let place = div().id(SharedString::from(format!("small {id}"))).debug_selector(|| format!("small {id}"));
                place
                    .role(gpui::Role::Button)
                    .aria_label(name.clone())
                    .tooltip(tip(name.clone()))
                    .map(|d| if low { d.w(u(LETTERS)).h_full() } else { d.h(u(LETTERS)) })
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(c(t_.select)))
                    .child(sign_of(&name, cx))
                    .children(self.faded(&Peeked::Panel(id.clone()), cx))
                    .map(|d| self.opens_part_menu(d, &Peeked::Panel(id.clone()), cx))
                    .map(|d| self.takes_part(d, &Peeked::Panel(id.clone()), cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_peek(Peeked::Panel(id.clone()), cx)))
            });
            // Where it goes up to the top of the window, that part of it moves the window.
            if !below_list && above.height > 0. {
                let top = lined(placed(above).bg(c(t_.base)).border_color(c(t_.line)), side);
                out.push(mac::moves_window(top).window_control_area(WindowControlArea::Drag).into_any_element());
            }
            let (id, name) = match side {
                sides::Side::Left => ("letters at the left", "part.small_left"),
                sides::Side::Right => ("letters at the right", "part.small_right"),
                sides::Side::Bottom => ("letters at the bottom", "part.small_bottom"),
            };
            out.push(
                lined(placed(letters).bg(c(t_.base)).border_color(c(t_.line)), side)
                    .id(id)
                    .role(gpui::Role::Group)
                    .aria_label(t(cx, name))
                    .when(below_list, |d| d.border_t_1())
                    .flex()
                    .when(!low, |d| d.flex_col())
                    .overflow_hidden()
                    .children(letters_of)
                    .into_any_element(),
            );
        }
        let peeked = self.peeked_panel().and_then(|id| Some((self.mods.get(id)?, self.peeked_room(id, window)?)));
        if let Some((m, (side, room))) = peeked {
            let has_room = self.has_room(&Peeked::Panel(m.id().to_owned()), window);
            let form = if has_room { Form::Small } else { Form::NoRoom };
            let panel = self.draw_panel(m, side == sides::Side::Bottom, Some(form), 0., window, cx).size_full();
            let place = lined(placed(room).bg(c(t_.base)).border_color(c(t_.border)), side).occlude().shadow_lg();
            out.push(deferred(place.debug_selector(|| format!("panel {}", m.id())).child(panel)).into_any_element());
        }
        out
    }

    pub fn draw_docked(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let mut out = self.draw_small_panels(window, cx);
        let sides = self.sides(window);
        for Docked { id, side, room } in self.dock(window).0 {
            let Some(m) = self.mods.get(&id) else { continue };
            // A line towards the terminals, and one towards the part before it at the same side.
            let begins = side_of(side).and_then(|side| sides.room_at(side)).unwrap_or(room);
            let place = placed(room).bg(c(t_.base)).border_color(c(t_.border)).map(|d| match side {
                Side::Left => d.border_r_1(),
                Side::Right => d.border_l_1(),
                Side::Top => d.border_b_1(),
                Side::Bottom | Side::Window => d.border_t_1(),
            });
            let place = place.when(room.y > begins.y, |d| d.border_t_1()).when(room.x > begins.x, |d| d.border_l_1());
            let grip = div().id(SharedString::from(format!("edge of {id}"))).absolute().occlude();
            let grip = match side {
                Side::Left => grip.top_0().bottom_0().right(px(-3.)).w(px(7.)).cursor_col_resize(),
                Side::Right => grip.top_0().bottom_0().left(px(-3.)).w(px(7.)).cursor_col_resize(),
                Side::Top => grip.left_0().right_0().bottom(px(-3.)).h(px(7.)).cursor_row_resize(),
                Side::Bottom | Side::Window => grip.left_0().right_0().top(px(-3.)).h(px(7.)).cursor_row_resize(),
            };
            let of = id.clone();
            let grip = grip.debug_selector(|| format!("edge of {id}")).hover(|d| d.bg(c(t_.accent).opacity(0.5))).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    let line = side_of(side).map_or_else(|| Line::Panel(of.clone()), Line::Side);
                    if ev.click_count == 2 {
                        this.forget_size(&line, window, cx);
                    } else {
                        this.hold_line(line, ev.position, cx);
                    }
                }),
            );
            // Beside the strip of the list it begins at the top, where a Mac has the window's buttons.
            let from = if room.y == 0. { beside_strip(MAC, window.is_fullscreen(), room.x) } else { 0. };
            let panel =
                self.draw_panel(m, !side.is_beside(), side.is_beside().then_some(Form::Open), from, window, cx).size_full();
            out.push(place.debug_selector(|| format!("panel {id}")).child(panel).child(grip).into_any_element());
        }
        out
    }

    /// One panel with its name, for a side of the window or over the terminals. A `flat` one lies
    /// along the window: its buttons are beside what it shows, and a line for its name is saved. There
    /// is room for three: to make an open one small, and to hide one that is looked at, is in its menu.
    /// Its owner can do without them where it stands; that menu opens from all of a flat one.
    /// Its name begins `from` further to the right.
    pub fn draw_panel(
        &self,
        m: &Mod,
        flat: bool,
        form: Option<Form>,
        from: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let id = m.id().to_owned();
        let lang = cx.global::<Style>().texts.lang;
        let name = m.now().map_or(id.clone(), |manifest| manifest.name.get(lang).to_owned());
        let (hide, settings) = (id.clone(), id.clone());
        let menu = icon_button(SharedString::from(format!("set {id}")), "settings", t(cx, "mods.settings"), cx)
            .tooltip(tip(t(cx, "mods.settings")))
            .debug_selector(|| format!("set {id}"))
            .on_click(cx.listener(move |this, _, window, cx| this.open_mod_settings(&settings, window, cx)));
        let close = icon_button(SharedString::from(format!("hide {id}")), "close", t(cx, "mods.hide_panel"), cx)
            .debug_selector(|| format!("hide {id}"))
            .tooltip(tip(t(cx, "mods.hide_panel")))
            .on_click(cx.listener(move |this, _, window, cx| this.show_panel(&hide, false, window, cx)));
        let of = id.clone();
        let shrink = form.map(|form| {
            let (what, picture, label) = match form {
                Form::Open => ("shrink", "column", "column.shrink"),
                Form::Small => ("pin", "pin", "column.pin"),
                Form::NoRoom => ("no room", "pin", "column.no_room"),
            };
            icon_button(SharedString::from(format!("{what} {id}")), picture, t(cx, label), cx)
                .debug_selector(|| format!("{what} {id}"))
                .tooltip(tip(t(cx, label)))
                .map(|d| match form {
                    Form::NoRoom => d.opacity(0.5),
                    _ => {
                        d.on_click(cx.listener(move |this, _, window, cx| this.shrink_panel(&of, form == Form::Open, window, cx)))
                    }
                })
        });
        let tools = div().h(u(HEADER)).flex_none().pr(u(6.)).flex().items_center().gap(u(if flat { 2. } else { 4. }));
        let part = Peeked::Panel(id.clone());
        // One over the terminals stands nowhere.
        let beside = self.mods.panel(&id).is_some_and(|panel| panel.side != Side::Window);
        let more = beside.then(|| self.part_menu_button(&part, cx));
        // A low one has no name to take it by: it is taken by the button of its menu and below that.
        let more = more.map(|more| if flat { self.takes_part(more, &part, cx) } else { more });
        let hold =
            |d: Div, cx: &Context<Self>| self.takes_part(d, &part, cx).debug_selector(|| format!("hold of {id}")).cursor_grab();
        let below = if beside { hold(div().flex_1(), cx) } else { div() };
        let close = (!flat || form.is_none()).then_some(close);
        let tools = tools.children(more).children(shrink).child(menu).children(close);
        let ordered = m.view.as_ref().is_some_and(has_order);
        let scroll = ordered.then(|| self.mods.columns.scroll(format!("body of {id}").into()));
        let drawing = Drawing { of: m, count: Cell::new(0), ordered: Cell::new(0), scroll: RefCell::new(scroll.clone()) };
        let is_bare = (flat && form.is_none() || form == Some(Form::Open)) && !self.mods.has_buttons(&id);
        let body = div()
            .id("mod body")
            .debug_selector(|| format!("body of {id}"))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .when_some(scroll, |d, scroll| d.track_scroll(&scroll))
            .flex()
            .flex_col();
        let body = body.children(m.view.as_ref().map(|view| self.draw_part(&drawing, view, window, cx)));
        let title = cut(name.clone()).flex_1().pl(u(12. + from)).text_color(c(t_.muted)).font_weight(FontWeight::SEMIBOLD);
        let title = div().flex_1().min_w_0().h(u(HEADER)).flex().items_center().child(title);
        let title = if beside { hold(title, cx) } else { title };
        let header = div().flex_none().flex().items_center().border_b_1().border_color(c(t_.line)).child(title);
        let header = if beside { self.opens_part_menu(header, &part, cx) } else { header };
        let trouble = m.trouble().filter(|_| m.stopped.is_none()).map(|why| {
            let words = div().flex_1().min_w_0().child(wrap(t(cx, "mods.has_error")).text_color(c(t_.danger)));
            let why = words.child(small(cx).font(mono_font(false, false, cx)).child(wrap(why)));
            note_below(t_.danger, &t_).child(icon("sign-waiting", 14., c(t_.danger))).child(why)
        });
        let words = |why, is_newer| match (why, is_newer) {
            (Why::Slow, false) => "mods.stopped_slow",
            (Why::Memory, false) => "mods.stopped_memory",
            (Why::Slow, true) => "mods.not_started_slow",
            (Why::Memory, true) => "mods.not_started_memory",
            (Why::Failed, _) => "mods.stopped_failed",
        };
        let stopped = m.stopped.map(|why| words(why, false)).or(m.not_started.map(|why| words(why, true)));
        let stopped = stopped.map(|words| {
            let again = id.clone();
            let again = button(SharedString::from(format!("again {id}")), t(cx, "mods.start_again"), Kind::Plain, cx)
                .h(u(26.))
                .on_click(cx.listener(move |this, _, _, cx| this.restart_mod(&again, cx)));
            let why = m
                .trouble()
                .filter(|_| m.stopped.is_some())
                .map(|why| small(cx).font(mono_font(false, false, cx)).child(wrap(why)));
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
                true => {
                    let all = self.opens_part_menu(div().flex_1().min_h_0().flex(), &part, cx).child(body.h_full());
                    let tools = div().flex_none().flex().flex_col().child(tools).child(below);
                    d.child(all.when(!is_bare, |d| d.child(tools)))
                }
                false => d.child(header.when(!is_bare, |d| d.child(tools))).child(body),
            })
            .children(trouble)
            .children(stopped)
            .children(self.faded(&part, cx))
    }

    fn draw_part(&self, drawing: &Drawing, part: &Part, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let of = drawing.of;
        match part {
            Part::Group(group) => self.draw_group(drawing, group, window, cx),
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
                let place = div().min_w_0().px(u(8.)).flex().items_center().bg(c(t_.screen));
                // As high as the others while it has one row, and no wider than what is beside it allows.
                let place = if field.wrap { place.py(u(4.)) } else { place.flex_none().h(u(30.)) };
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

    fn draw_group(&self, drawing: &Drawing, group: &Group, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t_ = theme(cx);
        let id = drawing.next();
        let nth = drawing.ordered.get();
        drawing.ordered.set(nth + usize::from(group.order.is_some()));
        let scroll = (group.scroll && group.of.iter().any(has_order)).then(|| self.mods.columns.scroll(id.clone()));
        let around = drawing.scroll.borrow().clone();
        if scroll.is_some() {
            drawing.scroll.replace(scroll.clone());
        }
        let inner: Vec<AnyElement> = group.of.iter().map(|part| self.draw_part(drawing, part, window, cx)).collect();
        let inner = match group.order {
            Some(_) => self.draw_ordered((drawing.of.id().to_owned(), nth), group, inner, around.clone(), window, cx),
            None => inner,
        };
        drawing.scroll.replace(around);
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
            .when_some(scroll, |d, scroll| d.track_scroll(&scroll))
            // One that was on its way would come over a menu.
            .when_some(group.tip.clone().filter(|_| !matches!(self.overlay, Some(Overlay::Menu { .. }))), |d, words| {
                d.tooltip(tip(words))
            })
            .children(inner);
        if group.press.is_none() && group.menu.is_empty() {
            return d.into_any_element();
        }
        // A screen reader says the first words in it.
        let label = SharedString::from(first_words(group).or(group.tip.clone()).unwrap_or_default());
        let d = d.aria_label(label.clone()).focus_visible(|d| d.border_1().border_color(c(t_.accent)));
        let d = match group.press {
            Some(press) => d.role(gpui::Role::Button).cursor_pointer().hover(|d| d.bg(c(t_.select))).on_click(self.presses(
                drawing.of,
                press,
                Value::Null,
                cx,
            )),
            None => d.role(gpui::Role::Group),
        };
        let d = if group.menu.is_empty() { d } else { self.offers_menu(d, drawing.of.id(), label, &group.menu, cx) };
        super::stops::stop(d, id.into(), cx).into_any_element()
    }

    /// With the other mouse button it opens at the pointer, with its keys at the part itself. Of parts
    /// in each other the inner one is meant.
    fn offers_menu(&self, on: Stateful<Div>, of: &str, title: SharedString, rows: &[Row], cx: &Context<Self>) -> Stateful<Div> {
        let rows: Rc<[Row]> = rows.into();
        let (id, name, all) = (of.to_owned(), title.clone(), rows.clone());
        let on = on.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_mod_menu(&id, name.clone(), &all, ev.position, window, cx);
            }),
        );
        let place = Rc::new(Cell::new(Point::default()));
        let (id, seen_at) = (of.to_owned(), place.clone());
        let on = on.on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
            if opens_menu(ev) {
                cx.stop_propagation();
                this.open_mod_menu(&id, title.clone(), &rows, place.get(), window, cx);
            }
        }));
        let below_its_top = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut gpui::App| {
            seen_at.set(bounds.origin + point(px(12.), bounds.size.height.min(px(24.))));
        };
        on.child(canvas(below_its_top, |_, _, _, _| {}).absolute().inset_0())
    }
}

/// The menu key, or Shift+F10.
pub fn opens_menu(ev: &KeyDownEvent) -> bool {
    let key = ev.keystroke.key.as_str();
    key == "menu" || key == "f10" && ev.keystroke.modifiers.shift
}

pub fn first_words(group: &Group) -> Option<String> {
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
