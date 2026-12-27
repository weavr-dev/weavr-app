//! The team's messages at a side of the window (`arrange-4`, 3.5): from when their owner puts them
//! there they are a part like the panel of a mod. What comes in changes nothing about how they stand.
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, MouseDownEvent, Role, SharedString, Stateful, Window, WindowControlArea,
    deferred, div, prelude::*, px,
};
use weavr_app_model::design::Room;
use weavr_app_model::mac::{MAC, beside_strip};
use weavr_app_model::places::LEAST_BESIDE;
use weavr_app_model::sides::{Part, Side, What};

use super::frame::QUESTIONS;
use super::mac;
use super::mods_panel::Form;
use super::overlay::{MenuItem, Overlay};
use super::part_menu::Deed;
use super::parts::{cut, icon, icon_button, tip};
use super::peek::Peeked;
use super::pulling::Line;
use super::shell::{Shell, TITLE_HEIGHT};
use super::sides::{lined, placed};
use super::stops::Stops;
use super::style::{c, t, theme, u};

/// How wide they are at first, as every panel, and within what they are pulled.
const USUAL: f32 = 320.;
const LEAST: f32 = 240.;
const MOST: f32 = 900.;
const HEADER: f32 = 32.;

impl Shell {
    // ---- where they stand ----

    /// At a side, as their owner left them. Without an account there is no such part (WR-PRD-01).
    pub fn talk_part(&self) -> Option<Part> {
        let side = self.settings.talk_side.filter(|_| self.logged_in() && !self.settings.talk_hidden)?;
        Some(self.talk_part_at(side))
    }

    pub fn talk_part_at(&self, side: Side) -> Part {
        let s = &self.settings;
        let size = f32::from(s.talk_width.map_or(USUAL as u16, |width| Self::talk_within(f32::from(width))));
        Part { what: What::Other, side, small: s.talk_small, size, least: LEAST }
    }

    pub fn talk_within(size: f32) -> u16 {
        size.round().clamp(LEAST, MOST) as u16
    }

    /// Whether they are among the parts of this window. One that is too narrow for parts has none.
    fn has_talk_beside(&self, window: &Window) -> bool {
        let sides = self.sides(window);
        sides.open(&Peeked::Messages).is_some() || sides.strip_of(&Peeked::Messages).is_some()
    }

    /// Where they are seen beside the terminals, or over them while a small one is looked at.
    fn talk_room(&self, window: &Window) -> Option<Room> {
        let open = self.sides(window).open(&Peeked::Messages);
        open.or_else(|| self.talk_looked_at(window).filter(|_| self.peeks_at(&Peeked::Messages)))
    }

    /// Where they begin at the right side, from the right edge of the window, or else a list there.
    pub fn messages_from_right(&self, window: &Window) -> f32 {
        let at_right = self.settings.talk_side == Some(Side::Right);
        let sign = || self.sides(window).sign_of_messages();
        let room = self.talk_room(window).or_else(sign).filter(|_| at_right);
        room.map_or(0., |room| Self::width(window) - room.x).max(self.list_from_right(window))
    }

    /// Where they lie then: like a panel, over their strip but beside that of the list.
    fn talk_looked_at(&self, window: &Window) -> Option<Room> {
        let (part, sides) = (self.talk_part()?, self.sides(window));
        let signs = sides.strip_of(&Peeked::Messages)?;
        let (strip, main) = (signs.room, sides.rooms.main);
        let width = part.size.min(self.main_width(window) - self.list_from_right(window) - LEAST_BESIDE);
        let beside = if sides.strip_of(&Peeked::Column) == Some(signs) { strip.width } else { 0. };
        let x = if part.side == Side::Left { strip.x + beside } else { strip.x + strip.width - beside - width };
        Some(Room { x, y: main.y, width, height: strip.y + strip.height - main.y })
    }

    /// The small part that is meant at this place in the window.
    pub fn small_part_at(&self, x: f32, y: f32, window: &Window) -> Option<Peeked> {
        let within = |room: Room| (room.x..room.x + room.width).contains(&x) && (room.y..room.y + room.height).contains(&y);
        let peeks = self.peeks_at(&Peeked::Messages) && self.talk_looked_at(window).is_some_and(within);
        let sign = || self.sides(window).sign_of_messages().filter(|sign| within(*sign)).map(|_| Peeked::Messages);
        let panel = || self.small_panel_at(x, y, window).map(Peeked::Panel);
        if peeks { Some(Peeked::Messages) } else { panel().or_else(sign) }
    }

    /// Their menu was opened while they lay over the terminals: they stay there below it.
    pub fn lies_below_menu(&self, window: &Window) -> bool {
        let of_them = |item: &MenuItem| matches!(item, MenuItem::OfPart(Peeked::Messages, _));
        let menu = matches!(&self.overlay, Some(Overlay::Menu { items, .. }) if items.iter().any(of_them));
        menu && !self.has_talk_beside(window)
    }

    /// Whether a person sees them. Below a window with a shade they do not count.
    pub fn sees_messages(&self, window: &Window) -> bool {
        match &self.overlay {
            Some(Overlay::Team) => true,
            Some(Overlay::Menu { .. }) => self.talk_room(window).is_some() || self.lies_below_menu(window),
            _ => self.over_the_terminals().is_none() && self.talk_room(window).is_some(),
        }
    }

    /// The width and the height that they have to be drawn in, without a header.
    pub fn talk_size(&self, window: &Window) -> (f32, f32) {
        match self.talk_room(window).filter(|_| !matches!(self.overlay, Some(Overlay::Team))) {
            Some(room) => (room.width, room.height - HEADER),
            None => (QUESTIONS.min(Self::width(window) - self.list_from_right(window)), Self::height(window) - TITLE_HEIGHT),
        }
    }

    // ---- bringing them ----

    /// Shows them where they stand. What is open in them is left as it is, and a field that has the
    /// keyboard keeps it.
    pub fn show_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let writes = self.talk_field(window, cx);
        let sides = self.sides(window);
        if sides.open(&Peeked::Messages).is_some() {
            self.overlay = None;
        } else if sides.strip_of(&Peeked::Messages).is_some() {
            self.overlay = None;
            self.open_peek(Peeked::Messages, cx);
        } else {
            // Over the terminals, where they stand at no side or this window is too narrow for one.
            self.open_overlay(Overlay::Team, window, cx);
        }
        if self.overlay.is_none() {
            window.focus(&self.talks.place.clone(), cx);
        }
        if let Some(writes) = writes {
            window.focus(&writes, cx);
        }
        cx.notify();
    }

    /// Before the window is drawn. Whoever writes in them goes on when the window gets another size,
    /// and what is seen in front is read.
    pub fn mind_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (is_part, beside) = (self.talk_part().is_some(), self.has_talk_beside(window));
        let was_part = std::mem::replace(&mut self.talks.is_part, is_part);
        let typing = self.overlay.is_none() && self.in_messages(window, cx);
        if is_part && (typing && self.talk_room(window).is_none() || beside && matches!(self.overlay, Some(Overlay::Team))) {
            self.show_messages(window, cx);
        } else if was_part && !is_part && typing {
            // The account is gone, and the rest of a line is not meant for a terminal.
            self.let_go(None, window, cx);
        }
        let panel = &self.talks.panel;
        if is_part && panel.room.is_none() && panel.commands.is_none() {
            let room = self.room_to_open();
            if room.is_some() {
                self.enter_room(room, window, cx);
            }
        }
        self.read_room(window, cx);
        let scroll = (beside && self.in_messages(window, cx)).then(|| self.talks.beside.clone());
        cx.global::<Stops>().stands_beside(scroll);
    }

    /// The field of them that has the keyboard.
    fn talk_field(&self, window: &Window, cx: &gpui::App) -> Option<gpui::FocusHandle> {
        let form = self.talks.panel.commands.iter().flat_map(|form| [&form.name, &form.skill]);
        let written = self.open_room().and_then(|room| self.talks.begun.get(room));
        let field = form.chain(written).map(|field| field.read(cx).focus.clone()).find(|focus| focus.is_focused(window));
        field.or_else(|| self.search_of_emojis(window, cx))
    }

    /// Whether the keyboard is in them while they are a part of the window.
    pub fn in_messages(&self, window: &Window, cx: &gpui::App) -> bool {
        let place = &self.talks.place;
        let there = place.is_focused(window) || place.contains_focused(window, cx) || self.talk_field(window, cx).is_some();
        there && !matches!(self.overlay, Some(Overlay::Team))
    }

    // ---- what their menu does ----

    pub fn put_messages(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let place = |this: &mut Shell, window: &mut Window, cx: &mut Context<Self>| {
            this.set(window, cx, |s| (s.talk_side, s.talk_hidden) = (Some(side), false));
        };
        if self.settings.talk_side == Some(side) {
            return place(self, window, cx);
        }
        let text = self.words_of_move(&Peeked::Messages, super::part_menu::side_of_panel(side), cx);
        self.change_places(text, window, cx, place);
    }

    /// Over the terminals again, where they open now. How wide they were is kept for the next time.
    pub fn put_messages_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_places(t(cx, "told.messages_over"), window, cx, |this, window, cx| {
            this.set(window, cx, |s| (s.talk_side, s.talk_small, s.talk_hidden) = (None, false, false));
        });
        self.show_messages(window, cx);
        self.go_to_field(window, cx);
    }

    /// Small, the keyboard goes back to the terminal; kept open, a field keeps it.
    pub fn shrink_messages(&mut self, small: bool, window: &mut Window, cx: &mut Context<Self>) {
        let writes = self.talk_field(window, cx).filter(|_| !small);
        let typing = self.in_messages(window, cx);
        self.end_peek(window, cx);
        self.set(window, cx, |s| s.talk_small = small);
        match writes {
            Some(writes) => window.focus(&writes, cx),
            None if typing => self.focus_terminal(window, cx),
            None => {}
        }
    }

    pub fn hide_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_peek(window, cx);
        if self.settings.talk_side.is_some() {
            self.set(window, cx, |s| s.talk_hidden = true);
        }
        self.focus_terminal(window, cx);
    }

    // ---- drawn ----

    pub fn draw_talk_beside(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let sides = self.sides(window);
        let Some(side) = self.talk_part().map(|part| part.side) else { return Vec::new() };
        let mut out = self.draw_talk_sign(side, window, cx);
        if let Some(room) = self.talk_looked_at(window).filter(|_| self.peeks_at(&Peeked::Messages)) {
            let form = if self.has_room(&Peeked::Messages, window) { Form::Small } else { Form::NoRoom };
            let place = lined(placed(room).bg(c(t_.base)).border_color(c(t_.border)), side).occlude().shadow_lg();
            let panel = self.draw_talk_part(form, 0., window, cx);
            out.push(deferred(place.debug_selector(|| "messages beside".into()).child(panel)).into_any_element());
        }
        let Some(room) = sides.open(&Peeked::Messages) else { return out };
        // A line towards the terminals, and one towards the list above them.
        let begins = sides.room_at(side).unwrap_or(room);
        let place = lined(placed(room).bg(c(t_.base)).border_color(c(t_.border)), side);
        let place = place.when(room.y > begins.y, |d| d.border_t_1());
        let grip = div().id("edge of the messages").absolute().occlude().top_0().bottom_0().w(px(7.)).cursor_col_resize();
        let grip = if side == Side::Left { grip.right(px(-3.)) } else { grip.left(px(-3.)) };
        let grip = grip.debug_selector(|| "edge of the messages".into()).hover(|d| d.bg(c(t_.accent).opacity(0.5)));
        let grip = grip.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                if ev.click_count == 2 {
                    this.forget_size(&Line::Side(side), window, cx);
                } else {
                    this.hold_line(Line::Side(side), ev.position, cx);
                }
            }),
        );
        // Beside the strip of the list they begin at the top, where a Mac has the window's buttons.
        let from = if room.y == 0. { beside_strip(MAC, window.is_fullscreen(), room.x) } else { 0. };
        let panel = self.draw_talk_part(Form::Open, from, window, cx);
        out.push(place.debug_selector(|| "messages beside".into()).child(panel).child(grip).into_any_element());
        out
    }

    /// Small: what they are, and how many are new.
    fn draw_talk_sign(&self, side: Side, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t_ = theme(cx);
        let sides = self.sides(window);
        let (Some(signs), Some(room)) = (sides.strip_of(&Peeked::Messages), sides.sign_of_messages()) else { return Vec::new() };
        let (above, _) = sides.split(signs);
        let below_list = sides.strip_of(&Peeked::Column) == Some(signs);
        let mut out = Vec::new();
        // Where the strip goes up to the top of the window, that part of it moves the window. With
        // letters of panels it is drawn with those.
        if !below_list && above.height > 0. && sides.letters_in(signs).next().is_none() {
            let top = lined(placed(above).bg(c(t_.base)).border_color(c(t_.line)), side);
            out.push(mac::moves_window(top).window_control_area(WindowControlArea::Drag).into_any_element());
        }
        let new = self.unread_messages();
        let name = self.team_label(self.part_name(&Peeked::Messages, cx), cx);
        let count = div().text_size(u(11.)).line_height(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(c(t_.accent));
        let count = (new > 0).then(|| count.debug_selector(|| format!("new messages {new}")).child(new.to_string()));
        let sign = lined(placed(room).bg(c(t_.base)).border_color(c(t_.line)), side)
            .when(below_list, |d| d.border_t_1())
            .id("small messages")
            .debug_selector(|| "small messages".into())
            .role(Role::Button)
            .aria_label(name.clone())
            .tooltip(tip(name))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(icon("people", 15., c(if new > 0 { t_.accent } else { t_.muted })))
            .children(count)
            .children(self.faded(&Peeked::Messages, cx))
            .map(|d| self.opens_part_menu(d, &Peeked::Messages, cx))
            .map(|d| self.takes_part(d, &Peeked::Messages, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                // What the number stands for, unless somebody writes in them or makes a command.
                let busy = this.in_messages(window, cx) || this.talks.panel.commands.is_some();
                if let Some(room) = this.new_room().filter(|_| !busy) {
                    this.enter_room(Some(room), window, cx);
                }
                this.open_peek(Peeked::Messages, cx);
            }));
        out.push(sign.into_any_element());
        out
    }

    fn draw_talk_part(&self, form: Form, from: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let part = Peeked::Messages;
        let name = self.part_name(&part, cx);
        let (what, picture, label) = match form {
            Form::Open => ("shrink messages", "column", "column.shrink"),
            Form::Small => ("pin messages", "pin", "column.pin"),
            Form::NoRoom => ("no room messages", "pin", "column.no_room"),
        };
        let tool = |id: &'static str, picture: &'static str, label: SharedString| {
            icon_button(id, picture, label.clone(), cx).debug_selector(|| id.into()).tooltip(tip(label))
        };
        let shrink = tool(what, picture, t(cx, label));
        let shrink = match form {
            Form::NoRoom => shrink.opacity(0.5),
            _ => shrink.on_click(cx.listener(move |this, _, window, cx| this.shrink_messages(form == Form::Open, window, cx))),
        };
        let hide = tool("hide messages", "close", t(cx, "column.hide"))
            .on_click(cx.listener(|this, _, window, cx| this.do_with_part(&Peeked::Messages, Deed::Hide, window, cx)));
        let title = cut(name.clone()).flex_1().pl(u(12. + from)).text_color(c(t_.muted)).font_weight(FontWeight::SEMIBOLD);
        let title = div().flex_1().min_w_0().h(u(HEADER)).flex().items_center().child(title);
        let title = self.takes_part(title, &part, cx).debug_selector(|| "hold of the messages".into()).cursor_grab();
        let tools = div().flex_none().pr(u(6.)).flex().items_center().gap(u(4.));
        let tools = tools.child(self.part_menu_button(&part, cx)).child(shrink).child(hide);
        let header = div().h(u(HEADER)).flex_none().flex().items_center().border_b_1().border_color(c(t_.line));
        div()
            .id("messages beside")
            .role(Role::Group)
            .aria_label(name)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .track_focus(&self.talks.place)
            .child(self.opens_part_menu(header, &part, cx).child(title).child(tools))
            .child(div().flex_1().min_h_0().child(self.draw_team_panel(window, cx)))
            .children(self.faded(&part, cx))
    }
}
