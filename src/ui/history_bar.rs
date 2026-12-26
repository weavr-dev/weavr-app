//! The bar at the right of a terminal, with which the mouse goes through its history. It lies over
//! the edge beside the last column: the program never gets another size because of it.
use gpui::{
    Bounds, Context, DispatchPhase, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation, Pixels, Role,
    Stateful, Window, canvas, div, fill, point, prelude::*, px, size,
};
use weavr_app_model::rail::{Held, Rail};

use super::style::{c, tf, theme};
use super::terminal::{PADDING, TerminalView};

/// The thumb while nobody is at it, and what is left beside it.
const THIN: (Pixels, Pixels) = (px(4.), px(3.));
/// Under the pointer, and in the hand.
const WIDE: (Pixels, Pixels) = (px(8.), px(1.));

#[derive(Default)]
pub struct Bar {
    pointed: bool,
    held: Option<Held>,
    /// The oldest row of the rail it is held on, counted from the first the terminal ever had.
    oldest: usize,
}

impl TerminalView {
    /// What the thumb goes along: as high as the rows. `height_of` says where one of them lies.
    /// `None`: nothing went by, or the program fills the screen.
    pub fn rail(&self) -> Option<Rail> {
        self.rail_of(self.screen().screen())
    }

    fn rail_of(&self, screen: &vt100::Screen) -> Option<Rail> {
        let above = screen.scrollback_len();
        let there = above > 0 && self.grid.1 > 0 && !screen.alternate_screen();
        there.then(|| Rail { high: self.bounds.size.height.into(), page: self.grid.1.into(), above })
    }

    /// The rail as it is drawn, and its oldest row, counted from the first the terminal ever had.
    pub fn drawn_rail(&self) -> Option<(Rail, usize)> {
        let parser = self.screen();
        let rail = self.rail_of(parser.screen())?;
        Some(self.bar.held.map_or((rail, self.screen.gone()), |held| (held.rail(), self.bar.oldest)))
    }

    /// The thumb as it is drawn.
    pub fn thumb(&self) -> Option<Bounds<Pixels>> {
        let rail = self.rail()?;
        let (top, high) = self.bar.held.map_or_else(|| (rail.top(self.scrolled()), rail.thumb()), |held| held.thumb());
        let (width, beside) = if self.bar.pointed || self.bar.held.is_some() { WIDE } else { THIN };
        let left = self.bounds.right() + PADDING - beside - width;
        Some(Bounds::new(point(left, self.bounds.top() + px(top)), size(width, px(high))))
    }

    /// Where a press is for the bar.
    pub fn place_of_bar(&self) -> Bounds<Pixels> {
        let from = point(self.bounds.right(), self.bounds.top() - PADDING);
        Bounds::new(from, size(PADDING, self.bounds.size.height + 2. * PADDING))
    }

    fn height_at(&self, at: Pixels) -> f32 {
        (at - self.bounds.top()).into()
    }

    /// Presses here are for nobody else: not for the program, and the keyboard stays where it is.
    fn press_bar(&mut self, ev: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some((rail, thumb)) = self.rail().zip(self.thumb()) else { return };
        if (thumb.top()..thumb.bottom()).contains(&ev.position.y) {
            self.bar.held = Some(Held::new(rail, self.scrolled(), self.height_at(ev.position.y)));
            self.bar.oldest = self.screen.gone();
            cx.notify();
        } else if self.mark_at(ev.position).is_none() {
            self.read_back(ev.position.y < thumb.top(), cx);
        }
    }

    /// The thumb is let go when the history is gone, or something else moved the view.
    fn look_at_hand(&mut self, screen: &vt100::Screen) {
        let (rail, up) = (self.rail_of(screen), screen.scrollback());
        if self.bar.held.is_some_and(|held| held.follows()) {
            self.bar.oldest = self.screen.gone();
        }
        self.bar.held = self.bar.held.take().zip(rail).and_then(|(mut held, rail)| held.sees(rail, up).then_some(held));
    }

    fn pull(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        // The button came up where nobody told: outside the window.
        if ev.pressed_button != Some(MouseButton::Left) {
            self.bar.held = None;
            return cx.notify();
        }
        let (at, screen) = (self.height_at(ev.position.y), self.screen.clone());
        // No output comes while it is looked at and moved.
        let mut parser = screen.parser();
        self.look_at_hand(parser.screen());
        let Some(held) = &mut self.bar.held else { return };
        let Some(up) = held.pulled(at) else { return };
        parser.screen_mut().set_scrollback(up);
        held.put(parser.screen().scrollback());
        drop(parser);
        self.scrolled_away(cx);
    }

    pub fn draw_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let screen = self.screen.clone();
        self.look_at_hand(screen.parser().screen());
        // A pane that was away meanwhile is not told that the pointer left.
        self.bar.pointed &= self.place_of_bar().contains(&window.mouse_position());
        let rail = self.rail()?;
        let up = self.scrolled();
        let view = cx.entity();
        let bar = div()
            .id("history")
            .debug_selector(|| "history".into())
            .role(Role::ScrollBar)
            .aria_label(tf(cx, "pane.history", &[("name", &self.name)]))
            .aria_orientation(Orientation::Vertical)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(rail.above as f64)
            .aria_numeric_value(rail.above.saturating_sub(up) as f64)
            .aria_value(tf(cx, "pane.scrolled", &[("n", &up.to_string())]))
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(PADDING)
            .cursor_default()
            // The wheel turns the terminal here, too.
            .block_mouse_except_scroll()
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.bar.pointed = *over;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_bar))
            .child(canvas(|_, _, _| (), move |_, (), window, cx| paint(&view, window, cx)).size_full());
        Some(bar)
    }
}

fn paint(view: &Entity<TerminalView>, window: &mut Window, cx: &mut gpui::App) {
    let (t, this) = (theme(cx), view.read(cx));
    let Some(thumb) = this.thumb() else { return };
    let held = this.bar.held.is_some();
    let colour = c(if held || this.bar.pointed { t.muted } else { t.border });
    window.paint_quad(fill(thumb, colour).corner_radii(thumb.size.width / 2.));
    if !held {
        return;
    }
    // Wherever the pointer goes with it, over other panes and beyond the window.
    let (moves, ends) = (view.clone(), view.clone());
    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            cx.stop_propagation();
            moves.update(cx, |this, cx| this.pull(ev, cx));
        }
    });
    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
            ends.update(cx, |this, cx| {
                this.bar = Bar { pointed: this.place_of_bar().contains(&ev.position), ..Bar::default() };
                cx.notify();
            });
        }
    });
}
