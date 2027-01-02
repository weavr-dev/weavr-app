//! A look at what is small at a side of the window: all of it, over the terminals, for as long as
//! the pointer or the keyboard is there. No terminal gets another size by it.
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Canvas, Context, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Task, Window, canvas,
    prelude::*,
};
use weavr_app_model::design::Room;
use weavr_app_model::sides::Side;

use super::overlay::Overlay;
use super::shell::Shell;

/// So long the pointer rests on it before it opens: passing over it opens nothing.
const RESTS: Duration = Duration::from_millis(170);
/// So long after the pointer has left it closes.
const LEAVES: Duration = Duration::from_millis(280);
/// The edge that is pulled reaches this far beyond it.
const EDGE: f32 = 4.;

/// What can be small.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Peeked {
    Column,
    /// What the team writes.
    Messages,
    /// The panel of a mod.
    Panel(String),
}

impl Peeked {
    pub fn panel(&self) -> Option<&str> {
        match self {
            Peeked::Panel(id) => Some(id),
            Peeked::Column | Peeked::Messages => None,
        }
    }

    /// Its name in the settings.
    pub fn key(&self) -> String {
        match self {
            Peeked::Column => "list".to_owned(),
            Peeked::Messages => "messages".to_owned(),
            Peeked::Panel(id) => format!("panel {id}"),
        }
    }
}

#[derive(Default)]
pub struct Peek {
    /// What lies over the terminals now.
    open: Option<Peeked>,
    /// Where the pointer is; `None`: outside the window.
    at: Option<Point<Pixels>>,
    /// What it is on.
    over: Option<Peeked>,
    /// A button of it is held.
    held: bool,
    /// It was closed under the pointer: that has to come again.
    done: bool,
    /// What will be open in a moment.
    soon: Option<(Option<Peeked>, Task<()>)>,
    /// The window told that the pointer is in it.
    hovered: bool,
    /// Where the lines over the terminals were drawn; `None`: there are none.
    lines: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Peek {
    pub fn is_done(&self) -> bool {
        self.done
    }
}

impl Shell {
    pub fn peeks_at(&self, part: &Peeked) -> bool {
        self.peek.open.as_ref() == Some(part)
    }

    pub fn looked_at_now(&self) -> Option<&Peeked> {
        self.peek.open.as_ref()
    }

    pub fn peeked_panel(&self) -> Option<&str> {
        self.looked_at_now()?.panel()
    }

    /// The parts below the pointer are covered and uncovered by this, so none of them can tell when
    /// it comes and goes: the window does.
    pub fn follow_pointer(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let moved = cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
            this.note_pointer(ev, window);
            this.point_at(Some(ev.position), ev.pressed_button.is_some(), window, cx);
            this.pull_part(ev, window, cx);
        });
        let left = cx.listener(|this, _: &MouseExitEvent, window, cx| this.point_at(None, false, window, cx));
        let pressed = cx.listener(|this, ev: &MouseDownEvent, window, cx| {
            this.note_use(window);
            this.press_at(ev.position, window, cx);
        });
        let scrolled = cx.listener(|this, _: &ScrollEvent, window, _| this.note_use(window));
        let listen = move |_, _, window: &mut Window, _: &mut gpui::App| {
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    moved(ev, window, cx);
                }
            });
            window.on_mouse_event(move |ev: &MouseExitEvent, phase, window, cx| {
                if phase.capture() {
                    left(ev, window, cx);
                }
            });
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase.capture() {
                    pressed(ev, window, cx);
                }
            });
            window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
                if phase.capture() {
                    scrolled(ev, window, cx);
                }
            });
        };
        canvas(|_, _, _| (), listen).absolute().size_0()
    }

    fn part_at(&self, at: Point<Pixels>, window: &Window) -> Option<Peeked> {
        let (x, y) = (f32::from(at.x) / Self::scale(window), f32::from(at.y) / Self::scale(window));
        let peeks = self.peeks_at(&Peeked::Column);
        // While it lies there because it was asked for, there is nothing to look at.
        if peeks {
            let (list, edge) = (self.column_room(window), EDGE);
            let (before, after) = if self.list_at_right() { (edge, 0.) } else { (0., edge) };
            if (list.x - before..list.x + list.width + after).contains(&x) && (list.y..list.y + list.height).contains(&y) {
                return Some(Peeked::Column);
            }
        }
        // Its button stands for the small list. From there the pointer reaches it only at the left.
        let small = !self.column_beside(window) && !self.column_covers(window) && !self.list_at_right();
        let within = |room: Room| (room.x..room.x + room.width).contains(&x) && (room.y..room.y + room.height).contains(&y);
        if (peeks || small) && within(Self::workspaces_button()) {
            return Some(Peeked::Column);
        }
        self.small_part_at(x, y, window)
    }

    fn point_at(&mut self, at: Option<Point<Pixels>>, held: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.peek.at, self.peek.held) = (at, held);
        let over = at.and_then(|at| self.part_at(at, window));
        if self.peek.over != over {
            (self.peek.over, self.peek.done) = (over, false);
        }
        self.settle_peek(window, cx);
    }

    /// A press beside it closes it at once.
    fn press_at(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.point_at(Some(at), false, window, cx);
        self.peek.done = false;
        let stays = self.peek.over == self.peek.open || self.is_in_hand() || self.is_at_line_beside();
        if self.peek.open.is_some() && !stays {
            self.end_peek(window, cx);
        }
    }

    /// Whether the pointer is at a line that stands beside the messages looked at. It would move if
    /// they closed, from under a press on its button.
    fn is_at_line_beside(&self) -> bool {
        let beside = self.peeks_at(&Peeked::Messages) && self.settings.talk_side == Some(Side::Right);
        let lines = self.peek.lines.get().filter(|_| beside);
        lines.zip(self.peek.at).is_some_and(|(lines, at)| lines.contains(&at))
    }

    /// Put into what holds the lines, it notes where they are. That is known only once they are drawn:
    /// what follows from it is seen to the next time.
    pub fn note_lines(&self, cx: &Context<Self>) -> Canvas<()> {
        let (lines, shell) = (self.peek.lines.clone(), cx.entity());
        let note = move |part, _: &mut Window, cx: &mut gpui::App| {
            if lines.replace(Some(part)) != Some(part) {
                cx.defer(move |cx| shell.update(cx, |_, cx| cx.notify()));
            }
        };
        canvas(note, |_, _, _, _| {}).absolute().inset_0()
    }

    pub fn has_no_lines(&self) {
        self.peek.lines.set(None);
    }

    /// Something that belongs to it is not finished.
    fn is_in_hand(&self) -> bool {
        let naming = self.overlay.is_some() && self.over_the_terminals().is_none();
        naming || matches!(self.overlay, Some(Overlay::Menu { .. })) || self.drag.is_some()
    }

    /// Opens or closes it in a moment, if things stay as they are now.
    pub fn settle_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_small = match &self.peek.open {
            Some(Peeked::Column) => !self.column_beside(window),
            Some(Peeked::Panel(id)) => self.is_small_panel(id, window),
            Some(Peeked::Messages) => self.sides(window).strip_of(&Peeked::Messages).is_some(),
            None => true,
        };
        if !is_small {
            self.peek.open = None;
        }
        let Peek { open, over, held, done, .. } = &self.peek;
        // The questions and the messages stand beside the list, all else lies over it.
        let free = matches!(self.overlay, None | Some(Overlay::Questions(_) | Overlay::Team));
        let free = free && !self.has_visits_open() && self.mods.choosing.is_none();
        let typing = match open {
            Some(Peeked::Column) => self.tree_focus.is_focused(window),
            Some(Peeked::Panel(id)) => self.types_in_mod(id, window, cx),
            Some(Peeked::Messages) => self.in_messages(window, cx),
            None => false,
        };
        let opens = over.is_some() && over != open && !held && !done && !typing && free && self.drag.is_none();
        let stays = over == open || typing || self.is_in_hand() || self.is_at_line_beside();
        let wanted = match opens {
            true => Some((over.clone(), RESTS)),
            false => (open.is_some() && !stays).then_some((None, LEAVES)),
        };
        if self.peek.soon.as_ref().map(|(to, _)| to) == wanted.as_ref().map(|(to, _)| to) {
            return;
        }
        self.peek.soon = wanted.map(|(to, wait)| {
            let then = to.clone();
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    this.peek.open = then;
                    this.peek.soon = None;
                    cx.notify();
                });
            });
            (to, task)
        });
    }

    /// Before the window is drawn. Windows does not tell a program that the pointer left its window,
    /// only that it is not there.
    pub fn mind_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hovered = window.is_window_hovered();
        if std::mem::replace(&mut self.peek.hovered, hovered) && !hovered {
            return self.point_at(None, false, window, cx);
        }
        self.settle_peek(window, cx);
    }

    /// At once: a press asked for it, or a command.
    pub fn open_peek(&mut self, part: Peeked, cx: &mut Context<Self>) {
        (self.peek.open, self.peek.soon, self.peek.done) = (Some(part), None, false);
        cx.notify();
    }

    /// The keyboard goes back to the terminal if it was there.
    pub fn end_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.column_over = false;
        let typing = self.peeked_panel().is_some_and(|id| self.types_in_mod(id, window, cx))
            || self.peeks_at(&Peeked::Messages) && self.in_messages(window, cx);
        (self.peek.open, self.peek.soon) = (None, None);
        // What is below the pointer now was not pointed at.
        self.peek.over = self.peek.at.and_then(|at| self.part_at(at, window));
        self.peek.done = true;
        if typing || self.tree_focus.is_focused(window) {
            self.focus_terminal(window, cx);
        }
        cx.notify();
    }

    /// Something in the list was chosen. The pointer goes on there if it is there.
    pub fn leave_list(&mut self, cx: &mut Context<Self>) {
        self.column_over = false;
        self.peek.done = true;
        if self.peek.over != self.peek.open {
            self.peek.open = None;
        }
        self.peek.soon = None;
        cx.notify();
    }
}
