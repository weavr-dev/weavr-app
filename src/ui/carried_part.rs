//! A whole part at a side on its way to another one, with the mouse or with "Move…": the list of
//! terminals or the panel of a mod (`arrange-4`, 3.3). It lands where its menu would put it, by the
//! same way, and until then no terminal gets another size.
use gpui::{
    Bounds, Context, Div, FocusHandle, InteractiveElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, SharedString, Window, div, point, prelude::*, px,
};
use weavr_app_model::sides::{NARROW, Side, side_at};

use super::keyboard::Away;
use super::moving::{A_CLICK, Grip, HeldWords};
use super::overlay::Overlay;
use super::part_menu::{Deed, offered, place_key};
use super::peek::Peeked;
use super::pulling::in_window;
use super::shell::Shell;
use super::style::{c, t, tf, theme};

/// A room that is not higher has none for the name of the part.
const LOW: f32 = 48.;

/// A part in hand.
pub struct CarriedPart {
    pub part: Peeked,
    name: SharedString,
    from: Point<Pixels>,
    pub at: Point<Pixels>,
    /// It was moved far enough: from now on this is no click.
    pub going: bool,
    keys: Option<ByKeys>,
}

/// It is carried with the arrows.
struct ByKeys {
    /// `None`: it was only just taken.
    side: Option<Side>,
    /// Enter was pressed where it cannot be.
    refused: bool,
    /// Has the keyboard meanwhile, so that no program and no field gets anything.
    focus: FocusHandle,
    away: Away,
}

/// Where it would go, or why it does not.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Aim {
    /// Not at a side.
    Nowhere,
    /// It is there already.
    Here,
    /// The window is too narrow for any part.
    NoRoom,
    There(Side),
}

impl CarriedPart {
    pub fn away(&self) -> Option<&Away> {
        self.keys.as_ref().map(|keys| &keys.away)
    }

    pub fn pull(&mut self, to: Point<Pixels>) {
        self.at = to;
        let way = to - self.from;
        self.going |= f32::from(way.x).hypot(f32::from(way.y)) >= A_CLICK;
    }
}

impl Shell {
    // ---- taking it ----

    /// Where a press takes the part. Until the mouse goes further it is a click.
    pub fn takes_part<E: InteractiveElement>(&self, on: E, part: &Peeked, cx: &Context<Self>) -> E {
        let of = part.clone();
        on.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                // Whoever writes in the messages goes on in their field.
                if of == Peeked::Messages && this.in_messages(window, cx) {
                    window.prevent_default();
                }
                if ev.click_count == 1 {
                    let name = this.part_name(&of, cx);
                    this.put_back = SharedString::default();
                    let at = ev.position;
                    this.drag = Some(Grip::Part(CarriedPart { part: of.clone(), name, from: at, at, going: false, keys: None }));
                }
            }),
        )
    }

    /// "Move…": takes it in hand, to be carried with the arrows.
    pub fn carry_part(&mut self, part: &Peeked, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() || !self.is_there(part) {
            return;
        }
        if Self::width(window) < NARROW {
            return self.say(t(cx, "move.no_room"), None, false, cx);
        }
        self.put_back = SharedString::default();
        self.column_over = false;
        let focus = cx.focus_handle();
        let away = self.take_keyboard(&focus, window, cx);
        let keys = Some(ByKeys { side: None, refused: false, focus, away });
        let (name, at) = (self.part_name(part, cx), Point::default());
        self.drag = Some(Grip::Part(CarriedPart { part: part.clone(), name, from: at, at, going: true, keys }));
        cx.notify();
    }

    fn is_there(&self, part: &Peeked) -> bool {
        match part {
            Peeked::Column => true,
            Peeked::Messages => self.logged_in(),
            Peeked::Panel(id) => self.mods.shown().iter().any(|(m, _)| m.id() == id),
        }
    }

    /// The messages are carried while they lie over the terminals, and stay there until they are let go.
    pub fn carries_what_is_over(&self) -> bool {
        matches!(&self.drag, Some(Grip::Part(hand)) if hand.part == Peeked::Messages)
            && matches!(self.overlay, Some(Overlay::Team))
    }

    pub fn carries_part(&self) -> bool {
        matches!(&self.drag, Some(Grip::Part(hand)) if hand.going)
    }

    /// It stays where it is and fades, but what lies below it is not seen through it.
    pub fn faded(&self, part: &Peeked, cx: &gpui::App) -> Option<Div> {
        let is_it = matches!(&self.drag, Some(Grip::Part(hand)) if hand.going && hand.part == *part);
        is_it.then(|| div().absolute().inset_0().bg(c(theme(cx).base).opacity(0.6)).debug_selector(|| "faded".into()))
    }

    /// Wherever the pointer goes with it: also over what lies over the terminals and lets no movement
    /// through.
    pub fn pull_part(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.drag, Some(Grip::Part(_))) {
            self.pull(ev, window, cx);
        }
    }

    // ---- where it goes ----

    fn aim_at(&self, part: &Peeked, side: Option<Side>, window: &Window) -> Aim {
        match side {
            None => Aim::Nowhere,
            Some(side) if self.side_of_part(part) == Some(side) => Aim::Here,
            Some(_) if Self::width(window) < NARROW => Aim::NoRoom,
            Some(side) => Aim::There(side),
        }
    }

    fn aim_below(&self, hand: &CarriedPart, window: &Window) -> Aim {
        let size = window.viewport_size();
        let whole = (f32::from(size.width), f32::from(size.height));
        let side = side_at((f32::from(hand.at.x), f32::from(hand.at.y)), whole, offered(&hand.part));
        self.aim_at(&hand.part, side, window)
    }

    fn aim_of(&self, hand: &CarriedPart, window: &Window) -> Aim {
        match &hand.keys {
            Some(keys) => self.aim_at(&hand.part, keys.side, window),
            None => self.aim_below(hand, window),
        }
    }

    // ---- letting it go ----

    /// The button was let go.
    pub fn put_part_down(&mut self, hand: CarriedPart, window: &mut Window, cx: &mut Context<Self>) {
        if hand.going {
            let aim = self.aim_below(&hand, window);
            self.put_it(hand, aim, window, cx);
        }
    }

    /// The keyboard stays where it was, except in what was only looked at and closes with this.
    fn put_it(&mut self, hand: CarriedPart, aim: Aim, window: &mut Window, cx: &mut Context<Self>) {
        let Aim::There(side) = aim else { return self.leave_part(hand, window, cx) };
        if let Some(keys) = &hand.keys {
            self.give_keyboard_back(&keys.away, window, cx);
        }
        let had = window.focused(cx).filter(|_| self.peeked_panel().is_none() && !self.column_covers(window));
        self.do_with_part(&hand.part, Deed::Put(side), window, cx);
        if let Some(had) = had {
            window.focus(&had, cx);
        }
        cx.notify();
    }

    /// Everything is as it was before it was taken.
    pub fn leave_part(&mut self, hand: CarriedPart, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(keys) = &hand.keys {
            self.give_keyboard_back(&keys.away, window, cx);
        }
        self.put_back = match hand.part {
            Peeked::Messages => t(cx, "told.messages_back"),
            _ => tf(cx, "told.put_back", &[("name", &hand.name)]),
        };
        cx.notify();
    }

    /// Before the window is drawn: nobody carries what is gone, as a mod that was turned off.
    pub fn mind_part(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone = matches!(&self.drag, Some(Grip::Part(hand)) if !self.is_there(&hand.part));
        if gone && let Some(Grip::Part(CarriedPart { keys: Some(keys), .. })) = self.drag.take() {
            cx.defer_in(window, move |this, window, cx| this.give_keyboard_back(&keys.away, window, cx));
        }
    }

    // ---- with the keyboard ----

    /// Every key while it is carried that way: the others do nothing. `false`: it is not.
    pub fn part_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Grip::Part(hand @ CarriedPart { keys: Some(_), .. })) = &self.drag else { return false };
        if ev.prefer_character_input || ev.keystroke.modifiers.modified() {
            return true;
        }
        let side = match ev.keystroke.key.as_str() {
            "left" => Side::Left,
            "right" => Side::Right,
            "down" => Side::Bottom,
            "enter" => {
                let aim = self.aim_of(hand, window);
                self.enter_part(aim, window, cx);
                return true;
            }
            _ => return true,
        };
        // There is nothing that way.
        if offered(&hand.part).contains(&side)
            && let Some(Grip::Part(CarriedPart { keys: Some(keys), .. })) = &mut self.drag
        {
            (keys.side, keys.refused) = (Some(side), false);
            cx.notify();
        }
        true
    }

    /// Where it cannot be, that is said and it stays in hand; where it was taken it is left.
    fn enter_part(&mut self, aim: Aim, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.drag {
            Some(Grip::Part(CarriedPart { keys: Some(keys), .. })) if matches!(aim, Aim::Here | Aim::NoRoom) => {
                keys.refused = true;
                cx.notify();
            }
            _ => {
                if let Some(Grip::Part(hand)) = self.drag.take() {
                    self.put_it(hand, aim, window, cx);
                }
            }
        }
    }

    /// A press of the mouse ends that way: it goes to the side below the pointer, if there is one.
    pub fn press_with_part(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Grip::Part(mut hand)) = self.drag.take() else { return };
        hand.at = ev.position;
        let aim = if ev.button == MouseButton::Left { self.aim_below(&hand, window) } else { Aim::Nowhere };
        self.put_it(hand, aim, window, cx);
    }

    // ---- what is seen ----

    /// The room it would have, and its name with what will happen.
    pub fn draw_part_in_hand(&self, hand: &CarriedPart, window: &Window, cx: &gpui::App) -> Div {
        let (t_, scale) = (theme(cx), Self::scale(window));
        let aim = self.aim_of(hand, window);
        let taken = hand.keys.as_ref().is_some_and(|keys| keys.side.is_none());
        let why = match aim {
            Aim::There(side) => place_key(side),
            Aim::Here => "move.here",
            Aim::NoRoom => "move.no_room",
            Aim::Nowhere if taken => "move.how",
            Aim::Nowhere => "move.nowhere",
        };
        let mut words = t(cx, why);
        // With the keys each side is said, also after another one that takes nothing.
        if let (Aim::Here | Aim::NoRoom, Some(keys)) = (aim, &hand.keys) {
            words = match (keys.refused, keys.side) {
                (false, Some(side)) => tf(cx, "told.about", &[("what", &t(cx, place_key(side))), ("why", &words)]),
                _ => tf(cx, "move.stays", &[("why", &words)]),
            };
        }
        let room = match aim {
            Aim::There(side) => self.room_there(&hand.part, side, window).map(|room| in_window(room, scale)),
            _ => None,
        };
        // In the middle of the room, or beside one that it would hide: above it low in the window.
        let near = |room: Bounds<Pixels>| {
            let y = match aim {
                _ if room.size.height > px(LOW * scale) => room.center().y - px(22. * scale),
                _ if room.bottom() + px(60. * scale) > window.viewport_size().height => room.top() - px(52. * scale),
                _ => room.bottom() + px(8. * scale),
            };
            point(room.center().x, y)
        };
        let main = in_window(self.sides(window).rooms.main, scale);
        let held = HeldWords {
            sign: None,
            name: hand.name.clone(),
            colour: if matches!(aim, Aim::There(_)) || taken { t_.muted } else { t_.warning },
            at: if hand.keys.is_some() { near(room.unwrap_or(main)) } else { hand.at },
            keys: hand.keys.as_ref().map(|keys| keys.focus.clone()),
        };
        div()
            .children(room.map(|room| self.paint_room(room, true, &words, hand.keys.is_none(), window, cx)))
            .child(held.draw(words, cx))
    }
}
