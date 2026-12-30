//! Text that is chosen with the mouse in one message of the team, to be copied. The next press of the
//! keys that copy is for this text, whatever has the keyboard, and any other key or press lets it go,
//! as in a terminal.
use std::ops::Range;

use gpui::{
    Canvas, ClipboardItem, Context, DispatchPhase, HighlightStyle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, TextLayout, Window, canvas, combine_highlights, prelude::*,
};
use weavr_app_model::numbers::shortened;
use weavr_app_model::talk::Message;
use weavr_app_model::theme::{PICKED, Theme};
use weavr_app_model::writing;

use super::keys::{Press, press};
use super::moving::A_CLICK;
use super::shell::Shell;
use super::style::{c, t};

pub struct Picked {
    message: String,
    /// Where the button went down; `None`: it was let go.
    held: Option<Point<Pixels>>,
    /// In bytes of what is shown.
    from: usize,
    to: usize,
}

/// How a text looks with a part of it chosen. All of that part has the colour of the text: a name or a
/// number in the accent could not be read on it.
pub fn with_picked(
    looks: Vec<(Range<usize>, HighlightStyle)>,
    picked: Option<Range<usize>>,
    theme: &Theme,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let look = HighlightStyle {
        color: Some(c(theme.text)),
        background_color: Some(c(theme.accent).opacity(PICKED)),
        ..HighlightStyle::default()
    };
    combine_highlights(looks, picked.map(|at| (at, look))).collect()
}

/// The place between two letters that is nearest.
fn nearest(layout: &TextLayout, at: Point<Pixels>) -> usize {
    let (text, found) = (layout.text(), layout.index_for_position(at));
    let before = writing::whole(&text, found.unwrap_or_else(|end| end));
    if found.is_err() {
        return before;
    }
    let after = writing::after(&text, before);
    match (layout.position_for_index(before), layout.position_for_index(after)) {
        (Some(a), Some(b)) if a.y == b.y && b.x - at.x < at.x - a.x => after,
        _ => before,
    }
}

impl Shell {
    /// What is chosen in this message, in bytes of what is shown of it.
    pub fn picked_in(&self, message: &str) -> Option<Range<usize>> {
        let picked = self.talks.picked.as_ref().filter(|picked| picked.message == message && picked.from != picked.to)?;
        Some(picked.from.min(picked.to)..picked.from.max(picked.to))
    }

    pub fn begin_to_pick(&mut self, message: &str, layout: &TextLayout, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let at = nearest(layout, ev.position);
        self.talks.picked = Some(Picked { message: message.to_owned(), held: Some(ev.position), from: at, to: at });
        cx.notify();
    }

    /// While the button is held: wherever the pointer goes, also beside the message.
    pub fn follow_pick(&self, message: &str, layout: TextLayout, cx: &mut Context<Self>) -> Option<Canvas<()>> {
        self.talks.picked.as_ref().filter(|picked| picked.message == message && picked.held.is_some())?;
        let (moves, ends) = (cx.entity(), cx.entity());
        let paint = move |_, (), window: &mut Window, _: &mut gpui::App| {
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    moves.update(cx, |this, cx| this.pick_to(&layout, ev, cx));
                }
            });
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                    ends.update(cx, |this, cx| {
                        this.talks.picked.iter_mut().for_each(|picked| picked.held = None);
                        cx.notify();
                    });
                }
            });
        };
        Some(canvas(|_, _, _| (), paint).absolute().size_0())
    }

    fn pick_to(&mut self, layout: &TextLayout, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(picked) = &mut self.talks.picked else { return };
        let Some(start) = picked.held else { return };
        if ev.pressed_button != Some(MouseButton::Left) {
            // It was let go where the window did not see it.
            picked.held = None;
            return;
        }
        let way = ev.position - start;
        if picked.from != picked.to || f32::from(way.x).hypot(f32::from(way.y)) >= A_CLICK {
            picked.to = nearest(layout, ev.position);
            cx.notify();
        }
    }

    /// Before anything else hears a key. Whether it copied what is chosen.
    pub fn copy_picked(&mut self, ev: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(picked) = &self.talks.picked else { return false };
        let is_seen = |m: &&Message| m.id == picked.message && self.open_room() == Some(m.room.as_str());
        let message = self.talks.messages.iter().find(is_seen).filter(|_| self.sees_messages(window));
        let text = message.and_then(|m| shortened(&m.text).0.get(self.picked_in(&m.id)?).map(str::to_owned));
        self.talks.picked = None;
        cx.notify();
        let Some(text) = text.filter(|_| press(ev, false, true) == Press::Copy) else { return false };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say(t(cx, "team.copied"), None, false, cx);
        true
    }
}
